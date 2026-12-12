use super::{LoanAim, LoanChallenge, PlayerUsage};
use crate::Person;
use crate::club::player::development::SessionWork;
use crate::club::player::events::{MatchOutcome, MatchParticipation};
use crate::club::player::mind::{CareerArc, CareerPlan, GoalOrigin, MindClock, PlanStage};
use crate::club::player::statistics::{AppearanceCompetition, AppearanceContext};
use crate::club::player::training::SessionReport;
use crate::transfers::squad::LevelBand;
use crate::{Player, PlayerFieldPositionGroup, PlayerPositionType, TeamType};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, Default)]
pub struct PracticeReport {
    pub last_day: Option<NaiveDate>,
    pub days: u16,
    pub applied: u16,
    pub executed: u16,
    pub coach: Option<u32>,
}

impl PracticeReport {
    pub fn application(&self, day: NaiveDate) -> Option<f32> {
        let age = (day - self.last_day?).num_days();
        if self.days == 0 || !(0..90).contains(&age) {
            return None;
        }
        let trust = (1.0 - age as f32 / 90.0) * (f32::from(self.days) / 6.0).min(1.0);
        Some(trust * f32::from(self.applied) / f32::from(self.days))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DutyRecord {
    pub last: Option<NaiveDate>,
    pub relevant: u16,
    pub wrong_role: u16,
    pub sustained: u16,
    pub cameo: u16,
    pub starts: u16,
    pub minutes: u32,
    pub standard_minutes: f32,
    pub last_duty_met: Option<bool>,
    pub last_rating: Option<f32>,
}

impl DutyRecord {
    fn duty_met(game: &MatchOutcome<'_>) -> bool {
        let s = game.stats;
        if s.errors_leading_to_goal > 0 {
            return false;
        }
        match s.position_group {
            PlayerFieldPositionGroup::Goalkeeper => {
                s.shots_faced > 0
                    && s.saves * 3 >= s.shots_faced * 2
                    && s.zone_stats.gk_failed_claims_to_shot == 0
            }
            PlayerFieldPositionGroup::Defender => {
                s.tackles + s.interceptions + s.blocks + s.clearances >= 4
            }
            PlayerFieldPositionGroup::Midfielder => {
                s.passes_attempted >= 15 && s.passes_completed * 4 >= s.passes_attempted * 3
            }
            PlayerFieldPositionGroup::Forward => {
                s.goals + s.assists > 0 || s.shots_on_target + s.key_passes >= 3
            }
        }
    }

    fn observe(&mut self, game: &MatchOutcome<'_>, relevant: bool, away: f32) {
        if self.last.is_some_and(|last| last >= game.date) {
            return;
        }
        self.last = Some(game.date);
        self.last_duty_met = None;
        self.last_rating = None;
        let s = game.stats;
        if s.minutes_played < 30 {
            self.cameo += 1;
            return;
        }
        if !relevant {
            self.wrong_role += u16::from(game.slot.is_some());
            return;
        }
        let minutes = u32::from(s.minutes_played);
        self.relevant += 1;
        self.minutes += minutes;
        self.starts += u16::from(matches!(game.participation, MatchParticipation::Starter));
        self.standard_minutes += game.standard_of_football * minutes as f32;
        let tough = game
            .appearance
            .as_ref()
            .and_then(|a| a.context.opponent_reputation)
            .is_some_and(|rep| f32::from(rep) / 10000.0 > away + 0.08);
        let met = Self::duty_met(game);
        self.last_duty_met = Some(met);
        self.last_rating = (1.0..=10.0)
            .contains(&game.effective_rating)
            .then_some(game.effective_rating);
        let threshold = if tough { 6.1 } else { 6.45 };
        self.sustained += u16::from(
            met && self.last_rating.is_none_or(|r| r >= threshold)
                || self.last_rating.is_some_and(|r| r >= 7.0) && s.errors_leading_to_goal == 0,
        );
    }

    pub fn reliability(&self) -> Option<f32> {
        if self.relevant == 0 {
            return None;
        }
        let sample = (self.minutes as f32 / 540.0).min(1.0);
        Some(sample * f32::from(self.sustained) / f32::from(self.relevant))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoanRoute {
    Audition,
    StrongerLoan,
    Permanent,
    SeekEvidence,
    ChangeRole,
    Restart,
}

#[derive(Clone, Copy, Debug)]
pub struct LoanAssessment {
    pub aim: LoanAim,
    pub duty: PlayerPositionType,
    pub employer: Option<u32>,
    pub reviewed: NaiveDate,
    pub application: Option<f32>,
    pub practice: Option<PracticeReport>,
    pub usage: PlayerUsage,
    pub games: DutyRecord,
    pub underused: bool,
    pub route: LoanRoute,
    pub prefers: LoanRoute,
    pub score: f32,
    pub home_share: Option<f32>,
    pub audition_minutes: u32,
    pub audition_starts: u16,
    pub last_audition: Option<NaiveDate>,
    pub resolved: Option<NaiveDate>,
}

impl LoanAssessment {
    pub fn at_home(&self, share: f32, short_contract: bool) -> LoanRoute {
        use LoanRoute::*;
        if self.route == Restart || self.route == ChangeRole {
            return self.route;
        }
        if short_contract && share < 0.25 && self.proven() {
            return Permanent;
        }
        if share >= 0.25
            && (self.proven()
                || self.application.is_some_and(|r| r >= 0.75) && self.games.relevant < 3)
        {
            return Audition;
        }
        if self.proven() {
            StrongerLoan
        } else {
            SeekEvidence
        }
    }

    pub fn proven(&self) -> bool {
        self.games.minutes >= 360
            && self.games.relevant >= 5
            && self.score >= 0.56
            && self.games.reliability().is_some_and(|share| share >= 0.45)
    }
}

impl LoanChallenge {
    pub(crate) fn assess(&self, day: NaiveDate, short_contract: bool) -> LoanAssessment {
        use LoanRoute::*;
        let practice = self.parent.report;
        let application = practice.and_then(|r| r.application(day));
        let football = self.games.reliability().unwrap_or_default();
        let work = application.unwrap_or_default();
        let score = (0.80 * football + 0.13 * work + 0.07 * work * football).min(1.0);
        let mut result = LoanAssessment {
            aim: self.aim,
            duty: self.parent_role,
            employer: self.id.owner,
            reviewed: day,
            application,
            practice,
            usage: self.opportunities,
            games: self.games,
            underused: self.opportunities.eligible >= 6
                && self.opportunities.minutes < u32::from(self.opportunities.eligible) * 18,
            route: SeekEvidence,
            prefers: SeekEvidence,
            score,
            home_share: self.parent.opening,
            audition_minutes: 0,
            audition_starts: 0,
            last_audition: None,
            resolved: None,
        };
        result.route = if self.games.wrong_role > self.games.relevant.max(2) {
            ChangeRole
        } else if self.opportunities.eligible < 3
            && self.games.relevant == 0
            && application.is_none()
        {
            Restart
        } else if let Some(share) = self.parent.opening {
            result.at_home(share, short_contract)
        } else {
            SeekEvidence
        };
        result.prefers = match self.aim {
            LoanAim::Stay | LoanAim::FindEmployer => Permanent,
            LoanAim::Cover if self.opportunities.starts > 0 => Permanent,
            _ => result.route,
        };
        result
    }
}

impl Player {
    pub(crate) fn record_loan_drill(&mut self, r: &SessionReport, work: &SessionWork) {
        if r.registration != self.registration
            || self.player_attributes.is_injured
            || self.player_attributes.is_in_recovery()
        {
            return;
        }
        let Some(loan) = self.placement_mut() else {
            return;
        };
        let Some(drill) = r.drill else {
            return;
        };
        if r.place.club != Some(loan.id.borrower)
            || r.coach == 0
            || work.reps(loan.focus) <= 0.0
            || loan.practice.last_day.is_some_and(|d| d >= r.date)
            || loan.id.started.is_some_and(|d| d > r.date)
            || r.date > loan.id.expires
        {
            return;
        }
        let log = &mut loan.practice;
        log.days += 1;
        log.applied += u16::from(drill.effort >= 10.0);
        log.executed += u16::from(drill.execution >= 10.0);
        log.last_day = Some(r.date);
        log.coach = Some(r.coach);
    }

    pub(crate) fn record_placement_fixture(
        &mut self,
        context: &AppearanceContext,
        eligible: bool,
        appearance: Option<(bool, u16)>,
    ) {
        let Some(date) = context.date else {
            return;
        };
        let Some(loan) = self.placement_mut() else {
            return;
        };
        if !eligible && appearance.is_none()
            || context.club_id != Some(loan.id.borrower)
            || context.team_type != Some(TeamType::Main)
            || context.competition == Some(AppearanceCompetition::Friendly)
            || loan.last_fixture.is_some_and(|d| d >= date)
            || date > loan.id.expires
            || loan.id.started.is_some_and(|d| d > date)
        {
            return;
        }
        loan.last_fixture = Some(date);
        let usage = &mut loan.opportunities;
        usage.tracked = true;
        usage.eligible += 1;
        if let Some((started, minutes)) = appearance {
            usage.appearances += 1;
            usage.starts += u16::from(started);
            usage.minutes += u32::from(minutes);
        }
    }

    pub(crate) fn record_placement_game(&mut self, game: &MatchOutcome<'_>) {
        if game.is_friendly
            || game.stats.minutes_played == 0
            || game.appearance.as_ref().is_none_or(|r| {
                r.context.team_type != Some(TeamType::Main) || r.context.national_side.is_some()
            })
        {
            return;
        }
        if let Some(loan) = self.placement_mut() {
            if game.club_id == loan.id.borrower
                && game.date <= loan.id.expires
                && loan.id.started.is_none_or(|d| d <= game.date)
            {
                loan.games
                    .observe(game, game.slot == Some(loan.parent_role), loan.away);
            }
            return;
        }
        let Some(last) = self.statistics_history.completed_loans.last_mut() else {
            return;
        };
        if last.registration.checked_add(1) != Some(self.registration) {
            return;
        }
        let Some(audition) = &mut last.assessment else {
            return;
        };
        if audition.route != LoanRoute::Audition
            || audition.employer != Some(game.club_id)
            || self.contract_loan.is_some()
            || game.slot != Some(audition.duty)
            || game.date < last.ended
            || audition.last_audition.is_some_and(|d| d >= game.date)
            || audition.resolved.is_some()
        {
            return;
        }
        audition.last_audition = Some(game.date);
        audition.audition_minutes += u32::from(game.stats.minutes_played);
        audition.audition_starts +=
            u16::from(matches!(game.participation, MatchParticipation::Starter));
        if audition.audition_minutes >= 360 && audition.audition_starts >= 4 {
            audition.resolved = Some(game.date);
            if self
                .mind
                .career
                .plan
                .is_some_and(|p| p.arc == CareerArc::ClaimMyPlace)
            {
                self.mind.career.plan = None;
            }
        }
    }

    pub(crate) fn assess_placement(&self, day: NaiveDate) -> Option<LoanAssessment> {
        let loan = self.placement()?;
        let short = self
            .contract
            .as_ref()
            .is_some_and(|c| (c.expiration - day).num_days() <= 365);
        Some(loan.assess(day, short))
    }
}

impl Player {
    pub(crate) fn reviewed_placement(&self, club: u32, day: NaiveDate) -> Option<LoanAssessment> {
        let last = self.statistics_history.completed_loans.last()?;
        (last.ended == day && last.parent_club_id == club).then_some(last.assessment)?
    }

    pub(crate) fn review_parent_opening(
        &mut self,
        club: u32,
        share: f32,
        band: f32,
        date: NaiveDate,
    ) {
        use LoanRoute::*;
        let short = self
            .contract
            .as_ref()
            .is_some_and(|c| (c.expiration - date).num_days() <= 365);
        let Some(mut review) = self.reviewed_placement(club, date) else {
            return;
        };
        let previous = review.route;
        review.route = review.at_home(share, short);
        review.home_share = Some(share);
        if !matches!(
            review.aim,
            LoanAim::Stay | LoanAim::Cover | LoanAim::FindEmployer
        ) {
            review.prefers = review.route;
        }
        if let Some(record) = self.statistics_history.completed_loans.last_mut() {
            record.assessment = Some(review);
        }
        if previous == Audition && review.route != Audition {
            self.mind.professional.coaching_feedback(0.0, true);
        }
        let arc = match review.prefers {
            Audition => CareerArc::ClaimMyPlace,
            StrongerLoan | ChangeRole => CareerArc::ProveOnLoan,
            Permanent => CareerArc::StepDownToPlay,
            Restart | SeekEvidence => {
                if let Some(p) = &mut self.mind.career.plan
                    && p.arc == CareerArc::ClaimMyPlace
                {
                    p.arc = CareerArc::ProveOnLoan;
                    p.stage = PlanStage::Committed;
                }
                return;
            }
        };
        let mut plan = CareerPlan::new(
            arc,
            GoalOrigin::SelfDrive,
            0.5 + review.score * 0.35,
            MindClock::day(date),
            CareerPlan::CLAIM_REVIEW_DAYS,
            self.career_runway(date),
        );
        plan.loan_band = band;
        if review.prefers == StrongerLoan {
            plan.band_target =
                (band - LevelBand::ONE_LEVEL * 0.5).clamp(LevelBand::MIN, LevelBand::MAX);
            plan.stage = PlanStage::Committed;
        }
        self.mind.career.plan = Some(plan);
    }
}
