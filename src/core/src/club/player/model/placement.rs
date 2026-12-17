//! The player's ambition travels with him. His employer only gets the evidence
//! in a delivered report, a visit or a competitive appearance.
mod contact;
mod evidence;

use super::PlayerUsage;
use super::registration::LoanSpellId;
use crate::club::player::development::{SessionWork, SkillKey};
use crate::club::player::events::LoanCompletion;
use crate::club::player::mind::observation::CareerComparison;
use crate::transfers::pipeline::LoanOutReason;
use crate::{Person, Player, PlayerFieldPositionGroup, PlayerPositionType};
use chrono::{Duration, NaiveDate};
pub use contact::{Contact, HomeRole, Intervention, ParentReview};
pub use evidence::{DutyRecord, LoanAssessment, LoanRoute, PracticeReport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanAim {
    Return,
    Rebuild,
    FindEmployer,
    Cover,
    Establish,
    Stay,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LoanBrief {
    home: f32,
    away: f32,
    purpose: Option<LoanOutReason>,
    regular: bool,
    told_to_leave: bool,
    review: Option<NaiveDate>,
}

impl LoanBrief {
    pub(crate) fn at_departure(player: &Player, loan: &LoanCompletion<'_>) -> Self {
        let home = f32::from(loan.from.reputation) / 10000.0;
        let away = f32::from(loan.to.reputation) / 10000.0;
        let mut brief = Self::read(player, home, away);
        brief.regular |= PlayerUsage::of(player).starts >= 10;
        brief
    }

    pub(crate) fn read(player: &Player, home: f32, away: f32) -> Self {
        Self {
            home,
            away,
            purpose: player.loan_purpose(),
            regular: player.mind.career.anchors.summit.is_some(),
            told_to_leave: player.mind.career.football.closed_on.is_some()
                || player.is_on_the_market(),
            review: player.plan.as_ref().map(|plan| plan.review_on),
        }
    }

    fn aim(self, player: &Player, spell: LoanSpellId, today: NaiveDate) -> LoanAim {
        if self.told_to_leave || matches!(self.purpose, Some(LoanOutReason::Surplus)) {
            LoanAim::FindEmployer
        } else if player.position().is_goalkeeper()
            && player.age(today) >= 25
            && spell
                .started
                .is_some_and(|start| (spell.expires - start).num_days() <= 120)
        {
            LoanAim::Cover
        } else if self.regular && self.home > self.away + 0.07 {
            LoanAim::Rebuild
        } else if matches!(
            self.purpose,
            Some(
                LoanOutReason::DevelopmentPathway
                    | LoanOutReason::BlockedByDepth
                    | LoanOutReason::BlockedByBetterPlayer
            )
        ) && player.attributes.ambition >= 12.0
            && self.home > self.away
        {
            LoanAim::Return
        } else {
            LoanAim::Establish
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoanChallenge {
    pub id: LoanSpellId,
    pub aim: LoanAim,
    pub purpose: Option<LoanOutReason>,
    pub parent_role: PlayerPositionType,
    pub duty: PlayerPositionType,
    pub focus: SkillKey,
    pub home: f32,
    pub away: f32,
    pub intensity: f32,
    pub review_on: NaiveDate,
    pub parent: ParentReview,
    pub practice: PracticeReport,
    pub games: DutyRecord,
    pub last_fixture: Option<NaiveDate>,
    pub opportunities: PlayerUsage,
    /// Consecutive eligible competitive fixtures without a minute.
    pub omissions: u16,
    pub promised_share: Option<f32>,
}

impl LoanChallenge {
    pub(crate) fn new(p: &Player, brief: LoanBrief, id: LoanSpellId, today: NaiveDate) -> Self {
        let aim = brief.aim(p, id, today);
        let role = p
            .contract_loan
            .as_ref()
            .and_then(|l| l.loan_playing_time.as_ref());
        let duty = role.map_or_else(|| p.position(), |r| r.position);
        let dream = p.mind.career.anchors.dream;
        let ambition = (p.attributes.ambition / 20.0).clamp(0.0, 1.0);
        let reach = dream.map_or(0.0, |d| {
            (d.target_standing - brief.away).max(0.0) * d.conviction
        });
        let intensity = (0.24
            + 0.42 * ambition
            + 0.25 * reach
            + if aim == LoanAim::Rebuild { 0.15 } else { 0.0 })
        .min(1.0);
        let from = id.started.unwrap_or(today).max(today);
        let review = brief
            .review
            .filter(|d| *d > from && *d < id.expires)
            .unwrap_or_else(|| {
                let days = ((id.expires - from).num_days() / 2).clamp(1, 42);
                (from + Duration::days(days)).min(id.expires)
            });
        Self {
            id,
            aim,
            purpose: brief.purpose,
            parent_role: p.position(),
            duty,
            focus: Self::craft(duty),
            home: brief.home,
            away: brief.away,
            intensity,
            review_on: review,
            parent: ParentReview::default(),
            practice: PracticeReport::default(),
            games: DutyRecord::default(),
            last_fixture: None,
            omissions: 0,
            promised_share: role.map(|r| r.share),
            opportunities: role.map_or_else(PlayerUsage::default, |_| p.loan_usage()),
        }
    }

    pub(crate) fn craft(role: PlayerPositionType) -> SkillKey {
        use PlayerFieldPositionGroup::*;
        match role.position_group() {
            Goalkeeper => SkillKey::GkHandling,
            Defender => SkillKey::Tackling,
            Midfielder => SkillKey::Passing,
            Forward => SkillKey::Finishing,
        }
    }

    pub fn challenge(&self) -> f32 {
        let opening = self.parent.opening.unwrap_or_default();
        let gap = (self.home - self.away).clamp(0.0, 0.6);
        let drive = if self.aim == LoanAim::Return && opening >= 0.18 {
            gap * self.parent.confidence * 0.7
        } else {
            0.0
        };
        (self.intensity + drive).clamp(0.0, 1.0)
    }

    pub(crate) fn valid(&self, player: &Player) -> bool {
        player.loan_spell_id(self.id.borrower) == Some(self.id)
            && player
                .contract_loan
                .as_ref()
                .and_then(|l| l.loan_to_club_id)
                .is_none_or(|id| id == self.id.borrower)
    }
}

impl Player {
    pub(crate) fn open_placement(&mut self, brief: LoanBrief, borrower: u32, day: NaiveDate) {
        if !CareerComparison::enabled() {
            return;
        }
        let Some(id) = self.loan_spell_id(borrower) else {
            return;
        };
        if self.placement().is_some() || id.expires < day {
            return;
        }
        let aim = LoanChallenge::new(self, brief, id, day);
        self.happiness
            .loan_performance
            .get_or_insert_with(Default::default)
            .challenge = Some(aim);
    }

    pub fn placement(&self) -> Option<&LoanChallenge> {
        self.happiness
            .loan_performance
            .as_deref()?
            .challenge
            .as_ref()
            .filter(|l| l.valid(self))
    }

    pub(crate) fn placement_mut(&mut self) -> Option<&mut LoanChallenge> {
        self.placement()?;
        self.happiness
            .loan_performance
            .as_deref_mut()?
            .challenge
            .as_mut()
    }

    pub(crate) fn approaching_review(&self, date: NaiveDate, work: &SessionWork) -> f32 {
        let Some(loan) = self.placement() else {
            return 0.0;
        };
        if work.reps(loan.focus) <= 0.0
            || loan.id.started.is_some_and(|start| start > date)
            || date > loan.review_on
            || loan.parent.speaker.is_none()
            || loan.parent.opening.is_none_or(|s| s < 0.18)
        {
            return 0.0;
        }
        let remaining = ((loan.review_on - date).num_days() as f32 / 42.0).min(1.0);
        (0.4 - 0.3 * remaining) * loan.challenge() * loan.parent.confidence
    }
}

#[cfg(test)]
mod tests;
