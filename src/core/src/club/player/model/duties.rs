//! A club owes a particular job. Time in another squad or competition
//! cannot discharge it. Each agreement keeps its own evidence.
use super::assurance::{AssuranceOffer, AssuranceSource};
use super::settlement::AssuranceId;
use super::{ManagerPromise, ManagerPromiseKind, Player};
use crate::r#match::engine::flow::result::RoleStint;
use crate::{CompetitionId, FixtureId, PlayerPositionType, RoundId, SelectionOmissionReason};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duty {
    Starts {
        team: u32,
        sample: u16,
    },
    Minutes {
        team: u32,
        sample: u16,
    },
    Cup {
        team: u32,
        competition: u32,
        through: u8,
        sample: u16,
    },
    Trial {
        team: u32,
        sample: u16,
    },
    Position {
        team: u32,
        role: PlayerPositionType,
        sample: u16,
    },
    ConsiderCaptain,
    Captain,
    ViceCaptain,
    SeekLoan,
}

#[derive(Clone, Debug)]
pub struct Opportunity {
    pub date: NaiveDate,
    pub fixture: Option<FixtureId>,
    pub team: u32,
    pub club: u32,
    pub manager: Option<u32>,
    pub eligible: bool,
    pub friendly: bool,
    pub started: bool,
    pub reason: Option<SelectionOmissionReason>,
    pub stints: Vec<RoleStint>,
    pub commitments: Vec<AssuranceId>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Delivery {
    pub eligible: u16,
    pub delivered: u16,
}

impl Delivery {
    fn record(&mut self, duty: Duty, game: &Opportunity) -> bool {
        if game.friendly || !game.eligible {
            return false;
        }
        let (team, credit) = match duty {
            Duty::Starts { team, .. } => (team, u16::from(game.started)),
            Duty::Cup {
                team,
                competition,
                through,
                ..
            } => {
                let Some(id) = game.fixture else {
                    return false;
                };
                if id.edition.competition != CompetitionId::DomesticCup(competition)
                    || !matches!(id.round,RoundId::Knockout(round) if round<=through)
                {
                    return false;
                }
                (team, u16::from(game.started))
            }
            Duty::Trial { team, .. } => (
                team,
                u16::from(game.stints.iter().any(|s| s.to_ms > s.from_ms)),
            ),
            Duty::Minutes { team, .. } | Duty::Position { team, .. } => {
                let ms: u64 = game
                    .stints
                    .iter()
                    .filter(|s| !matches!(duty,Duty::Position{role,..} if s.position!=role))
                    .map(|s| s.to_ms.saturating_sub(s.from_ms))
                    .sum();
                (team, (ms / 60_000) as u16)
            }
            _ => return false,
        };
        if team != game.team {
            return false;
        }
        self.eligible = self.eligible.saturating_add(1);
        self.delivered = self.delivered.saturating_add(credit);
        true
    }

