use crate::club::player::development::{
    DevelopmentGroup, GroupChange, GrowthSource, MatchFootball, PositionalSkillCeilings,
    SessionWork, SkillKey,
};
use crate::{Player, PlayerPositionType, TrainingType};
use chrono::NaiveDate;
use std::sync::{Arc, OnceLock};

/// Where work was offered. An academy has no team ID.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrainingPlace {
    pub club: Option<u32>,
    pub team: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TrainingAvailability {
    InternationalDuty,
    Eligible,
    Injury,
    LowCondition,
    Recovery,
    NoSession,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrainingDay {
    pub congested: bool,
    pub match_day: bool,
    pub after_match: bool,
}

/// Individual work is mixed into the group drill before dose and intensity
/// scale both alike. Keep its fraction of each affected skill for settlement.
pub struct SessionAttribution {
    pub place: TrainingPlace,
    pub session: TrainingType,
    pub coach: u32,
    pub coach_quality: f32,
    pub individual: Vec<(SkillKey, f32)>,
    /// Signed fractions of final repetitions, negative for the donor.
    pub redirected: Vec<(SkillKey, f32)>,
}

impl SessionAttribution {
    pub(crate) fn new(
        ordinary: &SessionWork,
        group: &SessionWork,
        combined: &SessionWork,
        session: TrainingType,
        coach: u32,
        coach_quality: f32,
    ) -> Self {
        let individual = SkillKey::ALL
            .into_iter()
            .filter_map(|key| {
                let total = combined.reps(key);
                let extra = total - group.reps(key);
                if extra > 0.0 {
                    Some((key, extra / total))
                } else {
                    None
                }
            })
            .collect();
        let redirected = SkillKey::ALL
            .into_iter()
            .filter_map(|key| {
                let total = combined.reps(key);
                let change = group.reps(key) - ordinary.reps(key);
                if total > 0.0 && change != 0.0 {
                    Some((key, change / total))
                } else {
                    None
                }
            })
            .collect();
        Self {
            place: TrainingPlace::default(),
            session,
            coach,
            coach_quality,
            individual,
            redirected,
        }
    }
}

pub struct TrainingOpportunity<'a> {
    pub date: NaiveDate,
    pub place: TrainingPlace,
    pub day: TrainingDay,
    pub session: Option<&'a TrainingType>,
    pub status: TrainingAvailability,
    pub count: u8,
}

pub enum TrainingDelivery<'a> {
    Academy(TrainingPlace, &'a SessionWork),
    Squad {
        attribution: &'a SessionAttribution,
        specialist_delivered: Option<bool>,
    },
}

/// Borrowed only for a census callback. Match prices belong to the played
/// slot. Only positive work has a calculated limit.
pub struct GrowthObservation<'a> {
    pub prices: Option<&'a [f32; SkillKey::ALL.len()]>,
    pub source: GrowthSource,
    pub work: Option<&'a [f32; SkillKey::ALL.len()]>,
    pub limits: Option<&'a PositionalSkillCeilings>,
    pub targets: [f32; SkillKey::ALL.len()],
    pub remaining: u8,
    pub before: &'a [f32; SkillKey::ALL.len()],
    pub proposed: &'a [f32; SkillKey::ALL.len()],
    pub date: NaiveDate,
    pub opening_position: PlayerPositionType,
    pub played: Option<PlayerPositionType>,
    pub groups: [GroupChange; DevelopmentGroup::COUNT],
    pub prior_high: [f32; SkillKey::ALL.len()],
    pub cost: [f64; SkillKey::ALL.len()],
    pub position_fraction: f64,
    pub over: bool,
    pub clipped: bool,
    pub excluded: u64,
    pub below_precision: u64,
    pub settled: [f32; SkillKey::ALL.len()],
}

pub trait TrainingObserver: Send + Sync {
    /// Detailed event tracing for sources outside practice and matches.
    fn trace_changes(&self, _player: u32) -> bool {
        false
    }
    fn growth(&self, _player: &Player, _work: GrowthObservation<'_>) {}
    fn planned(&self, player: &Player, opportunity: TrainingOpportunity<'_>);
    fn academy_games(&self, player: &Player, place: TrainingPlace, football: &MatchFootball);
    fn delivered(
        &self,
        player: &Player,
        date: NaiveDate,
        work: &SessionWork,
        delivery: TrainingDelivery<'_>,
    );
}

static OBSERVER: OnceLock<Arc<dyn TrainingObserver>> = OnceLock::new();

pub struct TrainingObservation;

impl TrainingObservation {
    pub fn install(observer: Arc<dyn TrainingObserver>) -> bool {
        OBSERVER.set(observer).is_ok()
    }

    pub(crate) fn reader() -> Option<&'static dyn TrainingObserver> {
        OBSERVER.get().map(Arc::as_ref)
    }
}
