use super::helpers::PlayerAvailability;
use super::model::{EligibilityDecision, EligibilityEvaluator, EligibilityReason};
use super::{MatchPlayer, OmittedPlayer, ScoringEngine, SelectionContext};
use crate::club::staff::CoachSquadPlan;
use crate::{
    Club, Player, PlayerPositionType, RoleLevels, SelectionOmissionReason, Staff, Team, TeamType,
};
#[cfg(test)]
use std::cell::RefCell;
use std::sync::{Arc, OnceLock};

/// Read the pool after physical, registration, call-up and emergency gates,
/// while the plan that scored these candidates is still in scope.
pub struct SelectionPool<'a> {
    pub team: &'a Team,
    pub staff: &'a Staff,
    pub context: &'a SelectionContext,
    pub plan: &'a CoachSquadPlan,
    pub offered: &'a [&'a Player],
    pub available: &'a [&'a Player],
    pub(super) contest: Option<Contest<'a>>,
}

/// References into the actual selection pass. No second team selection,
/// rating refresh or random draw is needed to explain a missed start.
pub(super) struct Contest<'a> {
    pub positions: &'a [PlayerPositionType],
    pub ordinary: &'a [&'a Player],
    pub starters: &'a [&'a Player],
    pub bench: &'a [&'a Player],
    pub eleven: &'a [MatchPlayer],
    pub omissions: &'a [OmittedPlayer],
    pub engine: &'a ScoringEngine,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoanConsideration {
    pub eligibility: CandidateEligibility,
    pub position: Option<PlayerPositionType>,
    pub fits: Option<bool>,
    pub readiness: f32,
    pub ordinary: bool,
    pub starter_pool: bool,
    pub bench_pool: bool,
    pub selected_at: Option<PlayerPositionType>,
    pub reason: Option<SelectionOmissionReason>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoanOmission {
    Unavailable(CandidateEligibility),
    OutsideStarterGroup,
    NoMatchingPosition,
    PreferredAlternative(SelectionOmissionReason),
    UnusedSubstitute,
    Unknown,
}

impl LoanConsideration {
    pub fn omission(&self, started: bool, bench: bool, entered: bool) -> Option<LoanOmission> {
        use LoanOmission::*;
        if started || entered {
            return None;
        }
        Some(if !self.eligibility.in_pool() {
            Unavailable(self.eligibility)
        } else if bench {
            UnusedSubstitute
        } else if self.fits == Some(false) {
            NoMatchingPosition
        } else if !self.starter_pool {
            OutsideStarterGroup
        } else {
            self.reason.map_or(Unknown, PreferredAlternative)
        })
    }
}

