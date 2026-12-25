use super::{MatchPerformance, PlayerStatistics, TeamInfo};
use crate::continent::competitions::CompetitionStage;
use crate::r#match::MatchResultRaw;
use crate::r#match::PlayerMatchEndStats;
use crate::{NationalTeamLevel, Player, PlayerPositionType, TeamType};
use chrono::{Datelike, NaiveDate};
use std::iter::once;
use std::sync::Arc;

/// The facts that every entrant on one side of a fixture shares. A historical
/// season can document football without identifying the fixture or its level.
#[derive(Debug, Clone)]
pub struct AppearanceContext {
    pub fixture_id: Option<Arc<str>>,
    pub date: Option<NaiveDate>,
    pub season: u16,
    /// Opening draw of the domestic cup, independent of the fielding team's league calendar.
    pub cup_edition: Option<u16>,
    pub club_id: Option<u32>,
    pub national_side: Option<NationalAppearanceSide>,
    pub team_id: Option<u32>,
    pub team_type: Option<TeamType>,
    pub side: TeamInfo,
    pub competition: Option<AppearanceCompetition>,
    pub competition_slug: String,
    pub round: Option<CompetitionStage>,
    pub opponent_team_id: Option<u32>,
    pub opponent_reputation: Option<u16>,
    pub league_reputation: Option<u16>,
    pub standard: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NationalAppearanceSide {
    pub country: u32,
    pub opponent: u32,
    pub level: NationalTeamLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "career-census", derive(serde::Serialize))]
pub enum AppearanceCompetition {
    Friendly,
    League,
    DomesticCup,
    ContinentalCup,
    #[serde(alias = "cup")]
    UnspecifiedCup,
}

