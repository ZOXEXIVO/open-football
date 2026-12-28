//! Embedded compiled database (`database.db`).
//!
//! The whole game database — continents, countries, national competitions,
//! leagues, clubs, history-club names, names, players and staff — is built by `open-football-database/compiler`
//! into a single gzip-compressed JSON document and embedded at compile time.
//!
//! Parsing happens exactly once per process via [`OnceLock`]; every `*Loader`
//! reads from the cached [`CompiledDatabase`].

use super::profiles::{ProfileData, RuleLoader};
use core::competitions::rules::FootballRules;
use flate2::read::GzDecoder;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Arc, OnceLock};

use serde::Deserialize;

use super::club::{ClubEntity, HistoryClubEntity};
use super::continent::ContinentEntity;
use super::country::{CountryEntity, CountryTransferProfileEntity};
use super::domestic_cup::DomesticCupEntity;
use super::league::LeagueEntity;
use super::names::NamesByCountryEntity;
use super::national::NationalCompetitionEntity;
use super::players::OdbPlayer;
use super::staff::OdbStaff;

pub const SUPPORTED_VERSION: &str = "1.0";

static DATABASE_BYTES: &[u8] = include_bytes!("../data/database.db");

#[derive(Deserialize)]
pub struct CompiledDatabase {
    pub version: String,
    pub continents: Vec<ContinentEntity>,
    pub countries: Vec<CountryEntity>,
    /// Transfer-market priors, keyed by country code. Optional — a database
    /// built before the country cards existed parses to an empty list, and
    /// every pair then falls to `CorridorPrior::derive`.
    #[serde(default)]
    pub country_transfers: Vec<CountryTransferProfileEntity>,
    pub national_competitions: Vec<NationalCompetitionEntity>,
    #[serde(default)]
    pub(crate) football_rules: ProfileData,
    #[serde(skip)]
    pub rules: Arc<FootballRules>,
    /// Named domestic cups, keyed by country slug. Optional — older
    /// databases predate the field and parse to an empty list.
    #[serde(default)]
    pub domestic_cups: Vec<DomesticCupEntity>,
    pub leagues: Vec<LeagueEntity>,
    pub clubs: Vec<ClubEntity>,
    /// Names for clubs that only appear in player career history. Optional —
    /// older databases predate the field and parse to an empty list, which
    /// just restores the old blank-club rendering.
    #[serde(default)]
    pub history_clubs: Vec<HistoryClubEntity>,
    pub names: Vec<NamesByCountryEntity>,
    pub players: Vec<OdbPlayer>,
    #[serde(default)]
    pub staff: Vec<OdbStaff>,
}

static DB: OnceLock<CompiledDatabase> = OnceLock::new();

