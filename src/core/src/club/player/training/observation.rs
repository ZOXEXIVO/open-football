use crate::club::player::development::{
    MatchFootball, PositionalSkillCeilings, SessionWork, SkillKey,
};
use crate::{Player, TrainingType};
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
                (extra > 0.0).then(|| (key, extra / total))
            })
            .collect();
        let redirected = SkillKey::ALL
            .into_iter()
            .filter_map(|key| {
                let total = combined.reps(key);
                let change = group.reps(key) - ordinary.reps(key);
                (total > 0. && change != 0.).then(|| (key, change / total))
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
    pub work: &'a [f32; SkillKey::ALL.len()],
    pub limits: &'a PositionalSkillCeilings,
    pub targets: [f32; SkillKey::ALL.len()],
    pub remaining: u8,
    pub before: &'a [f32; SkillKey::ALL.len()],
    pub proposed: &'a [f32; SkillKey::ALL.len()],
    /// Share of the positive proposal allowed by the pace of development.
    pub pace_share: f32,
    pub settled: [f32; SkillKey::ALL.len()],
}

pub trait TrainingObserver: Send + Sync {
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
