use super::{AppearanceCompetition, AppearanceContext, AppearanceEvidence};
use crate::continent::competitions::{
    CHAMPIONS_LEAGUE_SLUG, CONFERENCE_LEAGUE_SLUG, COPA_LIBERTADORES_SLUG, CompetitionStage,
    EUROPA_LEAGUE_SLUG,
};
use crate::{Player, TeamType};
use chrono::{Datelike, NaiveDate};
use std::sync::{Arc, Mutex, Weak};

/// A market pass shares one immutable reading. The retained examples are the
/// actual appearances that best explain interest in each competition.
#[derive(Clone, Debug, Default)]
pub struct RecruitmentExperience(Option<Arc<RecruitmentRecord>>);

#[derive(Default, Debug)]
struct RecruitmentRecord {
    appearances: u32,
    weight: f32,
    illustrations: Vec<(usize, f32, RecruitmentObservation)>,
}

/// One concrete example and the documented total for its fielding side that season.
#[derive(Clone, Debug)]
pub struct RecruitmentObservation {
    pub example: AppearanceEvidence,
    pub side_total: AppearanceTotal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppearanceTotal {
    pub appearances: u32,
    pub starts: Option<u32>,
    pub minutes: Option<u32>,
}

impl AppearanceTotal {
    pub fn from_evidence(row: &AppearanceEvidence) -> Self {
        Self {
            appearances: u32::from(row.appearances),
            starts: row.starts.map(u32::from),
            minutes: row.minutes,
        }
    }

    pub(super) fn add(&mut self, row: &AppearanceEvidence) {
        self.appearances += u32::from(row.appearances);
        self.starts = self
            .starts
            .zip(row.starts)
            .map(|(sum, n)| sum + u32::from(n));
        self.minutes = self.minutes.zip(row.minutes).map(|(sum, n)| sum + n);
    }
}

impl RecruitmentObservation {
    pub(crate) fn same_fixture(&self, other: &Self) -> bool {
        let a = &self.example.context;
        let b = &other.example.context;
        a.fixture_id == b.fixture_id
            && (a.fixture_id.is_some() || a.date == b.date)
            && a.competition_slug == b.competition_slug
            && a.team_id == b.team_id
            && a.national_side == b.national_side
    }

    /// Identify the performance the scout could witness and total only that
    /// fielding side's documented appearances to the day of the visit.
    pub fn from_fixture(
        player: &Player,
        fixture: &str,
        team: u32,
        date: NaiveDate,
    ) -> Option<Self> {
        let example = player.public_appearances(date).find(|row| {
            row.context.fixture_id.as_deref() == Some(fixture)
                && row.context.date == Some(date)
                && row.context.team_id == Some(team)
                && row.appearances > 0
        })?;
        let mut rows = player
            .public_appearances(date)
            .filter(|row| Self::same_side(&row.context, &example.context));
        let mut side_total = AppearanceTotal::from_evidence(rows.next()?);
        for row in rows {
            side_total.add(row);
        }
        Some(Self {
            example: example.clone(),
            side_total,
        })
    }

    fn same_side(a: &AppearanceContext, b: &AppearanceContext) -> bool {
        a.season == b.season
            && match (a.team_id, b.team_id) {
                (Some(left), Some(right)) => left == right,
                _ => !a.side.slug.is_empty() && a.side.slug == b.side.slug,
            }
    }

    pub(crate) fn same_reading(&self, other: &Self) -> bool {
        let a = &self.example.context;
        let b = &other.example.context;
        self.side_total == other.side_total
            && a.fixture_id == b.fixture_id
            && a.date == b.date
            && a.season == b.season
            && a.competition_slug == b.competition_slug
            && a.round == b.round
            && a.side.slug == b.side.slug
            && a.team_id == b.team_id
    }
}

/// Each published squad and each independent player clone starts cold.
/// Weak references identify the ordered, copy-on-write competition slices
/// without keeping old match logs alive after a correction or rollover.
#[derive(Debug, Default)]
pub(crate) struct RecruitmentCache(Mutex<Option<Box<Career>>>);

impl Clone for RecruitmentCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Debug)]
struct Career {
    sources: Vec<Weak<Vec<AppearanceEvidence>>>,
    games: Vec<Game>,
    totals: Vec<AppearanceTotal>,
    appearances: u32,
    since: NaiveDate,
    next: Option<NaiveDate>,
    last: Option<(NaiveDate, RecruitmentExperience)>,
}

/// Only the inputs to daily ageing. The five winning examples are looked
/// up in the original evidence, so no second copy of the log is needed.
#[derive(Debug)]
struct Game {
    played: Option<NaiveDate>,
    involvement: f32,
    scale: f32,
    source: u32,
    row: u32,
    side: u32,
    season: u16,
    competition: u8,
}