impl CompiledDatabase {
    /// Shared reference to the decompressed, parsed database. First call
    /// parses; subsequent calls return the cached result. Panics if the
    /// embedded file is missing, malformed, or carries an unsupported
    /// version — all compile-time correctness issues that should never reach
    /// a release binary.
    pub fn get() -> &'static CompiledDatabase {
        DB.get_or_init(|| match Self::decode(DATABASE_BYTES) {
            Ok(db) => db,
            Err(e) => panic!("failed to load embedded database.db: {e}"),
        })
    }

    pub(super) fn decode(compressed: &[u8]) -> Result<CompiledDatabase, String> {
        let mut dec = GzDecoder::new(compressed);
        let mut json = String::new();
        dec.read_to_string(&mut json)
            .map_err(|e| format!("gunzip: {e}"))?;
        let mut parsed: CompiledDatabase =
            serde_json::from_str(&json).map_err(|e| format!("parse: {e}"))?;
        if parsed.version != SUPPORTED_VERSION {
            return Err(format!(
                "unsupported database.db version '{}' (expected '{}')",
                parsed.version, SUPPORTED_VERSION
            ));
        }
        let mut ids = HashSet::with_capacity(parsed.staff.len());
        for member in &parsed.staff {
            if member.id == 0 || !ids.insert(member.id) {
                return Err(format!("invalid or duplicate staff id {}", member.id));
            }
        }
        parsed.rules = Arc::new(RuleLoader::load(&parsed)?);
        Ok(parsed)
    }

    /// Resolve a country code like "mt" → its numeric id. Returns 0 when the
    /// code is empty or unknown (matching the old loader's silent-fallback
    /// behaviour).
    pub fn country_id_for_code(code: &str) -> u32 {
        if code.is_empty() {
            return 0;
        }
        Self::get()
            .countries
            .iter()
            .find(|c| c.code == code)
            .map(|c| c.id)
            .unwrap_or(0)
    }

    /// id → display name for clubs that only appear in player career
    /// history. Empty when the database predates the section, which just
    /// restores the old blank-club rendering.
    pub fn history_club_names(&self) -> HashMap<u32, String> {
        self.history_clubs
            .iter()
            .map(|c| (c.id, c.name.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::CompiledDatabase;
    use crate::{PlayersOdb, StaffOdb};
    use core::club::staff::StaffTitle;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use serde_json::{Value, json};
    use std::io::Write;
    use std::ptr;

    struct Document;

    impl Document {
        fn sample() -> Value {
            let mut player = json!({
                "id":19, "first_name":"Single", "last_name":"", "country_id":1,
                "birth_date":"1990-08-01", "positions":[], "club_id":11,
                "current_ability":90, "potential_ability":94,
                "loan":{"to_club_id":22, "expiration":"2099-06-30"}
            });
            let mut players = vec![player.clone()];
            player.as_object_mut().unwrap().remove("loan");
            player["club_id"] = json!(22);
            players.push(player.clone());
            player["id"] = json!(20);
            player["club_id"] = json!(0);
            players.push(player);
            json!({"version":"1.0","players":players,"continents":[],"countries":[],
                "leagues":[],"national_competitions":[],"clubs":[],"names":[]})
        }

        fn decode(value: &Value) -> Result<CompiledDatabase, String> {
            let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
            gzip.write_all(value.to_string().as_bytes()).unwrap();
            CompiledDatabase::decode(&gzip.finish().unwrap())
        }

        fn member(id: u32) -> Value {
            json!({"id":id, "first_name":"Single", "last_name":"", "country_id":1,
                   "club_id":33, "position":"Coach"})
        }
    }

    #[test]
    fn staff_is_optional_and_ids_are_unique_within_staff() {
        let mut doc = Document::sample();
        assert!(Document::decode(&doc).unwrap().staff.is_empty());
        doc["staff"] = json!([]);
        assert!(Document::decode(&doc).unwrap().staff.is_empty());
        assert_eq!(StaffOdb::new(&[]).max_staff_id(), None);
        for rows in [
            vec![Document::member(0)],
            vec![Document::member(7), Document::member(7)],
        ] {
            doc["staff"] = json!(rows);
            assert!(Document::decode(&doc).err().unwrap().contains("staff id"));
        }
        doc["version"] = json!("2.0");
        assert!(
            Document::decode(&doc)
                .err()
                .unwrap()
                .contains("unsupported")
        );
    }

    #[test]
    fn staff_index_preserves_sparse_rows_and_reserves_ids_outside_the_club_tree() {
        let mut doc = Document::sample();
        let mut member = Document::member(2_000_594_431);
        member["attrs"] = json!({"staff":{"goalkeeping":1}});
        member["squad"] = json!("Reserves");
        member["team_type_hint"] = json!("Second");
        member["potential_ability"] = json!(-85);
        member["contract"] = json!({"started":"2026-01-03"});
        doc["staff"] = json!([member]);
        let db = Document::decode(&doc).unwrap();
        let staff = StaffOdb::new(&db.staff);
        let row = staff.for_club(33)[0];
        assert!(ptr::eq(row, staff.for_club(33)[0]));
        assert!(staff.for_club(11).is_empty());
        assert_eq!(staff.max_staff_id(), Some(2_000_594_431));
        assert!(row.last_name.is_empty() && row.birth_date.is_none());
        assert_eq!(row.squad.as_deref(), Some("Reserves"));
        assert_eq!(row.team_type_hint.as_deref(), Some("Second"));
        assert_eq!(row.potential_ability, Some(-85));
        assert_eq!(row.attrs.staff.goalkeeping, Some(1));
        assert!(row.contract.started.is_some());
        assert!(row.contract.expiration.is_none() && row.contract.salary.is_none());
    }

    #[test]
    fn staff_and_player_registrations_are_independent() {
        let mut doc = Document::sample();
        for with_staff in [false, true] {
            if with_staff {
                let mut rows = [19, 20, 21].map(Document::member);
                rows[1]["player_staff"] = json!(true);
                rows[2]["player_staff"] = json!(true);
                doc["staff"] = json!(rows);
            }
            let db = Document::decode(&doc).unwrap();
            let staff = StaffOdb::new(&db.staff);
            assert_eq!(staff.for_club(33).len(), if with_staff { 3 } else { 0 });
            let players = PlayersOdb::from_players(db.players);
            assert_eq!(players.records().count(), 2);
            assert_eq!(players.max_player_id(), Some(20));
            assert_eq!(players.free_agents()[0].id, 20);
            assert!(!players.has_club(11) && !players.has_club(33));
            let borrowed = &players.for_club(22).unwrap()[0];
            assert_eq!((borrowed.id, borrowed.club_id), (19, 11));
            assert_eq!(borrowed.loan.as_ref().unwrap().to_club_id, 22);
        }
    }

    #[test]
    fn embedded_staff_includes_arteta() {
        let db = CompiledDatabase::get();
        let staff = StaffOdb::new(&db.staff);
        let arteta = staff
            .for_club(602)
            .iter()
            .find(|row| row.id == 6701089)
            .unwrap();
        assert_eq!(arteta.position, StaffTitle::Manager);
        assert_eq!(
            (arteta.first_name.as_str(), arteta.last_name.as_str()),
            ("Mikel", "Arteta")
        );
        assert_eq!(arteta.country_id, 796);
    }
}
