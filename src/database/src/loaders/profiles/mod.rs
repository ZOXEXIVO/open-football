//! Read versioned competition profiles before any world is generated.
//! Version 1.0 documents may omit the extension. Defaults apply to the
//! original competition identities and never conceal invalid supplied rows.
mod clubs;
mod national;
#[cfg(test)]
mod tests;
mod validation;

use super::{CompiledDatabase, NationalCompetitionEntity};
use core::competitions::rules::{
    ContinentalFormat, CupDraw, FootballRules, OpeningEvidence, PlayoffRoute,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ProfileData {
    pub affiliations: BTreeMap<u32, u32>,
    pub national: Vec<NationalInput>,
    pub continental: Vec<ContinentalInput>,
    pub domestic: Vec<DomesticInput>,
    pub opening: OpeningEvidence,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NationalInput {
    pub from_year: u16,
    pub version: u16,
    pub competition: NationalCompetitionEntity,
    #[serde(default)]
    pub hosts: BTreeMap<u16, Vec<u32>>,
    #[serde(default)]
    pub guests: Vec<u32>,
    #[serde(default)]
    pub intercontinental: Vec<PlayoffRoute>,
    #[serde(default)]
    pub playoff_places: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DomesticInput {
    pub league_id: u32,
    pub from_year: u16,
    pub version: u16,
    pub contested_promotions: u8,
    pub playoff_entrants: u8,
    pub cup_draw: Option<CupDraw>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContinentalInput {
    pub competition_id: u32,
    pub from_year: u16,
    pub version: u16,
    pub format: ContinentalFormat,
}

pub(crate) struct RuleLoader<'a> {
    db: &'a CompiledDatabase,
    confederations: BTreeSet<u32>,
    country_ids: BTreeMap<&'a str, u32>,
}

impl<'a> RuleLoader<'a> {
    pub(crate) fn load(db: &'a CompiledDatabase) -> Result<FootballRules, String> {
        let loader = Self {
            db,
            confederations: db.continents.iter().map(|c| c.id).collect(),
            country_ids: db
                .countries
                .iter()
                .map(|c| (c.code.as_str(), c.id))
                .collect(),
        };
        let mut rules = FootballRules {
            opening: db.football_rules.opening.clone(),
            ..FootballRules::default()
        };
        loader.affiliations(&mut rules)?;
        loader.national(&mut rules)?;
        loader.clubs(&mut rules)?;
        loader.validate(&rules)?;
        Ok(rules)
    }

    fn affiliations(&self, rules: &mut FootballRules) -> Result<(), String> {
        for country in &self.db.countries {
            let default = match country.code.as_str() {
                "cd" | "st" | "xs" => 0,
                "il" | "kz" => 1,
                "gf" | "gy" | "sr" => 2,
                "au" | "gu" | "mp" | "vn" => 4,
                _ => country.continent_id,
            };
            let conf = self
                .db
                .football_rules
                .affiliations
                .get(&country.id)
                .copied()
                .unwrap_or(default);
            if !self.confederations.contains(&conf) {
                return Err(format!(
                    "association {} has unknown confederation {conf}",
                    country.id
                ));
            }
            if rules.affiliations.insert(country.id, conf).is_some() {
                return Err(format!("duplicate association {}", country.id));
            }
        }
        for id in self.db.football_rules.affiliations.keys() {
            if !rules.affiliations.contains_key(id) {
                return Err(format!("football affiliation for unknown association {id}"));
            }
        }
        Ok(())
    }
}
