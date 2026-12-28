//! Edition templates are immutable after world creation. A campaign copies
//! its resolved configuration at the draw, even across a format change.
use super::{AssociationId, CompetitionId, EditionId, TeamLevel};
use crate::league::{LeagueSettings, TieBreakPolicy};
use crate::r#match::MatchRules;
use crate::{CompetitionScope, NationalCompetitionConfig};
use chrono::{Datelike, NaiveDate};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct FootballRules {
    /// Country id -> football confederation. The geographic lookup remains
    /// on CountryInfo for travel, scouting and other non-sporting uses.
    pub affiliations: BTreeMap<u32, u32>,
    pub national_profiles: Vec<NationalRules>,
    pub club_profiles: BTreeMap<CompetitionId, Vec<ClubRules>>,
    pub opening: OpeningEvidence,
}

impl FootballRules {
    pub fn confederation(&self, country_id: u32) -> Option<u32> {
        self.affiliations.get(&country_id).copied()
    }

    pub fn national(&self, id: u32, finals_year: u16) -> Option<&NationalRules> {
        self.national_profiles
            .iter()
            .filter(|p| p.config.id == id && p.from_year <= finals_year)
            .max_by_key(|p| p.from_year)
    }

    pub fn club(&self, id: CompetitionId, start_year: u16) -> Option<&ClubRules> {
        self.club_profiles
            .get(&id)?
            .iter()
            .filter(|p| p.from_year <= start_year)
            .max_by_key(|p| p.from_year)
    }

    pub fn edition(&self, competition: CompetitionId, year: u16) -> Option<EditionId> {
        if let CompetitionId::National(id) = competition {
            return Some(self.national(id, year)?.config.edition_id(year));
        }
        let profile = self.club(competition, year)?;
        Some(EditionId {
            competition,
            association: profile.association,
            level: TeamLevel::Senior,
            start_year: year,
            profile_version: profile.version,
        })
    }

    /// The loader orders profiles by competition and effective year.
    pub fn national_configs(
        &self,
        finals_year: u16,
    ) -> impl Iterator<Item = &NationalCompetitionConfig> {
        self.national_profiles
            .chunk_by(|a, b| a.config.id == b.config.id)
            .filter_map(move |versions| versions.iter().rev().find(|p| p.from_year <= finals_year))
            .map(|p| &p.config)
    }

    /// Refresh draw templates only. Existing campaigns own their version.
    pub(crate) fn refresh_national(
        &self,
        date: NaiveDate,
        continent: Option<u32>,
        configs: &mut Vec<NationalCompetitionConfig>,
    ) {
        let year = match (date.month(), date.day(), continent) {
            (9, 1, Some(_)) => date.year() + 2,
            (6, 1, None) => date.year(),
            _ => return,
        };
        if self.national_profiles.is_empty() {
            return;
        }
        *configs = self
            .national_configs(year as u16)
            .filter(|profile| match (continent, &profile.scope) {
                (None, CompetitionScope::Global) => true,
                (None, CompetitionScope::Continental) => false,
                (Some(id), _) => profile.qualifying_zone_for(id).is_some(),
            })
            .cloned()
            .collect();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileSource {
    Database,
    LegacyDefault,
    Generated,
}

#[derive(Clone, Debug)]
pub struct NationalRules {
    pub from_year: u16,
    pub source: ProfileSource,
    pub config: NationalCompetitionConfig,
    /// Host places are charged against their confederation's direct quota.
    pub hosts_by_year: BTreeMap<u16, Vec<u32>>,
    /// Invitations apply to this competition's qualifying field only.
    pub guests: Vec<u32>,
    /// Number of teams entering the intercontinental playoff by zone.
    pub intercontinental: Vec<PlayoffRoute>,
    pub playoff_places: u32,
}

impl NationalRules {
    pub fn hosts(&self, finals_year: u16) -> &[u32] {
        self.hosts_by_year
            .get(&finals_year)
            .map_or(&[], Vec::as_slice)
    }

    /// A player born on this date remains eligible for the full cycle.
    pub fn birth_cutoff(&self, finals_year: u16) -> Option<NaiveDate> {
        if !self.config.team_level.is_under21() {
            return None;
        }
        NaiveDate::from_ymd_opt(i32::from(finals_year) - 23, 1, 1)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayoffRoute {
    pub confederation: u32,
    pub entrants: u32,
}

#[derive(Clone, Debug)]
pub struct ClubRules {
    pub from_year: u16,
    pub version: u16,
    pub association: AssociationId,
    pub source: ProfileSource,
    pub format: ClubFormat,
    pub match_rules: MatchRules,
    pub tiebreak: TieBreakPolicy,
    pub registration: Registration,
    pub discipline: Discipline,
}

#[derive(Clone, Debug)]
pub enum ClubFormat {
    League {
        settings: LeagueSettings,
        /// Part of the league's promotion allocation, never extra places.
        contested_promotions: u8,
        playoff_entrants: u8,
    },
    Cup {
        settings: LeagueSettings,
        draw: CupDraw,
        neutral_final: bool,
    },
    Continental(ContinentalFormat),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CupDraw {
    Open,
    Seeded,
    Regional,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinentalFormat {
    pub field: u8,
    /// One group denotes a league phase.
    pub groups: u8,
    pub matches_per_club: u8,
    pub pots: u8,
    pub max_opponents_per_association: u8,
    pub automatic: u8,
    pub playoff_teams: u8,
    pub direct_places: u8,
    pub qualifying_places: u8,
    pub draw_month: u8,
    pub draw_day: u8,
    pub neutral_final: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registration {
    Open,
    Passport {
        limit: u8,
    },
    English {
        senior: u8,
        unrestricted: u8,
    },
    Uefa {
        senior: u8,
        local: u8,
        club_trained: u8,
        amendments: u8,
    },
    Libertadores,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Discipline {
    League,
    EnglishLeague,
    DomesticCup,
    Continental,
}

/// Only explicitly sourced records are carried over from before world
/// creation. Missing history requires a preliminary or a deferred edition.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OpeningEvidence {
    pub entries: Vec<OpeningEntry>,
    pub registrations: Vec<RegistrationRecord>,
    pub additional_citizenship: BTreeMap<u32, Vec<u32>>,
    pub exceptions: Vec<ClearanceRecord>,
    pub rivalries: Vec<RivalryRecord>,
    pub honours: Vec<HonourRecord>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct OpeningEntry {
    pub edition: EditionId,
    pub club_ids: Vec<u32>,
    pub source: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RegistrationRecord {
    pub player_id: u32,
    pub club_id: u32,
    pub association: AssociationId,
    pub from: NaiveDate,
    pub through: NaiveDate,
    pub loan: bool,
    pub source: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ClearanceRecord {
    pub player_id: u32,
    pub club_id: u32,
    pub association: AssociationId,
    pub approved_on: NaiveDate,
    pub through: NaiveDate,
    pub source: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RivalryRecord {
    pub clubs: [u32; 2],
    pub source: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct HonourRecord {
    pub edition: EditionId,
    pub club_id: u32,
    pub source: String,
}
