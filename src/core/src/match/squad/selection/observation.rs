use super::SelectionContext;
use super::helpers::PlayerAvailability;
use super::model::{EligibilityDecision, EligibilityEvaluator, EligibilityReason};
use crate::club::staff::CoachSquadPlan;
use crate::{Club, Player, Staff, Team, TeamType};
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateEligibility {
    Available,
    Limited(EligibilityReason),
    Readmitted(EligibilityReason),
    Blocked(EligibilityReason),
    AboveRegistrationAge,
    PinnedToFirstTeam,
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
            _ if pool.team.team_type != TeamType::Main && player.is_force_match_selection => {
                Self::PinnedToFirstTeam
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

pub struct SelectionObservation;

impl SelectionObservation {
    pub fn install(reader: Arc<dyn SelectionObserver>) -> bool {
        READER.set(reader).is_ok()
    }

    pub(crate) fn read(pool: SelectionPool<'_>) -> u64 {
        READER.get().map_or(0, |reader| reader.selected(pool))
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
