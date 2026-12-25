use super::performance::{MatchSamples, RoleSamples};
use super::senior::{SeniorContext, SeniorEvidence};
use super::{FootballObserver, RoleAssessment};
use crate::TeamType;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::statistics::{AppearanceCompetition, AppearanceEvidence};
use crate::r#match::squad::selection::TacticalDuty;
use crate::{Player, PlayerFieldPositionGroup, PlayerPositionType, PlayerStatistics};
use chrono::{Datelike, NaiveDate};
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
    measured: usize,
    senior: Option<(NaiveDate, SeniorContext, SeniorEvidence)>,
    match_samples: Option<(NaiveDate, MatchSamples)>,
    roles: Option<(NaiveDate, Option<PublicRoles>)>,
    position: Option<PlayerPositionType>,
    reads: [Option<(NaiveDate, RoleAssessment)>; 2],
}

impl Clone for PublicAssessmentCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PublicRecord {
    // A one-off check on a short playing record costs less than preparing
    // three duties. Long careers also benefit on individual shirt checks.
    const LONG_RECORD: usize = 32;

    fn of(player: &Player) -> Self {
        let sources = player
            .public_appearance_sources()
            .map(Arc::downgrade)
            .collect();
        let mut latest = None;
        let mut measured = 0;
        for appearance in player.public_appearances(NaiveDate::MAX) {
            latest = latest.max(appearance.context.date);
            measured += usize::from(appearance.performance.is_some());
        }

        Self {
            sources,
            latest,
            measured,
            senior: None,
            match_samples: None,
            roles: None,
            position: player.positions.primary(),
            reads: [None, None],
        }
    }

    fn matches(&self, player: &Player) -> bool {
        self.position == player.positions.primary()
            && player
                .public_appearance_sources()
                .map(Arc::as_ptr)
                .eq(self.sources.iter().map(Weak::as_ptr))
    }

    fn squad(&mut self, player: &Player, date: NaiveDate) -> ([[RoleSamples; 3]; 4], u32) {
        if self.measured == 0 {
            return Default::default();
        }
        let at = self.basis(date).unwrap_or(date);
        let samples = self.samples(player, at);
        (samples.squad((date - at).num_days() as f32), samples.shirts)
    }

    /// Derive the reference date from the records alone. Historical
    /// queries before the last match still use precisely the rows visible
    /// then. Undated imported records become visible at the turn of a year.
    fn basis(&self, date: NaiveDate) -> Option<NaiveDate> {
        let latest = self
            .latest
            .filter(|&d| d <= date && self.measured >= Self::LONG_RECORD)?;
        Some(latest.max(date.with_ordinal(1)?))
    }

    fn samples(&mut self, player: &Player, date: NaiveDate) -> &MatchSamples {
        if self
            .match_samples
            .as_ref()
            .is_none_or(|(at, _)| *at != date)
        {
            self.match_samples = Some((date, MatchSamples::collect(player, date)));
        }
        &self
            .match_samples
            .as_ref()
            .expect("match evidence initialized")
            .1
    }

    fn duty(
        &mut self,
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        date: NaiveDate,
    ) -> Option<RoleSamples> {
        if let Some(at) = self.basis(date) {
            return Some(
                self.samples(player, at)
                    .duty(slot, duty, (date - at).num_days() as f32),
            );
        }
        let (at, samples) = self.match_samples.as_ref()?;
        (*at == date).then(|| samples.duty(slot, duty, 0.0))
    }
}

impl PublicAssessmentCache {
    fn long_record(player: &Player) -> bool {
        player
            .public_appearance_sources()
            .map(|s| s.len())
            .sum::<usize>()
            >= PublicRecord::LONG_RECORD
    }

