//! **What a match is**: when and where it is played, in what competition,
//! with how much riding on it and between whom. The match's weather,
//! pitch, crowd and referee are drawn from these facts
//! (`MatchEnvironment::for_fixture`, `RefereeProfile::draw`), seeded by
//! the fixture so the same fixture always draws the same.

use crate::competitions::FixtureId;
use crate::continent::competitions::CompetitionStage;
use crate::r#match::{MatchRules, Score};
use crate::utils::random::engine::RandomEngine;
use chrono::NaiveDate;
use rand::random;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompetitionKind {
    League,
    DomesticCup,
    Continental,
    International,
    Friendly,
}

impl CompetitionKind {
    /// How much an ordinary fixture of this kind matters, before its own
    /// stage or table says more.
    pub fn importance(self) -> f32 {
        match self {
            CompetitionKind::Friendly => 0.1,
            CompetitionKind::League => 0.45,
            CompetitionKind::DomesticCup => 0.5,
            CompetitionKind::Continental | CompetitionKind::International => 0.6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FixtureContext {
    #[serde(default)]
    pub neutral: bool,
    #[serde(default)]
    pub tie: Option<MatchTie>,
    #[serde(default)]
    pub rules: Option<MatchRules>,
    /// Absent on legacy inputs, friendlies and standalone exhibitions.
    #[serde(default)]
    pub identity: Option<FixtureId>,
    pub date: NaiveDate,
    pub competition: CompetitionKind,
    /// Level after normal time, it goes to extra time and penalties.
    pub knockout: bool,
    /// 0..1, how much rides on it.
    pub importance: f32,
    /// The ground is south of the equator, where the seasons run the
    /// other way.
    pub southern: bool,
    /// Share of the ground expected to be full, 0..1.
    pub gate: f32,
    /// Demand before applying the ground's sellable capacity.
    #[serde(default)]
    pub demand: Option<f32>,
    /// 0..1: a derby.
    pub rivalry: f32,
    /// Seeds everything drawn from the fixture.
    pub seed: u64,
    /// Resolved once on the coordinator before choosing a worker or retrying.
    #[serde(default)]
    pub execution_seed: Option<u64>,
    #[serde(default)]
    pub managers: [Option<u32>; 2],
    #[serde(default)]
    pub continental_round: Option<CompetitionStage>,
    /// First-leg lead from the home side’s perspective on the return night.
    #[serde(default)]
    pub first_leg_lead: Option<i16>,
    #[serde(default)]
    pub cup_edition: Option<u16>,
}

impl FixtureContext {
    pub const EUROPE: u32 = 1;
    pub const SOUTH_AMERICA: u32 = 3;
    const OCEANIA: u32 = 5;
    /// A ground three-quarters full: what is assumed when nobody says.
    const TYPICAL_GATE: f32 = 0.75;

    /// A fixture of `competition` identified by `id` on `date`, at an
    /// ordinary northern ground, between two sides who are not rivals.
    pub fn new(id: &str, date: NaiveDate, competition: CompetitionKind, knockout: bool) -> Self {
        FixtureContext {
            neutral: false,
            tie: None,
            rules: None,
            identity: None,
            date,
            competition,
            knockout,
            importance: competition.importance(),
            southern: false,
            gate: Self::TYPICAL_GATE,
            demand: None,
            rivalry: 0.0,
            seed: Self::seed_of(id, date),
            execution_seed: None,
            managers: [None; 2],
            continental_round: None,
            first_leg_lead: None,
            cup_edition: None,
        }
    }

    pub fn pin_execution(&mut self) {
        self.execution_seed
            .get_or_insert_with(|| RandomEngine::pinned_stream(self.seed).unwrap_or_else(random));
    }

    pub fn with_importance(mut self, importance: f32) -> Self {
        self.importance = importance.clamp(0.0, 1.0);
        self
    }

    pub fn with_tie(mut self, tie: MatchTie) -> Self {
        self.knockout = tie.deciding();
        self.tie = Some(tie);
        self
    }

    /// The continent the ground is on.
    pub fn on_continent(mut self, continent_id: u32) -> Self {
        self.southern = matches!(continent_id, Self::SOUTH_AMERICA | Self::OCEANIA);
        self
    }

    /// How full the ground is expected to be.
    pub fn with_gate(mut self, gate: f32) -> Self {
        self.demand = Some(gate.max(0.0));
        self.gate = gate.clamp(0.0, 1.0);
        self
    }

    pub fn with_rivalry(mut self, rivalry: f32) -> Self {
        self.rivalry = rivalry.clamp(0.0, 1.0);
        self
    }

    pub fn is_friendly(&self) -> bool {
        self.competition == CompetitionKind::Friendly
    }

    /// How long this fixture is likely to take to play, as a rank: a tie
    /// that can go to extra time and penalties, then any competitive match,
    /// then a friendly.
    pub fn expected_length(&self) -> u8 {
        match (self.knockout, self.is_friendly()) {
            (true, _) => 2,
            (false, false) => 1,
            (false, true) => 0,
        }
    }

    /// FNV-1a over the fixture's id and date: stable across runs and
    /// machines, different for every fixture.
    fn seed_of(id: &str, date: NaiveDate) -> u64 {
        let date = date.format("%Y%m%d").to_string();
        id.bytes()
            .chain(date.bytes())
            .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
                (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3)
            })
    }
}

/// Team ids are the playing sides' ids, even for a club competition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchTie {
    FirstLeg,
    Single {
        extra_time: bool,
    },
    ReturnLeg {
        first_home: u32,
        first_away: u32,
        goals: (u8, u8),
        extra_time: bool,
    },
}