impl SelectionPool<'_> {
    /// Compare the actual selection reading with training at this club when
    /// an incoming player misses the ordinary group. No observer can feed
    /// the comparison back into the selection.
    #[cfg(feature = "career-census")]
    pub fn loan_evidence(&self, player: &Player, slot: PlayerPositionType) -> Option<[f32; 4]> {
        use super::TacticalDuty;
        use crate::club::staff::perception::{FootballObserver, RoleAssessment};
        let engine = self.contest.as_ref()?.engine;
        let duty = TacticalDuty::for_shirt(slot, self.team.tactics.as_ref());
        let observer = FootballObserver::Coach {
            staff: self.staff,
            profile: &engine.profile,
            club: Some(self.team.club_id),
            team: Some(self.team.id),
        };
        let used = engine.reading_for(player, slot, duty).for_shirt();
        let local =
            RoleAssessment::placement(player, slot, duty, observer, self.context.date).for_shirt();
        Some([
            used.map_or(0.0, |r| r.level),
            used.map_or(0.0, |r| r.confidence),
            local.map_or(0.0, |r| r.level),
            local.map_or(0.0, |r| r.confidence),
        ])
    }

    pub fn consideration(&self, p: &Player) -> Option<LoanConsideration> {
        let contest = self.contest.as_ref()?;
        let position = p
            .contract_loan
            .as_ref()?
            .loan_playing_time
            .as_ref()
            .map(|r| r.position);
        let contains = |pool: &[&Player]| pool.iter().any(|q| q.id == p.id);
        Some(LoanConsideration {
            eligibility: CandidateEligibility::of(
                self,
                p,
                self.team.players.contains(p.id),
                contains(self.available),
            ),
            position,
            fits: position.map(|s| {
                contest.positions.contains(&s) && RoleLevels::of(&p.positions).can_play(s)
            }),
            readiness: contest.engine.match_readiness(p),
            ordinary: contains(contest.ordinary),
            starter_pool: contains(contest.starters),
            bench_pool: contains(contest.bench),
            selected_at: contest
                .eleven
                .iter()
                .find(|q| q.id == p.id)
                .map(|q| q.tactical_position.current_position),
            reason: contest
                .omissions
                .iter()
                .find(|o| o.player_id == p.id)
                .map(|o| o.context.reason),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateEligibility {
    Available,
    Limited(EligibilityReason),
    Readmitted(EligibilityReason),
    Blocked(EligibilityReason),
    AboveRegistrationAge,
    SupplementNotTaken,
}

impl CandidateEligibility {
    pub fn in_pool(self) -> bool {
        matches!(
            self,
            Self::Available | Self::Limited(_) | Self::Readmitted(_)
        )
    }

    pub fn of(pool: &SelectionPool<'_>, player: &Player, own: bool, accepted: bool) -> Self {
        let ctx = pool.context;
        let ruling =
            EligibilityEvaluator::evaluate(player, &ctx.eligibility, ctx.date, ctx.is_friendly);
        if accepted {
            return match ruling {
                EligibilityDecision::Withheld { reason }
                | EligibilityDecision::HardBlocked { reason } => Self::Readmitted(reason),
                EligibilityDecision::SoftLimited { reason, .. } => Self::Limited(reason),
                _ if !PlayerAvailability::is_available(player, ctx.is_friendly) => {
                    Self::Readmitted(EligibilityReason::BelowPreferredCondition)
                }
                _ => Self::Available,
            };
        }
        if !own
            && !pool
                .team
                .team_type
                .can_register_guest(player.birth_date, ctx.date)
        {
            return Self::AboveRegistrationAge;
        }
        match ruling {
            EligibilityDecision::Withheld { reason }
            | EligibilityDecision::HardBlocked { reason } => Self::Blocked(reason),
            _ if !ctx.is_friendly && player.player_attributes.is_banned => {
                Self::Blocked(EligibilityReason::SuspendedInCompetition)
            }
            _ if !PlayerAvailability::is_available(player, ctx.is_friendly) => {
                Self::Blocked(EligibilityReason::BelowPreferredCondition)
            }
            _ => Self::SupplementNotTaken,
        }
    }
}

#[derive(Clone, Copy)]
pub struct CandidateOrigin {
    pub player: u32,
    pub team: Option<(u32, TeamType)>,
}

pub trait SelectionObserver: Sync + Send {
    /// An opaque receipt returned on this side's actual sheet. Zero means
    /// this selection was not observed.
    fn selected(&self, pool: SelectionPool<'_>) -> u64;
}

static READER: OnceLock<Arc<dyn SelectionObserver>> = OnceLock::new();

#[cfg(test)]
thread_local! {
    static FIXTURE: RefCell<Option<Arc<dyn SelectionObserver>>> = const { RefCell::new(None) };
}

pub struct SelectionObservation;

impl SelectionObservation {
    pub fn install(reader: Arc<dyn SelectionObserver>) -> bool {
        READER.set(reader).is_ok()
    }

    pub(crate) fn read(pool: SelectionPool<'_>) -> u64 {
        #[cfg(test)]
        if let Some(reader) = FIXTURE.with_borrow(Clone::clone) {
            return reader.selected(pool);
        }
        READER.get().map_or(0, |reader| reader.selected(pool))
    }

    #[cfg(test)]
    pub(super) fn observe_fixture<T>(
        reader: Arc<dyn SelectionObserver>,
        run: impl FnOnce() -> T,
    ) -> T {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                FIXTURE.take();
            }
        }
        assert!(FIXTURE.replace(Some(reader)).is_none());
        let _reset = Reset;
        run()
    }

    pub(crate) fn origins(club: Option<&Club>) -> Vec<CandidateOrigin> {
        let Some(club) = club.filter(|_| READER.get().is_some()) else {
            return Vec::new();
        };
        club.teams
            .iter()
            .flat_map(|t| {
                t.players.iter().map(|p| CandidateOrigin {
                    player: p.id,
                    team: Some((t.id, t.team_type)),
                })
            })
            .chain(club.academy.players.iter().map(|p| CandidateOrigin {
                player: p.id,
                team: None,
            }))
            .collect()
    }
}