    fn record<'a>(
        guard: &'a mut Option<Box<PublicRecord>>,
        player: &Player,
    ) -> &'a mut PublicRecord {
        if guard.as_ref().is_none_or(|record| !record.matches(player)) {
            *guard = Some(Box::new(PublicRecord::of(player)));
        }
        guard.as_deref_mut().expect("public record initialized")
    }

    pub(super) fn squad(&self, player: &Player, date: NaiveDate) -> ([[RoleSamples; 3]; 4], u32) {
        if player.public_appearance_sources().next().is_none() {
            return Default::default();
        }
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        Self::record(&mut guard, player).squad(player, date)
    }

    /// Senior participation changes at a fixture or a calendar year.
    /// Only keep the last club and position, never a coach's private view.
    pub(super) fn senior(
        &self,
        player: &Player,
        context: SeniorContext,
        date: NaiveDate,
    ) -> SeniorEvidence {
        if player.public_appearance_sources().next().is_none() {
            return SeniorEvidence::default();
        }
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let record = Self::record(&mut guard, player);
        let start = date.with_ordinal(1).expect("first day of the year");
        let at = record.latest.map_or(start, |d| d.max(start).min(date));
        if let Some((when, saved, evidence)) = record.senior
            && when == at
            && saved == context
        {
            return evidence;
        }
        let evidence = context.collect(player, date);
        record.senior = Some((at, context, evidence));
        evidence
    }

    /// Reuse the match totals, then release the lock before practice.
    pub(super) fn duty(
        &self,
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        date: NaiveDate,
    ) -> Option<RoleSamples> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(record) = guard.as_deref_mut()
            && record.matches(player)
        {
            return record.duty(player, slot, duty, date);
        }
        if !Self::long_record(player) {
            return None;
        }
        Self::record(&mut guard, player).duty(player, slot, duty, date)
    }

    /// Placement applies practice first. Only use the grouped calculation
    /// on a long record, independently of whether a squad read ran first.
    pub(super) fn placement(
        &self,
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        date: NaiveDate,
    ) -> Option<RoleSamples> {
        if !Self::long_record(player) {
            return None;
        }
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let record = Self::record(&mut guard, player);
        let at = record.basis(date)?;
        Some(
            record
                .samples(player, at)
                .duty(slot, duty, (date - at).num_days() as f32),
        )
    }

    fn roles(&self, player: &Player, date: NaiveDate) -> Option<PublicRoles> {
        player.public_appearance_sources().next()?;
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let record = Self::record(&mut guard, player);
        if record.measured == 0 {
            return None;
        }
        if let Some((at, roles)) = &record.roles
            && *at == date
        {
            return roles.clone();
        }
        let grid = RoleAssessment::assess_squad(
            player,
            FootballObserver::Public,
            date,
            record.squad(player, date).0,
        );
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
        let record = Self::record(&mut guard, player);
        if record.measured == 0 {
            return RoleAssessment::default();
        }
        let Some(at) = date.or(record.latest) else {
            return RoleAssessment::default();
        };
        if let Some((_, read)) = record.reads.iter().flatten().find(|(d, _)| *d == at) {
            return *read;
        }
        let duty = TacticalDuty::for_shirt(position, None);
        let read = RoleAssessment::assess_duty(
            player,
            position,
            duty,
            FootballObserver::Public,
            at,
            record.duty(player, position, duty, at),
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
        Self::average_level(players.iter().map(|p| Self::level_on(p, date)))
    }

    pub(crate) fn average_level(levels: impl Iterator<Item = u8>) -> u8 {
        let (sum, count) = levels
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
    /// A run for this club in the player's own position. A senior start
    /// spends the opportunity, so the same displays cannot keep winning it.
    pub(crate) fn senior_trial(player: &Player, club: u32, date: NaiveDate) -> f32 {
        if !CareerComparison::enabled() || player.positions.is_goalkeeper() {
            return 0.0;
        }
        let role = player.position();
        // One bit per day keeps duplicate fixtures from becoming a run.
        let mut strong_days = 0u64;
        let mut minutes = 0;
        let mut grades = 0.0;
        let mut last_start = None;
        for row in player.public_appearances(date) {
            let ctx = &row.context;
            let (Some(day), Some(tier), Some(competition)) =
                (ctx.date, ctx.team_type, ctx.competition)
            else {
                continue;
            };
            let age = (date - day).num_days();
            if !(1..=42).contains(&age)
                || ctx.club_id != Some(club)
                || ctx.national_side.is_some()
                || (competition == AppearanceCompetition::Friendly
                    && !ctx.youth_league(&ctx.competition_slug))
            {
                continue;
            }
            if tier == TeamType::Main {
                if row.starts.is_some_and(|count| count > 0) {
                    last_start = last_start.max(Some(day));
                }
                continue;
            }
            if row.position != Some(role) || row.appearances != 1 {
                continue;
            }
            let (Some(played), Some(grade)) = (row.minutes, row.performance.and_then(|m| m.rating))
            else {
                continue;
            };
            let played = played.min(90);
            minutes += played;
            grades += grade * played as f32;
            if played >= 45 && grade >= 7.3 {
                strong_days |= 1 << age;
            }
        }
        if strong_days.count_ones() < 3 || minutes < 225 {
            return 0.0;
        }
        let latest = strong_days.trailing_zeros();
        if last_start.is_some_and(|day| (date - day).num_days() <= i64::from(latest)) {
            return 0.0;
        }
        let recency = ((28.0 - latest as f32) / 14.0).clamp(0.0, 1.0);
        let quality = ((grades / minutes as f32 - 7.1) / 0.9).clamp(0.0, 1.0);
        quality * recency
    }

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