impl Career {
    fn matches(&self, player: &Player, date: NaiveDate) -> bool {
        date >= self.since
            && date.year() == self.since.year()
            && self.next.is_none_or(|next| date < next)
            && player
                .career_appearance_sources()
                .map(Arc::as_ptr)
                .eq(self.sources.iter().map(Weak::as_ptr))
    }

    fn collect(player: &Player, date: NaiveDate) -> Self {
        let mut sources = Vec::new();
        let mut games = Vec::new();
        let mut totals: Vec<(&AppearanceContext, AppearanceTotal)> = Vec::new();
        let mut appearances = 0;
        // An imported season becomes eligible in its calendar year. Within
        // a year only crossing an actual fixture date changes membership.
        let mut since = date.with_ordinal(1).expect("first day of the year");
        let mut next: Option<NaiveDate> = None;
        for (source, rows) in player.career_appearance_sources().enumerate() {
            sources.push(Arc::downgrade(rows));
            games.reserve(rows.len());
            for (row, appearance) in rows.iter().enumerate() {
                let context = &appearance.context;
                if !appearance.senior_club() || i32::from(context.season) > date.year() {
                    continue;
                }
                if let Some(played) = context.date {
                    if played > date {
                        next = Some(next.map_or(played, |d| d.min(played)));
                        continue;
                    }
                    since = since.max(played);
                }
                let side = if let Some(index) = totals
                    .iter()
                    .position(|(side, _)| RecruitmentObservation::same_side(side, context))
                {
                    totals[index].1.add(appearance);
                    index
                } else {
                    totals.push((context, AppearanceTotal::from_evidence(appearance)));
                    totals.len() - 1
                };
                appearances += u32::from(appearance.appearances);
                games.push(Game {
                    source: source as u32,
                    row: row as u32,
                    side: side as u32,
                    season: context.season,
                    played: context.date,
                    involvement: RecruitmentExperience::involvement(appearance),
                    scale: f32::from(appearance.appearances).sqrt(),
                    competition: match context.competition_slug.as_str() {
                        CHAMPIONS_LEAGUE_SLUG => 1,
                        EUROPA_LEAGUE_SLUG => 2,
                        CONFERENCE_LEAGUE_SLUG => 3,
                        COPA_LIBERTADORES_SLUG => 4,
                        _ => 0,
                    },
                });
            }
        }
        Self {
            sources,
            games,
            appearances,
            since,
            next,
            totals: totals.into_iter().map(|(_, total)| total).collect(),
            last: None,
        }
    }

    fn read(&mut self, date: NaiveDate) -> RecruitmentExperience {
        if self.appearances == 0 {
            return RecruitmentExperience::default();
        }
        if let Some((at, cached)) = &self.last
            && date == *at
        {
            return cached.clone();
        }
        // Keep the original accumulation order. Each fixture ages at its
        // own rate, so even the best example can change between matches.
        let mut weight = 0.0;
        let mut best: [Option<(f32, &Game)>; 5] = [None; 5];
        for game in &self.games {
            let days = game.played.map_or_else(
                || f32::from((date.year() - i32::from(game.season)) as u16) * 365.0,
                |played| (date - played).num_days() as f32,
            );
            let value = game.involvement / (1.0 + days / 150.0).powi(2);
            weight += value * game.scale;
            let sample = &mut best[usize::from(game.competition)];
            if sample.is_none_or(|(w, g)| value > w || (value == w && game.played > g.played)) {
                *sample = Some((value, game));
            }
        }
        let mut illustrations = Vec::with_capacity(best.iter().flatten().count());
        for (index, item) in best.into_iter().enumerate() {
            let Some((value, game)) = item else { continue };
            let rows = self.sources[game.source as usize]
                .upgrade()
                .expect("player still holds the matched statistics");
            let observation = RecruitmentObservation {
                example: rows[game.row as usize].clone(),
                side_total: self.totals[game.side as usize],
            };
            illustrations.push((index, value, observation));
        }
        let result = RecruitmentExperience(Some(Arc::new(RecruitmentRecord {
            appearances: self.appearances,
            weight,
            illustrations,
        })));
        self.last = Some((date, result.clone()));
        result
    }
}

impl RecruitmentExperience {
    pub fn read(player: &Player, date: NaiveDate) -> Self {
        if player.career_appearance_sources().next().is_none() {
            return Self::default();
        }
        let mut cache = player
            .recruitment_cache
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if cache
            .as_ref()
            .is_none_or(|career| !career.matches(player, date))
        {
            *cache = Some(Box::new(Career::collect(player, date)));
        }
        cache.as_mut().expect("career prepared").read(date)
    }

