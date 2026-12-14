use super::{AppearanceCompetition, AppearanceContext, AppearanceEvidence};
use crate::continent::competitions::{
    CHAMPIONS_LEAGUE_SLUG, CONFERENCE_LEAGUE_SLUG, COPA_LIBERTADORES_SLUG, CompetitionStage,
    EUROPA_LEAGUE_SLUG,
};
use crate::{Player, TeamType};
use chrono::{Datelike, NaiveDate};
use std::sync::Arc;

/// A market pass shares one immutable reading. The retained examples are the
/// actual appearances that best explain interest in each competition.
#[derive(Clone, Debug, Default)]
pub struct RecruitmentExperience(Option<Arc<RecruitmentRecord>>);

#[derive(Default, Debug)]
struct RecruitmentRecord {
    appearances: u32,
    weight: f32,
    illustrations: [Option<(f32, RecruitmentObservation)>; 5],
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

impl RecruitmentExperience {
    pub fn read(player: &Player, date: NaiveDate) -> Self {
        let mut record = RecruitmentRecord::default();
        let mut totals: Vec<(&AppearanceContext, AppearanceTotal)> = Vec::new();
        for appearance in player.career_appearance_evidence() {
            let context = &appearance.context;
            if context.date.is_some_and(|played| played > date)
                || i32::from(context.season) > date.year()
            {
                continue;
            }
            let individual = AppearanceTotal::from_evidence(appearance);
            if context.team_id.is_some() || !context.side.slug.is_empty() {
                if let Some((_, total)) = totals
                    .iter_mut()
                    .find(|(side, _)| RecruitmentObservation::same_side(side, context))
                {
                    total.add(appearance);
                } else {
                    totals.push((context, individual));
                }
            }
            record.appearances += individual.appearances;
            let age_days = context.date.map_or_else(
                || f32::from((date.year() - i32::from(context.season)).max(0) as u16) * 365.0,
                |played| (date - played).num_days() as f32,
            );
            let weight = Self::involvement(appearance) / (1.0 + age_days / 150.0).powi(2);
            record.weight += weight * f32::from(appearance.appearances).sqrt();
            let index = match context.competition_slug.as_str() {
                CHAMPIONS_LEAGUE_SLUG => 1,
                EUROPA_LEAGUE_SLUG => 2,
                CONFERENCE_LEAGUE_SLUG => 3,
                COPA_LIBERTADORES_SLUG => 4,
                _ => 0,
            };
            let sample = &mut record.illustrations[index];
            if sample.as_ref().is_none_or(|(w, e)| {
                weight > *w || (weight == *w && context.date > e.example.context.date)
            }) {
                *sample = Some((
                    weight,
                    RecruitmentObservation {
                        example: appearance.clone(),
                        side_total: individual,
                    },
                ));
            }
        }
        for (_, observation) in record.illustrations.iter_mut().flatten() {
            if let Some((_, total)) = totals.iter().find(|(side, _)| {
                RecruitmentObservation::same_side(side, &observation.example.context)
            }) {
                observation.side_total = *total;
            }
        }
        Self((record.appearances > 0).then(|| Arc::new(record)))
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
            .flatten()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e)| e)
    }

    pub(crate) fn tournament_where(
        &self,
        covers: impl Fn(usize, &RecruitmentObservation) -> bool,
    ) -> Option<&RecruitmentObservation> {
        self.0
            .as_ref()?
            .illustrations
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(|(index, item)| item.as_ref().filter(|(_, a)| covers(index, a)))
            .filter(|(weight, _)| *weight >= 0.12)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e)| e)
    }
}
