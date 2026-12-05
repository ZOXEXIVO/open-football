use super::{FootballObserver, RoleAssessment};
use crate::club::player::statistics::AppearanceEvidence;
use crate::r#match::squad::selection::TacticalDuty;
use crate::{Player, PlayerFieldPositionGroup, PlayerPositionType, PlayerStatistics};
use chrono::NaiveDate;
use std::sync::{Arc, Mutex, Weak};

/// The observed duties in each position group in which this player has a record.
pub(crate) type PublicRoles = Arc<[(PlayerFieldPositionGroup, [RoleAssessment; 3])]>;

/// Weak references identify the immutable stat slices behind a reading. A new
/// fixture, correction, replacement or closed spell gives the reader a new source.
#[derive(Debug, Default)]
pub(crate) struct PublicAssessmentCache(Mutex<Option<Box<PublicRecord>>>);

#[derive(Debug)]
struct PublicRecord {
    sources: Vec<Weak<Vec<AppearanceEvidence>>>,
    latest: Option<NaiveDate>,
    measured: bool,
    roles: Option<(NaiveDate, Option<PublicRoles>)>,
    position: PlayerPositionType,
    reads: [Option<(NaiveDate, RoleAssessment)>; 2],
}

impl Clone for PublicAssessmentCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PublicRecord {
    fn of(player: &Player, position: PlayerPositionType) -> Self {
        let sources = player
            .public_appearance_sources()
            .map(Arc::downgrade)
            .collect();
        let latest = player
            .public_appearances(NaiveDate::MAX)
            .filter_map(|r| r.context.date)
            .max();
        let measured = player
            .public_appearances(NaiveDate::MAX)
            .any(|r| r.performance.is_some());
        Self {
            sources,
            latest,
            measured,
            roles: None,
            position,
            reads: [None, None],
        }
    }

    fn matches(&self, player: &Player, position: PlayerPositionType) -> bool {
        self.position == position
            && player
                .public_appearance_sources()
                .map(Arc::as_ptr)
                .eq(self.sources.iter().map(Weak::as_ptr))
    }
}

impl PublicAssessmentCache {
    fn record<'a>(
        guard: &'a mut Option<Box<PublicRecord>>,
        player: &Player,
        position: PlayerPositionType,
    ) -> &'a mut PublicRecord {
        if guard
            .as_ref()
            .is_none_or(|record| !record.matches(player, position))
        {
            *guard = Some(Box::new(PublicRecord::of(player, position)));
        }
        guard.as_deref_mut().expect("public record initialized")
    }

    fn roles(&self, player: &Player, date: NaiveDate) -> Option<PublicRoles> {
        player.public_appearance_sources().next()?;
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let record = Self::record(&mut guard, player, player.position());
        if !record.measured {
            return None;
        }
        if let Some((at, roles)) = &record.roles
            && *at == date
        {
            return roles.clone();
        }
        let grid = RoleAssessment::for_squad(player, FootballObserver::Public, date);
        let groups: Vec<_> = PlayerFieldPositionGroup::ALL
            .into_iter()
            .zip(grid)
            .filter(|(_, duties)| duties.iter().any(|r| r.established.is_some()))
            .collect();
        let roles: Option<PublicRoles> = (!groups.is_empty()).then(|| Arc::from(groups));
        record.roles = Some((date, roles.clone()));
        roles
    }

    fn read(&self, player: &Player, date: Option<NaiveDate>) -> RoleAssessment {
        if player.public_appearance_sources().next().is_none() {
            return RoleAssessment::default();
        }
        let position = player.position();
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let record = Self::record(&mut guard, player, position);
        if !record.measured {
            return RoleAssessment::default();
        }
        let Some(at) = date.or(record.latest) else {
            return RoleAssessment::default();
        };
        if let Some((_, read)) = record.reads.iter().flatten().find(|(d, _)| *d == at) {
            return *read;
        }
        let read = RoleAssessment::read(
            player,
            position,
            TacticalDuty::Support,
            FootballObserver::Public,
            at,
        );
        record.reads[usize::from(Some(at) == record.latest)] = Some((at, read));
        read
    }
}

/// General public assessment for callers that work on the current squad.
pub struct AbilityEstimator;

impl AbilityEstimator {
    pub(crate) fn latest(player: &Player) -> Option<NaiveDate> {
        player
            .public_appearances(NaiveDate::MAX)
            .filter_map(|row| row.context.date)
            .chain(player.training_history.session_reports().map(|s| s.date))
            .max()
    }

    pub fn observable_level(player: &Player) -> u8 {
        player
            .public_assessment
            .read(player, None)
            .for_shirt()
            .map_or(0, |r| r.level.round() as u8)
    }

    /// Public estimate for this shirt on the decision date. Zero denotes an unassessed player
    /// in older market records whose numeric level cannot represent an absent observation.
    pub fn level_on(player: &Player, date: NaiveDate) -> u8 {
        Self::on(player, date)
            .for_shirt()
            .map_or(0, |r| r.level.round() as u8)
    }

    pub fn squad_level(players: &crate::PlayerCollection, date: NaiveDate) -> u8 {
        let (sum, count) = players
            .iter()
            .map(|p| Self::level_on(p, date))
            .filter(|&level| level > 0)
            .fold((0u32, 0u32), |(sum, count), level| {
                (sum + u32::from(level), count + 1)
            });
        sum.checked_div(count).unwrap_or(0) as u8
    }

    pub(crate) fn roles(player: &Player, date: NaiveDate) -> Option<PublicRoles> {
        player.public_assessment.roles(player, date)
    }

    pub fn on(player: &Player, date: NaiveDate) -> RoleAssessment {
        player.public_assessment.read(player, Some(date))
    }
}

/// Coach-observable season form for a development player, read from the
/// stats bucket that actually carries his football. Youth-league fixtures
/// are friendly-flagged and book into the friendly bucket; senior
/// football books into the official one — so any consumer judging a
/// prospect's "season" (pro-contract merit, senior call-up form, the
/// development selector's merit term) must read the busier of the two,
/// not assume the official counters.
pub struct DevelopmentFormEvidence;

impl DevelopmentFormEvidence {
    /// The busier of the friendly / official buckets and its appearance
    /// count (starts + sub cameos).
    fn bucket(player: &Player) -> (&PlayerStatistics, u16) {
        let friendly = &player.friendly_statistics;
        let official = &player.statistics;
        let friendly_apps = friendly.played + friendly.played_subs;
        let official_apps = official.played + official.played_subs;
        if friendly_apps >= official_apps {
            (friendly, friendly_apps)
        } else {
            (official, official_apps)
        }
    }

    /// Appearances in the season bucket that carries the player's football.
    pub fn games(player: &Player) -> u16 {
        Self::bucket(player).1
    }

    /// Reliability-regressed season rating from the carrying bucket; 0.0
    /// when there is no sample at all.
    pub fn regressed_rating(player: &Player) -> f32 {
        let (bucket, apps) = Self::bucket(player);
        if apps == 0 {
            return 0.0;
        }
        bucket.realistic_average_rating(player.position().position_group())
    }
}
