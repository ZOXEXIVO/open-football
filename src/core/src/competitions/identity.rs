//! Competition keys are independent of their storage order and fixture date.
//! A postponed match retains its edition and its original round.

use crate::continent::national::{
    NationalCompetitionConfig, NationalCompetitionPhase, NationalTeamCompetition,
};
use crate::{NationalTeamLevel, Team};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum CompetitionId {
    DomesticLeague(u32),
    DomesticCup(u32),
    Continental(u32),
    National(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum AssociationId {
    Domestic(u32),
    Confederation(u32),
    Global,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum TeamLevel {
    Senior,
    Reserve,
    Under21,
    Youth(u8),
}

impl From<NationalTeamLevel> for TeamLevel {
    fn from(level: NationalTeamLevel) -> Self {
        match level {
            NationalTeamLevel::Senior => Self::Senior,
            NationalTeamLevel::Under21 => Self::Under21,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub struct EditionId {
    pub competition: CompetitionId,
    pub association: AssociationId,
    pub level: TeamLevel,
    /// Local opening year for clubs, destination finals year for internationals.
    pub start_year: u16,
    pub profile_version: u16,
}

/// A split competition can supply either a particular tournament or the
/// combined annual standings. The association and league stay on the source.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub struct SourceSeason {
    pub edition: EditionId,
    pub split: Option<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum RoundId {
    Qualifying { zone: AssociationId, matchday: u8 },
    League { split: Option<u8>, matchday: u8 },
    Group(u8),
    Knockout(u8),
    Playoff(u8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum ParticipantId {
    Club { club_id: u32, team_id: u32 },
    National(u32),
}

impl From<&Team> for ParticipantId {
    fn from(team: &Team) -> Self {
        Self::Club {
            club_id: team.club_id,
            team_id: team.id,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub struct FixtureId {
    pub edition: EditionId,
    pub round: RoundId,
    pub leg: u8,
    pub home: ParticipantId,
    pub away: ParticipantId,
}

impl NationalCompetitionConfig {
    pub fn edition_id(&self, finals_year: u16) -> EditionId {
        EditionId {
            competition: CompetitionId::National(self.id),
            association: self
                .continent_id
                .map_or(AssociationId::Global, AssociationId::Confederation),
            level: self.team_level.into(),
            start_year: finals_year,
            profile_version: self.profile_version,
        }
    }
}

impl NationalTeamCompetition {
    pub fn edition_id(&self) -> EditionId {
        self.config.edition_id(self.cycle_year)
    }

    pub fn fixture_id(
        &self,
        zone: AssociationId,
        phase: &NationalCompetitionPhase,
        group: usize,
        index: usize,
    ) -> FixtureId {
        let (round, home, away) = match phase {
            NationalCompetitionPhase::Qualifying => {
                let f = &self.qualifying_groups[group].fixtures[index];
                (
                    RoundId::Qualifying {
                        zone,
                        matchday: f.matchday,
                    },
                    f.home_country_id,
                    f.away_country_id,
                )
            }
            NationalCompetitionPhase::QualifyingPlayoff => {
                let f = &self.qualifying_playoffs[group][index];
                (
                    RoundId::Playoff(group as u8),
                    f.home_country_id,
                    f.away_country_id,
                )
            }
            NationalCompetitionPhase::GroupStage => {
                let f = &self.tournament_groups[group].fixtures[index];
                (
                    RoundId::Group(f.matchday),
                    f.home_country_id,
                    f.away_country_id,
                )
            }
            NationalCompetitionPhase::Knockout => {
                let bracket = &self.knockout[group];
                let f = &bracket.fixtures[index];
                (
                    RoundId::Knockout(bracket.round.clone() as u8),
                    f.home_country_id,
                    f.away_country_id,
                )
            }
        };
        FixtureId {
            edition: self.edition_id(),
            round,
            leg: 1,
            home: ParticipantId::National(home),
            away: ParticipantId::National(away),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn overlapping_editions_rounds_legs_and_participants_are_distinct() {
        let edition = EditionId {
            competition: CompetitionId::DomesticLeague(7),
            association: AssociationId::Domestic(3),
            level: TeamLevel::Senior,
            start_year: 2026,
            profile_version: 1,
        };
        let key = FixtureId {
            edition,
            round: RoundId::Playoff(1),
            leg: 1,
            home: ParticipantId::Club {
                club_id: 7,
                team_id: 22,
            },
            away: ParticipantId::Club {
                club_id: 22,
                team_id: 7,
            },
        };
        let editions = [
            edition,
            EditionId {
                competition: CompetitionId::DomesticCup(7),
                ..edition
            },
            EditionId {
                association: AssociationId::Confederation(3),
                ..edition
            },
            EditionId {
                level: TeamLevel::Under21,
                ..edition
            },
            EditionId {
                start_year: 2025,
                ..edition
            },
            EditionId {
                profile_version: 2,
                ..edition
            },
        ];
        let mut keys = BTreeSet::from(editions.map(|edition| FixtureId { edition, ..key }));
        assert_eq!(keys.len(), editions.len());
        assert!(keys.insert(FixtureId { leg: 2, ..key }));
        assert!(keys.insert(FixtureId {
            round: RoundId::Knockout(1),
            ..key
        }));
        assert!(keys.insert(FixtureId {
            home: key.away,
            away: key.home,
            ..key
        }));
        assert!(keys.insert(FixtureId {
            home: ParticipantId::National(7),
            ..key
        }));
        assert_ne!(
            SourceSeason {
                edition,
                split: None
            },
            SourceSeason {
                edition,
                split: Some(1)
            }
        );
    }
}