impl From<AppearanceCompetition> for super::PlayerStatCompetitionKind {
    fn from(competition: AppearanceCompetition) -> Self {
        match competition {
            AppearanceCompetition::Friendly => Self::Friendly,
            AppearanceCompetition::League => Self::League,
            AppearanceCompetition::DomesticCup => Self::DomesticCup,
            AppearanceCompetition::ContinentalCup => Self::ContinentalCup,
            AppearanceCompetition::UnspecifiedCup => Self::UnspecifiedCup,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppearanceEvidence {
    pub context: Arc<AppearanceContext>,
    pub position: Option<PlayerPositionType>,
    pub performance: Option<MatchPerformance>,
    pub appearances: u16,
    pub starts: Option<u16>,
    pub minutes: Option<u32>,
    pub is_loan: bool,
}

impl AppearanceContext {
    /// Historical competition and opponent standing. The engine's match
    /// standard includes hidden attributes and is not public evidence.
    pub(crate) fn observable_standard(&self) -> Option<f32> {
        use AppearanceCompetition::{ContinentalCup, DomesticCup, UnspecifiedCup};
        let score = |r: u16| (f32::from(r) / 10_000.0).min(1.0);
        let league = self.league_reputation.map(score);
        let opposition = self.opponent_reputation.map(score);
        let cup = matches!(
            self.competition,
            Some(ContinentalCup | DomesticCup | UnspecifiedCup)
        );
        let level = match (league, opposition) {
            (Some(l), Some(o)) if cup => (l + 2.0 * o) / 3.0,
            (Some(l), Some(o)) => (2.0 * l + o) / 3.0,
            _ => league.or(opposition)?,
        };
        // Generated youth leagues already have reduced standing. A parent
        // club's reputation in an age-group record cannot make it a senior tie.
        Some(if self.age_group() {
            level.min(0.24)
        } else {
            level
        })
    }

    pub(crate) fn age_group(&self) -> bool {
        self.team_type.is_some_and(|t| t.is_youth())
            || self.national_side.is_some_and(|s| s.level.is_under21())
    }

    /// Scheduled age-group leagues use the friendly statistics bucket.
    pub(crate) fn youth_league(&self, competition: &str) -> bool {
        self.team_type.is_some_and(|t| t.is_youth())
            && !competition.is_empty()
            && self.side.league_slug == competition
    }
}

impl AppearanceEvidence {
    pub(super) fn senior_club(&self) -> bool {
        self.context.competition != Some(AppearanceCompetition::Friendly)
            && !self.context.team_type.is_some_and(|kind| kind.is_youth())
    }

    fn available_on(&self, as_of: NaiveDate) -> bool {
        self.context.date.map_or_else(
            || i32::from(self.context.season) < as_of.year(),
            |date| date <= as_of,
        )
    }

    pub fn substitute_appearances(&self) -> Option<u16> {
        self.starts
            .and_then(|starts| self.appearances.checked_sub(starts))
    }
}

impl PlayerStatistics {
    pub fn appearance_evidence(&self) -> &[AppearanceEvidence] {
        self.appearances.as_deref().map_or(&[], Vec::as_slice)
    }

    pub fn add_appearance_evidence(&mut self, evidence: AppearanceEvidence) -> bool {
        let rows = Arc::make_mut(self.appearances.get_or_insert_with(Default::default));
        if let Some(key) = &evidence.context.fixture_id
            && let Some(previous) = rows.iter_mut().rev().find(|r| {
                r.context.fixture_id.as_ref() == Some(key)
                    && r.context.competition_slug == evidence.context.competition_slug
                    && r.context.team_id == evidence.context.team_id
                    && r.context.national_side == evidence.context.national_side
            })
        {
            *previous = evidence;
            false
        } else {
            rows.push(evidence);
            true
        }
    }

    fn revise_performance(
        &mut self,
        fixture: &str,
        competition: &str,
        line: &PlayerMatchEndStats,
        mut performance: MatchPerformance,
    ) -> bool {
        let Some(index) = self.appearance_evidence().iter().rposition(|r| {
            r.context.fixture_id.as_deref() == Some(fixture)
                && r.context.competition_slug == competition
        }) else {
            return false;
        };
        let record = &self.appearance_evidence()[index];
        if let Some(prior) = record.performance
            && line.match_rating == line.raw_match_rating
            && prior.engine_rating == Some(line.raw_match_rating)
        {
            performance.rating = prior.rating;
        }
        if record.performance == Some(performance)
            && record.minutes == Some(u32::from(line.minutes_played))
        {
            return true;
        }
        let starter = record.starts == Some(1);
        if let Some(previous) = record.performance.and_then(|p| p.rating)
            && let Some(minutes) = record.minutes.filter(|m| *m > 0)
        {
            let weight = (minutes as f32 / 90.0).clamp(if starter { 0.65 } else { 0.20 }, 1.0);
            self.rating_sum -= previous;
            self.rating_points -= previous * weight;
            self.rating_weight = (self.rating_weight - weight).max(0.0);
            self.rating_matches = self.rating_matches.saturating_sub(1);
            self.average_rating = self.weighted_average_rating();
        }
        self.record_match_rating(
            performance.rating.unwrap_or_default(),
            line.minutes_played,
            starter,
        );
        let row = &mut Arc::make_mut(self.appearances.as_mut().expect("located appearance"))[index];
        row.performance = Some(performance);
        row.minutes = Some(u32::from(line.minutes_played));
        true
    }

    /// The first recorded appearance identifies the spell a stat slice belongs to.
    pub(crate) fn is_loan_spell(&self) -> bool {
        self.appearance_evidence()
            .first()
            .is_some_and(|a| a.is_loan)
    }

    pub(super) fn merge_appearances(&mut self, other: &Self) {
        if let Some(incoming) = &other.appearances {
            if let Some(rows) = &mut self.appearances {
                Arc::make_mut(rows).extend_from_slice(incoming);
            } else {
                self.appearances = Some(Arc::clone(incoming));
            }
        }
    }

    pub fn fielding_side(&self) -> Option<&AppearanceContext> {
        let context = &self.appearance_evidence().first()?.context;
        context.fixture_id.as_ref().map(|_| context.as_ref())
    }
}

impl Player {
    pub(crate) fn revise_club_performance(
        &mut self,
        fixture: &str,
        competition: &str,
        line: &PlayerMatchEndStats,
        raw: &MatchResultRaw,
    ) {
        let performance = MatchPerformance::from_result(line, raw, self.id);
        let revise = |s: &mut PlayerStatistics| {
            s.revise_performance(fixture, competition, line, performance)
        };
        if revise(&mut self.statistics) {
            return;
        }
        if revise(&mut self.friendly_statistics) {
            for entry in &mut self.statistics_history.current_friendlies {
                if revise(&mut entry.statistics) {
                    break;
                }
            }
            return;
        }
        if self
            .cup_statistics_by_competition
            .iter_mut()
            .any(|c| revise(&mut c.statistics))
        {
            self.recompute_cup_statistics();
            return;
        }
        let history = &mut self.statistics_history;
        if history
            .current_secondary
            .iter_mut()
            .any(|s| revise(&mut s.statistics))
            || history
                .current
                .iter_mut()
                .any(|s| revise(&mut s.statistics))
        {
            return;
        }
        let has_fixture = |s: &PlayerStatistics| {
            s.appearance_evidence().iter().any(|r| {
                r.context.fixture_id.as_deref() == Some(fixture)
                    && r.context.competition_slug == competition
            })
        };
        if let Some(slice) = history
            .season_ledger
            .find_mut(|s| has_fixture(&s.statistics))
        {
            revise(&mut slice.statistics);
        }
        if let Some(slice) = history.items.find_mut(|s| has_fixture(&s.statistics)) {
            revise(&mut slice.statistics);
        }
    }
    /// Prior selections at a comparable standard. Experience in a lower
    /// domestic league gives a player a footing for his first continental
    /// outing without making that selection routine.
    pub(crate) fn appearances_at_standard(&self, fixture: &AppearanceContext) -> f32 {
        let mut comparable = 0.0;
        let mut lower_level = 0.0_f32;
        for appearance in self.career_appearance_evidence() {
            let prior = &appearance.context;
            let lower =
                matches!((prior.standard, fixture.standard), (Some(p), Some(f)) if f > p + 0.10);
            let new_tournament = fixture.competition == Some(AppearanceCompetition::ContinentalCup)
                && prior.competition != fixture.competition;
            let count = f32::from(appearance.appearances);
            if lower || new_tournament {
                lower_level = (lower_level + count * 0.05).min(2.0);
            } else if prior.standard.is_none() {
                comparable += count * 0.5;
            } else {
                comparable += count;
            }
            if comparable >= 32.0 {
                break;
            }
        }
        comparable + lower_level
    }

    /// Canonical competition slices in all spells. The rolled-up cup tally
    /// and the legacy copies of frozen seasons describe the same appearances.
    pub fn career_appearance_evidence(&self) -> impl Iterator<Item = &AppearanceEvidence> {
        self.career_appearance_sources()
            .flat_map(|records| records.iter())
            .filter(|e| e.senior_club())
    }

    /// Includes the separate youth, friendly and international records a coach
    /// can consult. The official senior club history has its own narrower remit.
    pub fn public_appearances(
        &self,
        as_of: NaiveDate,
    ) -> impl Iterator<Item = &AppearanceEvidence> {
        self.public_appearance_sources()
            .flat_map(|records| records.iter())
            .filter(move |e| e.available_on(as_of))
    }

    /// How many official appearances he has behind him for one side, in the
    /// shirt he is being judged for. Ungraded imports still document games.
    pub(crate) fn appearances_for_side(
        &self,
        team_id: u32,
        shirt: PlayerPositionType,
        as_of: NaiveDate,
    ) -> u32 {
        self.public_appearances(as_of)
            .filter(|row| {
                row.context.team_id == Some(team_id)
                    && row.context.national_side.is_none()
                    && row.context.competition != Some(AppearanceCompetition::Friendly)
                    && row
                        .position
                        .is_none_or(|p| p.position_group() == shirt.position_group())
            })
            .map(|row| u32::from(row.appearances))
            .sum()
    }

    pub(crate) fn public_appearance_sources(
        &self,
    ) -> impl Iterator<Item = &Arc<Vec<AppearanceEvidence>>> {
        self.club_stat_slices(true)
            .chain(once(&self.friendly_statistics))
            .chain(self.international_statistics.iter().map(|s| &s.statistics))
            .filter_map(|slice| slice.appearances.as_ref())
    }

    pub(super) fn career_appearance_sources(
        &self,
    ) -> impl Iterator<Item = &Arc<Vec<AppearanceEvidence>>> {
        self.club_stat_slices(false)
            .filter_map(|slice| slice.appearances.as_ref())
    }

    fn club_stat_slices(&self, include_friendly: bool) -> impl Iterator<Item = &PlayerStatistics> {
        let history = &self.statistics_history;
        let frozen = history.season_ledger.iter().filter(move |row| {
            include_friendly || row.competition_kind.counts_toward_career_history()
        });
        once(&self.statistics)
            .chain(
                self.cup_statistics_by_competition
                    .iter()
                    .map(|c| &c.statistics),
            )
            .chain(history.current_secondary.iter().map(|s| &s.statistics))
            .chain(history.current.iter().map(|s| &s.statistics))
            .chain(frozen.map(|s| &s.statistics))
            .chain(
                history
                    .items
                    .iter()
                    .filter(|_| history.season_ledger.is_empty())
                    .map(|s| &s.statistics),
            )
    }
}
