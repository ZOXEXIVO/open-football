#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

mod generators;
mod loaders;

use core::competitions::rules::FootballRules;
use loaders::CompiledDatabase;
pub use loaders::staff::{OdbStaff, StaffOdb};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub use loaders::{
    ClubEntity, ClubTeamEntity, ContinentEntity, ContinentLoader, CountryEntity, CountryLoader,
    DataTreeLoader, DomesticCupEntity, ForeignPlayerEntry, HistoryClubEntity, LeagueEntity,
    NamesByCountryEntity, NationalCompetitionEntity, NationalCompetitionLoader, OdbContract,
    OdbLoan, OdbPlayer, OdbPosition, OdbReputation, PlayersOdb,
};

pub use generators::DatabaseGenerator;
use generators::RoleAgeTable;
pub use generators::world_start::WorldStart;

/// id → vector-position indexes over the loaded entity lists. Player
/// hydration resolves clubs/teams/leagues per record (and per history row);
/// the linear scans it replaces were O(clubs) each, which multiplied out to
/// hundreds of millions of iterations at world init on a full database.
struct EntityIndex {
    clubs_by_id: HashMap<u32, usize>,
    /// team id → (club position, team position within the club)
    teams_by_id: HashMap<u32, (usize, usize)>,
    leagues_by_id: HashMap<u32, usize>,
}

pub struct DatabaseEntity {
    pub continents: Vec<ContinentEntity>,
    pub countries: Vec<CountryEntity>,
    pub leagues: Vec<LeagueEntity>,
    pub clubs: Vec<ClubEntity>,
    pub national_competitions: Vec<NationalCompetitionEntity>,
    pub football_rules: Arc<FootballRules>,

    pub names_by_country: Vec<NamesByCountryEntity>,

    /// Names for the clubs that only ever appear in a player's career
    /// history. Not real clubs — no squad, league or page — just enough to
    /// stop a third of every career table rendering with a blank club.
    pub history_club_names: HashMap<u32, String>,

    /// Optional external player database, loaded from `players.odb` next to
    /// the binary. When present, every club referenced by at least one record
    /// is populated from this file instead of via procedural generation.
    pub players_odb: Option<PlayersOdb>,
    pub staff_odb: StaffOdb<'static>,

    /// Lazily-built id indexes; safe to share across the parallel
    /// generation passes.
    index: OnceLock<EntityIndex>,

    /// The ages generated players are drawn from, built from the seed
    /// records' careers on first use.
    role_ages: OnceLock<RoleAgeTable>,
}

impl DatabaseEntity {
    fn index(&self) -> &EntityIndex {
        self.index.get_or_init(|| {
            let mut clubs_by_id = HashMap::with_capacity(self.clubs.len());
            let mut teams_by_id = HashMap::with_capacity(self.clubs.len() * 2);
            for (ci, club) in self.clubs.iter().enumerate() {
                clubs_by_id.insert(club.id, ci);
                for (ti, team) in club.teams.iter().enumerate() {
                    teams_by_id.insert(team.id, (ci, ti));
                }
            }
            let leagues_by_id = self
                .leagues
                .iter()
                .enumerate()
                .map(|(i, l)| (l.id, i))
                .collect();
            EntityIndex {
                clubs_by_id,
                teams_by_id,
                leagues_by_id,
            }
        })
    }

    pub fn club_by_id(&self, id: u32) -> Option<&ClubEntity> {
        self.index().clubs_by_id.get(&id).map(|&i| &self.clubs[i])
    }

    /// Resolve a sub-team id (e.g. a satellite squad folded into its parent)
    /// to the owning club and the team itself.
    pub fn team_by_id(&self, id: u32) -> Option<(&ClubEntity, &ClubTeamEntity)> {
        self.index().teams_by_id.get(&id).map(|&(ci, ti)| {
            let club = &self.clubs[ci];
            (club, &club.teams[ti])
        })
    }

    /// Display name for a club that exists only in career history. Checked
    /// after `club_by_id`/`team_by_id`, never instead of them: a modelled club
    /// resolves to its own record, with a league and a link.
    pub fn history_club_name(&self, id: u32) -> Option<&str> {
        self.history_club_names.get(&id).map(String::as_str)
    }

    pub fn league_by_id(&self, id: u32) -> Option<&LeagueEntity> {
        self.index()
            .leagues_by_id
            .get(&id)
            .map(|&i| &self.leagues[i])
    }

    fn role_ages(&self) -> &RoleAgeTable {
        self.role_ages.get_or_init(|| {
            RoleAgeTable::from_records(self.players_odb.iter().flat_map(PlayersOdb::records))
        })
    }
}

pub struct DatabaseLoader;

impl DatabaseLoader {
    /// Source rows before disabled competitions are filtered and duplicate player
    /// records are merged. The opening census compares these with hydrated squads.
    pub fn source_clubs_and_players() -> (&'static [ClubEntity], &'static [OdbPlayer]) {
        let source = CompiledDatabase::get();
        (&source.clubs, &source.players)
    }

    pub fn load() -> DatabaseEntity {
        let continents = ContinentLoader::load();
        let countries = CountryLoader::load();
        let tree = DataTreeLoader::load(&countries);
        let players_odb = PlayersOdb::load();

        DatabaseEntity {
            continents,
            countries,
            leagues: tree.leagues,
            clubs: tree.clubs,
            national_competitions: NationalCompetitionLoader::load(),
            football_rules: Arc::clone(&CompiledDatabase::get().rules),
            names_by_country: tree.names_by_country,
            history_club_names: CompiledDatabase::get().history_club_names(),
            players_odb,
            staff_odb: StaffOdb::new(&CompiledDatabase::get().staff),
            index: OnceLock::new(),
            role_ages: OnceLock::new(),
        }
    }
}