    pub(super) fn review(self, duty: Duty, target: u16) -> Option<(u16, u16)> {
        let minimum = match duty {
            Duty::Starts { sample, .. }
            | Duty::Minutes { sample, .. }
            | Duty::Position { sample, .. }
            | Duty::Trial { sample, .. }
            | Duty::Cup { sample, .. } => sample.max(1),
            Duty::SeekLoan => 0,
            _ => 1,
        };
        if self.eligible < minimum {
            return None;
        }
        let needed = match duty {
            Duty::Cup { .. } => self.eligible,
            Duty::Starts { .. } => {
                (u32::from(self.eligible) * u32::from(target.min(100))).div_ceil(100) as u16
            }
            _ => target.max(1),
        };
        Some((self.delivered, needed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevisionReason {
    Injury,
    Elimination,
    NewManager,
}

#[derive(Clone, Debug)]
pub struct Negotiation {
    pub original: ManagerPromise,
    pub on: NaiveDate,
    pub proposed: Duty,
    pub reason: RevisionReason,
    pub agreed: bool,
    pub speaker: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ServiceRecord {
    pub testimony: Vec<(AssuranceId, NaiveDate, bool)>,
    pub recent: Vec<Opportunity>,
    pub negotiations: Vec<Negotiation>,
}

impl Player {
    pub fn agree_duty(
        &mut self,
        club: u32,
        speaker: u32,
        duty: Duty,
        date: NaiveDate,
        days: i64,
        target: u16,
    ) {
        if speaker == 0 || club == 0 || days <= 0 {
            return;
        }
        let kind = match duty {
            Duty::Starts { .. } | Duty::Cup { .. } => ManagerPromiseKind::StartingRole,
            Duty::Trial { .. } | Duty::Minutes { .. } => ManagerPromiseKind::PlayingTime,
            Duty::Position { .. } => ManagerPromiseKind::TacticalRole,
            Duty::ConsiderCaptain | Duty::Captain | Duty::ViceCaptain => {
                ManagerPromiseKind::Captaincy
            }
            Duty::SeekLoan => ManagerPromiseKind::LoanDevelopment,
        };
        self.record_assurance(
            kind,
            date,
            days,
            AssuranceOffer {
                source: AssuranceSource::Agreement(duty),
                speaker: Some(speaker),
                club: Some(club),
                target: Some(target),
                public: false,
            },
        );
    }

    pub fn negotiate_duty(
        &mut self,
        original: AssuranceId,
        proposal: Duty,
        speaker: u32,
        on: NaiveDate,
        days: i64,
        target: u16,
        reason: RevisionReason,
        agreed: bool,
    ) -> bool {
        let Some(club) = original.club else {
            return false;
        };
        let Some(index) = self
            .promises
            .iter()
            .position(|p| AssuranceId::ordinary(self.id, p) == original)
        else {
            return false;
        };
        if on <= original.made_on
            || days <= 0
            || speaker == 0
            || !matches!(original.source, AssuranceSource::Agreement(_))
        {
            return false;
        }
        self.service.negotiations.push(Negotiation {
            original: self.promises[index].clone(),
            on,
            proposed: proposal,
            reason,
            agreed,
            speaker,
        });
        if agreed {
            self.promises.remove(index);
            self.agree_duty(club, speaker, proposal, on, days, target);
        }
        true
    }

    pub(crate) fn observe_duty(&mut self, mut game: Opportunity) {
        if self
            .service
            .recent
            .iter()
            .rev()
            .take(3)
            .any(|g| g.team == game.team && g.date == game.date && g.fixture == game.fixture)
        {
            return;
        }
        for promise in &mut self.promises {
            if promise.origin.club.is_some_and(|id| id != game.club)
                || !(promise.made_on..=promise.deadline).contains(&game.date)
            {
                continue;
            }
            if let AssuranceSource::Agreement(duty) = promise.origin.source {
                promise.origin.evidence.record(duty, &game);
            }
            game.commitments
                .push(AssuranceId::ordinary(self.id, promise));
        }
        if self.service.recent.len() == 12 {
            self.service.recent.remove(0);
        }
        self.service.recent.push(game);
    }

    pub(crate) fn duty_action(&mut self, club: u32, date: NaiveDate, duty: Duty, fulfilled: bool) {
        for p in &mut self.promises {
            if p.origin.club == Some(club)
                && p.origin.source == AssuranceSource::Agreement(duty)
                && (p.made_on..=p.deadline).contains(&date)
            {
                let evidence = &mut p.origin.evidence;
                evidence.eligible = 1;
                evidence.delivered = evidence.delivered.max(u16::from(fulfilled));
            }
        }
    }
}

impl Player {
    /// Second-hand reports have their own bounded, dated record. The original
    /// speaker, teammate and spell identify the incident across retellings.
    pub fn hear_account(
        &mut self,
        witness: u32,
        event: AssuranceId,
        kept: bool,
        day: NaiveDate,
    ) -> bool {
        if witness == self.id
            || witness != event.player
            || event.speaker.is_none()
            || day < event.made_on
            || self.service.testimony.iter().any(|(id, _, _)| *id == event)
        {
            return false;
        }
        if self.service.testimony.len() >= 16 {
            self.service.testimony.remove(0);
        }
        self.service.testimony.push((event, day, kept));
        true
    }

    pub(super) fn testimony_for(&self, coach: u32, date: NaiveDate) -> i32 {
        if self
            .decision_history
            .assurance_outcomes
            .iter()
            .any(|r| r.id.speaker == Some(coach))
        {
            return 0;
        }
        self.service
            .testimony
            .iter()
            .filter(|(id, day, _)| {
                id.speaker == Some(coach) && (0..=180).contains(&(date - *day).num_days())
            })
            .map(|(_, _, kept)| if *kept { 2 } else { -2 })
            .sum::<i32>()
            .clamp(-6, 6)
    }
}
