use super::{PlayerStatistics, TeamInfo};
use crate::continent::competitions::CompetitionStage;
use crate::{Player, TeamType};
use chrono::NaiveDate;
use std::sync::Arc;

/// The facts that every entrant on one side of a fixture shares. A historical
/// season can document football without identifying the fixture or its level.
#[derive(Debug, Clone)]
pub struct AppearanceContext {
    pub fixture_id: Option<Arc<str>>,
    pub date: Option<NaiveDate>,
    pub season: u16,
    pub club_id: Option<u32>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceCompetition {
    League,
    DomesticCup,
    ContinentalCup,
    #[serde(alias = "cup")]
    UnspecifiedCup,
}

impl From<AppearanceCompetition> for super::PlayerStatCompetitionKind {
    fn from(competition: AppearanceCompetition) -> Self {
        match competition {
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
    pub appearances: u16,
    pub starts: Option<u16>,
    pub minutes: Option<u32>,
    pub is_loan: bool,
}

impl AppearanceEvidence {
    pub fn substitute_appearances(&self) -> Option<u16> {
        self.starts
            .and_then(|starts| self.appearances.checked_sub(starts))
    }
}

impl PlayerStatistics {
    pub fn appearance_evidence(&self) -> &[AppearanceEvidence] {
        self.appearances.as_deref().map_or(&[], Vec::as_slice)
    }

    pub fn add_appearance_evidence(&mut self, evidence: AppearanceEvidence) {
        Arc::make_mut(self.appearances.get_or_insert_with(Default::default)).push(evidence);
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
        let history = &self.statistics_history;
        let frozen = history
            .season_ledger
            .iter()
            .filter(|row| row.competition_kind.counts_toward_career_history());
        std::iter::once(&self.statistics)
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
            .flat_map(PlayerStatistics::appearance_evidence)
    }
}
