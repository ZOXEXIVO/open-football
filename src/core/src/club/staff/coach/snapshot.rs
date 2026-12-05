//! Live-match snapshot of the coach's persistent state.
//!
//! The live match runner doesn't carry the head coach's `Staff`
//! across the match boundary — the match engine only needs the
//! pieces that drive its in-flight decisions. [`CoachMatchSnapshot`]
//! is the minimal bundle (memory store + perception profile +
//! match-day strategy) the substitution layer needs to build a
//! [`CoachDecisionEngine`] on the live side of the match.
//!
//! Captured at squad-construction time from the team's head coach
//! and carried through [`MatchSquad`] → [`MatchField`] →
//! [`MatchContext`] so the substitution wrapper can build the engine
//! without reaching back to the league pipeline.

use super::PlayerMatchIntent;
use super::memory::CoachMemoryStore;
use super::strategy::CoachStrategy;
use crate::PlayerFieldPositionGroup;
use crate::club::staff::CoachProfile;
use crate::club::staff::perception::FootballObserver;
use crate::club::staff::perception::RoleAssessment;
use crate::club::staff::perception::RoleReading;
use crate::r#match::squad::selection::TacticalDuty;
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

/// Live-match coach snapshot. Cloned from the head coach at
/// squad-construction time. The memory store is the only field with
/// non-trivial size — and even that is bounded by the squad size.
#[derive(Debug, Clone)]
pub struct CoachMatchSnapshot {
    pub memory: CoachMemoryStore,
    pub profile: CoachProfile,
    pub strategy: CoachStrategy,
    /// The day the fixture is played.
    ///
    /// Carried because the live substitution reads dated state — how far
    /// the coach is backing a man through a slump expires on a date — and
    /// the match engine has no calendar of its own. It used to pass the
    /// first of January 2000, which read as every protection having
    /// lapsed two centuries ago.
    pub date: NaiveDate,
    pub player_intents: FxHashMap<u32, PlayerMatchIntent>,
}

impl CoachMatchSnapshot {
    pub fn new(
        memory: CoachMemoryStore,
        profile: CoachProfile,
        strategy: CoachStrategy,
        date: NaiveDate,
    ) -> Self {
        CoachMatchSnapshot {
            memory,
            profile,
            strategy,
            date,
            player_intents: FxHashMap::default(),
        }
    }
}

/// Matchday readings needed to compare bench options for the job still to do.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BenchAssessment {
    pub duties: [Option<RoleReading>; 3],
    pub goalkeeper: Option<RoleReading>,
}

impl BenchAssessment {
    pub fn from_player(
        player: &crate::Player,
        slot: crate::PlayerPositionType,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) -> Self {
        Self::from_roles(&RoleAssessment::for_squad(player, observer, date), slot)
    }

    pub(crate) fn from_roles(
        roles: &[[RoleAssessment; 3]; 4],
        slot: crate::PlayerPositionType,
    ) -> Self {
        Self {
            duties: roles[slot.position_group().index()].map(RoleAssessment::for_shirt),
            goalkeeper: roles[PlayerFieldPositionGroup::Goalkeeper.index()]
                [TacticalDuty::Support as usize]
                .for_shirt(),
        }
    }

    pub fn level(&self, duty: TacticalDuty) -> f32 {
        self.duties[duty as usize].map_or(90.0, |r| r.level)
    }
}