    fn involvement(appearance: &AppearanceEvidence) -> f32 {
        let context = &appearance.context;
        let per_game =
            appearance.minutes.unwrap_or(0) as f32 / f32::from(appearance.appearances.max(1));
        let minutes = (per_game / 90.0).clamp(0.0, 1.0);
        let first_team = match context.team_type {
            Some(TeamType::Main) => 1.0,
            Some(_) => 0.6,
            None => 0.35,
        };
        let level = context.observable_standard().unwrap_or(0.35);
        let stage = match context.round {
            Some(CompetitionStage::Final | CompetitionStage::SemiFinals) => 1.4,
            Some(CompetitionStage::QuarterFinals) => 1.3,
            Some(CompetitionStage::RoundOf16 | CompetitionStage::RoundOf32) => 1.15,
            _ => 1.0,
        };
        let cup = if context.competition == Some(AppearanceCompetition::ContinentalCup) {
            1.25
        } else {
            1.0
        };
        first_team
            * (0.50 + 0.75 * minutes + 0.15 * f32::from(appearance.starts.is_some_and(|s| s > 0)))
            * (0.65 + 0.85 * level)
            * stage
            * cup
    }

    pub fn appearances(&self) -> u32 {
        self.0.as_ref().map_or(0, |r| r.appearances)
    }

    /// A saturating contribution to interest, independent of price or ability.
    pub fn recognition(&self) -> f32 {
        self.0.as_ref().map_or(0.0, |r| r.weight / (3.0 + r.weight))
    }

    pub fn sample(&self) -> Option<&RecruitmentObservation> {
        self.0
            .as_ref()?
            .illustrations
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(_, _, e)| e)
    }

    pub(crate) fn tournament_where(
        &self,
        covers: impl Fn(usize, &RecruitmentObservation) -> bool,
    ) -> Option<&RecruitmentObservation> {
        self.0
            .as_ref()?
            .illustrations
            .iter()
            .filter(|(index, weight, e)| *index != 0 && covers(*index, e) && *weight >= 0.12)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(_, _, e)| e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType::Striker;
    use crate::club::player::statistics::TestDisplay;
    use crate::transfers::tests::kit::{TestDate, TestPlayer};
    use chrono::Duration;

    #[test]
    fn recruitment_reuses_one_day_and_revises_the_same_fixture() {
        let day = TestDate::on(2031, 5, 1);
        let mut player = TestPlayer::new(1).build();
        for i in 0..190 {
            TestDisplay::record(&mut player, day - Duration::days(i * 9), Striker, 7.0);
        }
        let first = RecruitmentExperience::read(&player, day);
        let repeat = RecruitmentExperience::read(&player, day);
        assert!(Arc::ptr_eq(
            first.0.as_ref().unwrap(),
            repeat.0.as_ref().unwrap()
        ));
        assert_eq!(first.appearances(), 190);
        let later = RecruitmentExperience::read(&player, day + Duration::days(7));
        assert!(later.recognition() < first.recognition());
        let clone = player.clone();
        assert!(clone.recruitment_cache.0.lock().unwrap().is_none());
        let mut edited = player.statistics.appearance_evidence()[0].clone();
        edited.minutes = Some(0);
        edited.starts = Some(0);
        assert!(!player.statistics.add_appearance_evidence(edited));
        let revised = RecruitmentExperience::read(&player, day);
        assert!(revised.recognition() < first.recognition());
        assert_eq!(first.sample().unwrap().example.context.date, Some(day));
        let now = revised.sample().unwrap();
        assert_eq!(now.example.context.date, Some(day - Duration::days(9)));
        assert_eq!(
            now.side_total.minutes.unwrap(),
            (now.side_total.appearances - 1) * 90
        );
        assert_eq!(
            RecruitmentExperience::read(&clone, day).recognition(),
            first.recognition()
        );
    }

    #[test]
    fn recruitment_visibility_follows_calendar_year_and_fixture_in_both_directions() {
        let day = TestDate::on(2030, 12, 31);
        let mut player = TestPlayer::new(1).build();
        TestDisplay::record(&mut player, day, Striker, 7.0);
        TestDisplay::record(&mut player, day + Duration::days(3), Striker, 7.0);
        let mut imported = player.statistics.appearance_evidence()[1].clone();
        let context = Arc::make_mut(&mut imported.context);
        context.date = None;
        context.fixture_id = None;
        context.team_id = Some(32);
        context.competition_slug = CHAMPIONS_LEAGUE_SLUG.to_owned();
        imported.appearances = 5;
        imported.minutes = Some(450);
        player.statistics.add_appearance_evidence(imported);
        for (offset, count) in [(0, 1), (1, 6), (2, 6), (3, 7), (2, 6), (-1, 0), (3, 7)] {
            let date = day + Duration::days(offset);
            let read = RecruitmentExperience::read(&player, date);
            assert_eq!(read.appearances(), count);
            if count > 1 {
                let cup = read.tournament_where(|i, _| i == 1).unwrap();
                assert_eq!(cup.side_total.appearances, 5);
            }
        }
    }
}