impl MatchTie {
    pub fn deciding(self) -> bool {
        !matches!(self, Self::FirstLeg)
    }

    pub fn extra_time(self) -> bool {
        matches!(
            self,
            Self::Single { extra_time: true }
                | Self::ReturnLeg {
                    extra_time: true,
                    ..
                }
        )
    }

    pub fn prior(self, home: u32, away: u32) -> Option<(u8, u8)> {
        match self {
            Self::ReturnLeg {
                first_home,
                first_away,
                goals,
                ..
            } => {
                if home == away {
                    return None;
                }
                if (home, away) == (first_home, first_away) {
                    Some(goals)
                } else if (away, home) == (first_home, first_away) {
                    Some((goals.1, goals.0))
                } else {
                    None
                }
            }
            _ => Some((0, 0)),
        }
    }

    pub fn aggregate(self, score: &Score) -> Option<(u16, u16)> {
        let (home, away) = self.prior(score.home_team.team_id, score.away_team.team_id)?;
        Some((
            u16::from(home) + u16::from(score.home_team.get()),
            u16::from(away) + u16::from(score.away_team.get()),
        ))
    }

    pub fn level(self, score: &Score) -> bool {
        self.aggregate(score)
            .is_some_and(|(home, away)| home == away)
    }

    /// Goals in playing time always take precedence. An invalid or absent
    /// penalty decision leaves a level tie open for recovery.
    pub fn winner(self, score: &Score) -> Option<u32> {
        if !self.deciding() {
            return None;
        }
        let (home, away) = self.aggregate(score)?;
        let decision = home
            .cmp(&away)
            .then(score.home_shootout.cmp(&score.away_shootout));
        if decision.is_eq() {
            None
        } else if decision.is_gt() {
            Some(score.home_team.team_id)
        } else {
            Some(score.away_team.team_id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r#match::TeamScore;

    #[test]
    fn return_uses_playing_sides_and_keeps_kicks_out_of_the_score() {
        let mut score = Score::new(22, 7);
        let tie = |goals| MatchTie::ReturnLeg {
            first_home: 7,
            first_away: 22,
            goals,
            extra_time: true,
        };
        assert_eq!(tie((1, 0)).prior(22, 8), None);
        assert_eq!(MatchTie::FirstLeg.winner(&score), None);
        score.home_team = TeamScore::new_with_score(22, 1);
        score.away_team = TeamScore::new_with_score(7, 1);
        assert_eq!(tie((2, 0)).aggregate(&score), Some((1, 3)));
        assert_eq!(tie((2, 0)).winner(&score), Some(7));
        score.away_team = TeamScore::new(7);
        assert!(tie((1, 0)).level(&score));
        assert_eq!(tie((1, 0)).winner(&score), None);
        score.away_shootout = 5;
        score.home_shootout = 5;
        assert_eq!(tie((1, 0)).winner(&score), None);
        score.home_shootout = 4;
        assert_eq!(tie((1, 0)).winner(&score), Some(7));
        assert_eq!(tie((1, 0)).aggregate(&score), Some((1, 1)));
        assert!(score.won_by(22));
    }
}
