//! Player index built from the compiled database.
//!
//! Each [`OdbPlayer`] record corresponds to one JSON file under
//! `data/{cc}/{league}/{club}/players/` in the external data repo;
//! the compiler bundles them into `database.db` and the runtime reads
//! them back through this loader.

use chrono::NaiveDate;
use core::club::player::statistics::AppearanceCompetition;
use core::continent::competitions::CompetitionStage;
use log::info;
use serde::Deserialize;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::compiled::CompiledDatabase;
use crate::generators::world_start::WorldStart;

/// A single player record. Fields with `#[serde(default)]` are optional —
/// the hydrator fills sensible defaults so a minimal scraper output still
/// produces a complete `Player`.
#[derive(Debug, Clone, Deserialize)]
pub struct OdbPlayer {
    pub id: u32,
    pub first_name: String,
    pub last_name: String,
    #[serde(default)]
    pub middle_name: Option<String>,
    #[serde(default)]
    pub nickname: Option<String>,

    pub birth_date: NaiveDate,
    pub country_id: u32,

    /// The club that owns the player's primary contract (parent club).
    /// If the player is on loan, they will still appear in this club's
    /// transfer/contract records even though they physically play for `loan.to_club_id`.
    ///
    /// Defaults to 0 for free agents — players sourced from
    /// `data/{cc}/free_agents/*.json` who belong to no club at all. The
    /// hydrator routes these into `SimulatorData.free_agents` instead of
    /// any club squad.
    #[serde(default)]
    pub club_id: u32,

    /// One or more positions with skill levels (1-20).
    pub positions: Vec<OdbPosition>,

    #[serde(default)]
    pub preferred_foot: Option<String>,
    /// Per-foot ownership level, 0-100 (100 = fully natural foot). Optional —
    /// when absent, blank, or zeroed, levels are derived from `preferred_foot`
    /// at hydration time (right-footed when that is missing too).
    #[serde(default)]
    pub foots: Option<OdbFoots>,
    #[serde(default)]
    pub height: Option<u8>,
    #[serde(default)]
    pub weight: Option<u8>,

    pub current_ability: u8,
    /// Potential ability. Positive values (1..=200) are authoritative.
    /// Negative values follow the Football Manager convention — a scouting
    /// band resolved to a random PA inside its range at hydration time.
    /// Whole bands -1..=-10 step the range by 20 (-10 → 170-200, -9 →
    /// 150-180, … -2 → 10-40, -1 → 0-20); half bands are encoded ×10
    /// (-95 reads "-9.5" → 160-190, -15 → 0-30). Full table in
    /// `generators::player::PotentialAbility`.
    pub potential_ability: i16,

    /// Market value in whole currency units (USD). When omitted the value
    /// calculator derives one from CA/age/reputation.
    #[serde(default)]
    pub value: Option<u32>,

    #[serde(default)]
    pub reputation: Option<OdbReputation>,

    /// Active contract terms. Optional so free-agent records (no club, no
    /// running deal) can omit it; clubbed players always populate it.
    #[serde(default)]
    pub contract: Option<OdbContract>,

    /// Present when the player is currently on loan to another club.
    /// `loan.to_club_id` becomes the player's CURRENT club for squad placement;
    /// `club_id` remains the parent.
    #[serde(default)]
    pub loan: Option<OdbLoan>,

    /// Prior-season career history. Each entry is one completed season at
    /// one club. Populates `Player.statistics_history.items` at hydration
    /// time so the `/players/:id/history` page shows real career data
    /// instead of starting empty.
    #[serde(default)]
    pub history: Vec<OdbHistoryItem>,

    /// Career caps and goals for the nation the player represents, senior and
    /// U21. Absent means never capped.
    #[serde(default)]
    pub international: Option<OdbInternational>,

    /// Forced team-type bucket. Set by the compiler when a player is folded
    /// in from a satellite directory (e.g. "Ural 2" → Ural's B team) so the
    /// runtime distributor places them in this bucket regardless of age.
    /// Empty/missing means "use age-based placement".
    #[serde(default)]
    pub team_type_hint: Option<String>,

    /// Recorded attributes, usually partial; missing slots are generated.
    #[serde(default)]
    pub attrs: Option<OdbAttrs>,
}

/// 1-20 scale. Short keys because they repeat per player across ~60k files.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbAttrs {
    #[serde(default)]
    pub person: OdbPersonAttrs,
    #[serde(default)]
    pub player: OdbPlayerAttrs,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbPersonAttrs {
    #[serde(default, rename = "ada")]
    pub adaptability: Option<u8>,
    #[serde(default, rename = "amb")]
    pub ambition: Option<u8>,
    #[serde(default, rename = "con")]
    pub controversy: Option<u8>,
    #[serde(default, rename = "loy")]
    pub loyalty: Option<u8>,
    #[serde(default, rename = "pre")]
    pub pressure: Option<u8>,
    #[serde(default, rename = "pro")]
    pub professionalism: Option<u8>,
    #[serde(default, rename = "spo")]
    pub sportsmanship: Option<u8>,
    #[serde(default, rename = "tem")]
    pub temperament: Option<u8>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbPlayerAttrs {
    #[serde(default)]
    pub technical: OdbTechnicalAttrs,
    #[serde(default)]
    pub mental: OdbMentalAttrs,
    #[serde(default)]
    pub physical: OdbPhysicalAttrs,
    #[serde(default)]
    pub goalkeeping: OdbGoalkeepingAttrs,
    #[serde(default)]
    pub hidden: OdbHiddenAttrs,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbTechnicalAttrs {
    #[serde(default, rename = "cor")]
    pub corners: Option<u8>,
    #[serde(default, rename = "cro")]
    pub crossing: Option<u8>,
    #[serde(default, rename = "dri")]
    pub dribbling: Option<u8>,
    #[serde(default, rename = "fin")]
    pub finishing: Option<u8>,
    #[serde(default, rename = "fir")]
    pub first_touch: Option<u8>,
    #[serde(default, rename = "fre")]
    pub free_kicks: Option<u8>,
    #[serde(default, rename = "hea")]
    pub heading: Option<u8>,
    #[serde(default, rename = "lon")]
    pub long_shots: Option<u8>,
    #[serde(default, rename = "lth")]
    pub long_throws: Option<u8>,
    #[serde(default, rename = "mar")]
    pub marking: Option<u8>,
    #[serde(default, rename = "pas")]
    pub passing: Option<u8>,
    #[serde(default, rename = "pen")]
    pub penalty_taking: Option<u8>,
    #[serde(default, rename = "tck")]
    pub tackling: Option<u8>,
    #[serde(default, rename = "tec")]
    pub technique: Option<u8>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbMentalAttrs {
    #[serde(default, rename = "agg")]
    pub aggression: Option<u8>,
    #[serde(default, rename = "ant")]
    pub anticipation: Option<u8>,
    #[serde(default, rename = "bra")]
    pub bravery: Option<u8>,
    #[serde(default, rename = "cmp")]
    pub composure: Option<u8>,
    #[serde(default, rename = "cnt")]
    pub concentration: Option<u8>,
    #[serde(default, rename = "dec")]
    pub decisions: Option<u8>,
    #[serde(default, rename = "det")]
    pub determination: Option<u8>,
    #[serde(default, rename = "fla")]
    pub flair: Option<u8>,
    #[serde(default, rename = "ldr")]
    pub leadership: Option<u8>,
    #[serde(default, rename = "otb")]
    pub off_the_ball: Option<u8>,
    #[serde(default, rename = "pos")]
    pub positioning: Option<u8>,
    #[serde(default, rename = "tea")]
    pub teamwork: Option<u8>,
    #[serde(default, rename = "vis")]
    pub vision: Option<u8>,
    #[serde(default, rename = "wor")]
    pub work_rate: Option<u8>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbPhysicalAttrs {
    #[serde(default, rename = "acc")]
    pub acceleration: Option<u8>,
    #[serde(default, rename = "agi")]
    pub agility: Option<u8>,
    #[serde(default, rename = "bal")]
    pub balance: Option<u8>,
    #[serde(default, rename = "jum")]
    pub jumping: Option<u8>,
    #[serde(default, rename = "nat")]
    pub natural_fitness: Option<u8>,
    #[serde(default, rename = "pac")]
    pub pace: Option<u8>,
    #[serde(default, rename = "sta")]
    pub stamina: Option<u8>,
    #[serde(default, rename = "str")]
    pub strength: Option<u8>,
}

/// No first touch / passing here: the technical ones stand in for the keeper's.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbGoalkeepingAttrs {
    #[serde(default, rename = "aer")]
    pub aerial_reach: Option<u8>,
    #[serde(default, rename = "cmd")]
    pub command_of_area: Option<u8>,
    #[serde(default, rename = "com")]
    pub communication: Option<u8>,
    #[serde(default, rename = "ecc")]
    pub eccentricity: Option<u8>,
    #[serde(default, rename = "han")]
    pub handling: Option<u8>,
    #[serde(default, rename = "kic")]
    pub kicking: Option<u8>,
    #[serde(default, rename = "one")]
    pub one_on_ones: Option<u8>,
    #[serde(default, rename = "pun")]
    pub punching: Option<u8>,
    #[serde(default, rename = "ref")]
    pub reflexes: Option<u8>,
    #[serde(default, rename = "rus")]
    pub rushing_out: Option<u8>,
    #[serde(default, rename = "thr")]
    pub throwing: Option<u8>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbHiddenAttrs {
    #[serde(default, rename = "cns")]
    pub consistency: Option<u8>,
    #[serde(default, rename = "dir")]
    pub dirtiness: Option<u8>,
    #[serde(default, rename = "imp")]
    pub important_matches: Option<u8>,
    #[serde(default, rename = "inj")]
    pub injury_proneness: Option<u8>,
}

/// Per-foot ownership levels on a 0-100 scale.
#[derive(Debug, Clone, Deserialize)]
pub struct OdbFoots {
    #[serde(default)]
    pub left: u8,
    #[serde(default)]
    pub right: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OdbPosition {
    /// Short code: GK, SW, DL, DCL, DC, DCR, DR, DM, ML, MCL, MC, MCR, MR,
    /// AML, AMC, AMR, WBL, WBR, ST, FL, FC, FR.
    pub code: String,
    pub level: u8,
}

/// Per-field reputation override. Every field is optional — a record may
/// supply all three, just one (e.g. a scraper that only captured world
/// fame), or none. Missing fields are derived from current ability via
/// the ability-curve fallback in `PlayerAttributeHydrator`.
#[derive(Debug, Clone, Deserialize)]
pub struct OdbReputation {
    #[serde(default)]
    pub home: Option<i16>,
    #[serde(default)]
    pub world: Option<i16>,
    #[serde(default)]
    pub current: Option<i16>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OdbContract {
    /// Annual salary, whole currency units. Optional — when absent, the
    /// hydrator computes one via `core::WageCalculator::expected_annual_wage_raw`
    /// using the player's CA/reputation and the club + league reputation.
    /// Treat `Some(0)` the same as `None` (legacy records may stamp 0).
    #[serde(default)]
    pub salary: Option<u32>,
    pub expiration: NaiveDate,
    #[serde(default)]
    pub started: Option<NaiveDate>,
    /// "FullTime" (default), "PartTime", "Youth", "Amateur", "NonContract".
    #[serde(default)]
    pub contract_type: Option<String>,
    #[serde(default)]
    pub shirt_number: Option<u8>,
    #[serde(default)]
    pub squad_status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OdbLoan {
    /// Borrowing club — the player physically plays here.
    pub to_club_id: u32,
    #[serde(default)]
    pub to_team_id: Option<u32>,
    pub expiration: NaiveDate,
    /// Loan-period salary (paid by borrower, possibly subsidised by parent).
    /// Optional — when absent the hydrator splits the parent's annual wage
    /// via `WageCalculator::loan_wage_split` so the loanee keeps a wage
    /// proportional to their parent contract.
    #[serde(default)]
    pub salary: Option<u32>,
    #[serde(default)]
    pub match_fee: Option<u32>,
    #[serde(default)]
    pub wage_contribution_pct: Option<u8>,
    #[serde(default)]
    pub future_fee: Option<u32>,
    #[serde(default)]
    pub future_fee_obligation: bool,
    #[serde(default)]
    pub min_appearances: Option<u16>,
}

/// One prior-season career history entry. Club identity (name/slug/league/country)
/// is resolved from the live database at hydration time via `club_id`, so
/// records stay correct even as club names/leagues change between releases.
///
/// Stat fields are minimal by design — scrapers rarely capture assists,
/// ratings, conceded goals or clean sheets per historical season, so every
/// stat is optional and defaults to 0. For goalkeepers, populate only
/// `played`; for outfield players, populate `played` and `goals`.
///
/// Keys are single-letter on the wire: history arrays repeat the same keys
/// once per season per player across ~50k players, so short names cut the
/// uncompressed JSON size meaningfully (gzip still benefits downstream).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct OdbHistoryItem {
    /// Season start year (e.g. 2017 for the 2017/18 season).
    #[serde(rename = "s")]
    pub season: u16,
    /// Club where the player played that season. Resolved to team/league/country
    /// using the loaded DB. Unknown ids produce an entry with empty club links.
    #[serde(rename = "c")]
    pub club_id: u32,
    #[serde(default, rename = "l")]
    pub is_loan: bool,

    #[serde(default, rename = "p")]
    pub played: u16,
    /// Optional detail from a season or tournament record. An employer id
    /// alone doesn't identify the senior side or the competition.
    #[serde(default)]
    pub team_id: Option<u32>,
    #[serde(default)]
    pub starts: Option<u16>,
    #[serde(default)]
    pub minutes: Option<u32>,
    #[serde(default)]
    pub competition_kind: Option<AppearanceCompetition>,
    #[serde(default)]
    pub competition_slug: String,
    #[serde(default)]
    pub round: Option<CompetitionStage>,
    #[serde(default, rename = "g")]
    pub goals: u16,
    /// Average match rating 0.0–10.0. Zero renders as "-".
    #[serde(default, rename = "r")]
    pub rating: f32,
}

/// Senior and U21 international record. The "U21" slot is the nation's main
/// youth side — U20 for countries that field no U21 team.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct OdbInternational {
    #[serde(default)]
    pub apps: u16,
    #[serde(default)]
    pub goals: u16,
    #[serde(default)]
    pub u21_apps: u16,
    #[serde(default)]
    pub u21_goals: u16,
}

/// In-memory index of players, grouped by the club where they physically
/// play. Loaned-out players are indexed under the borrower so their squad
/// lists them in training / matches. Loan metadata rides on the player's
/// `contract_loan`, which the web layer reads to label the loan direction.
///
/// Players whose `club_id` is 0 (sourced from `data/{cc}/free_agents/`) live
/// in a separate `free_agents` bucket — they are not part of any club's
/// squad and will be dropped into `SimulatorData.free_agents` by the
/// generator instead.
pub struct PlayersOdb {
    by_physical_club: HashMap<u32, Vec<OdbPlayer>>,
    free_agents: Vec<OdbPlayer>,
}

/// Ordered by the strength of the evidence for the opening registration.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum RegistrationEvidence {
    UnidentifiedLoan,
    ExpiredEmployment,
    Unattached,
    Owned,
    ExpiredLoan,
    CurrentLoan,
}

impl PlayersOdb {
    /// Build the index from the embedded compiled database. Returns `None`
    /// only when the compiled doc has no players at all (fresh repo, no
    /// imports yet).
    pub fn load() -> Option<Self> {
        let source = &CompiledDatabase::get().players;
        if source.is_empty() {
            return None;
        }
        let odb = Self::from_players(source.to_vec());
        let total: usize = odb.by_physical_club.values().map(|v| v.len()).sum();
        info!(
            "players loaded from compiled DB: {} clubbed players across {} clubs, {} free agents",
            total,
            odb.by_physical_club.len(),
            odb.free_agents.len(),
        );
        Some(odb)
    }

    /// Index an in-memory list of players — useful for tests and ad-hoc tools.
    pub fn from_players(players: Vec<OdbPlayer>) -> Self {
        Self::from_players_at(players, WorldStart::date())
    }

    pub fn from_players_at(players: Vec<OdbPlayer>, opening: NaiveDate) -> Self {
        let players = Self::dedupe_by_id(players, opening);
        let mut by_physical_club: HashMap<u32, Vec<OdbPlayer>> = HashMap::new();
        let mut free_agents: Vec<OdbPlayer> = Vec::new();
        for p in players {
            // A free agent has no parent club and no loan placement.
            if p.club_id == 0 && p.loan.is_none() {
                free_agents.push(p);
                continue;
            }
            let physical_club = p.loan.as_ref().map(|l| l.to_club_id).unwrap_or(p.club_id);
            by_physical_club.entry(physical_club).or_default().push(p);
        }
        PlayersOdb {
            by_physical_club,
            free_agents,
        }
    }

    /// Keep a player's first export slot, replacing the whole record when a
    /// later copy documents a more authoritative registration on opening day.
    fn dedupe_by_id(players: Vec<OdbPlayer>, opening: NaiveDate) -> Vec<OdbPlayer> {
        let mut slot_of: HashMap<u32, usize> = HashMap::with_capacity(players.len());
        let mut kept: Vec<OdbPlayer> = Vec::with_capacity(players.len());
        for mut p in players {
            if p.club_id != 0 && p.loan.as_ref().is_some_and(|l| l.to_club_id == p.club_id) {
                p.loan = None;
            }
            match slot_of.entry(p.id) {
                Entry::Vacant(e) => {
                    e.insert(kept.len());
                    kept.push(p);
                }
                Entry::Occupied(e) => {
                    let slot = &mut kept[*e.get()];
                    if Self::authority(&p, opening) > Self::authority(slot, opening) {
                        *slot = p;
                    }
                }
            }
        }
        kept
    }

    fn authority(player: &OdbPlayer, opening: NaiveDate) -> RegistrationEvidence {
        match &player.loan {
            Some(loan) if player.club_id != 0 && loan.to_club_id != 0 => {
                if loan.expiration >= opening {
                    RegistrationEvidence::CurrentLoan
                } else {
                    RegistrationEvidence::ExpiredLoan
                }
            }
            _ if player.club_id != 0 => {
                if player
                    .contract
                    .as_ref()
                    .is_some_and(|c| c.expiration < opening)
                {
                    RegistrationEvidence::ExpiredEmployment
                } else {
                    RegistrationEvidence::Owned
                }
            }
            None => RegistrationEvidence::Unattached,
            Some(_) => RegistrationEvidence::UnidentifiedLoan,
        }
    }

    pub fn for_club(&self, club_id: u32) -> Option<&[OdbPlayer]> {
        self.by_physical_club.get(&club_id).map(|v| v.as_slice())
    }

    pub fn has_club(&self, club_id: u32) -> bool {
        self.by_physical_club.contains_key(&club_id)
    }

    /// Players sourced from `data/{cc}/free_agents/` — clubless and ready
    /// to be hydrated into `SimulatorData.free_agents`.
    pub fn free_agents(&self) -> &[OdbPlayer] {
        &self.free_agents
    }

    /// Every record, clubbed and free.
    pub fn records(&self) -> impl Iterator<Item = &OdbPlayer> {
        self.by_physical_club
            .values()
            .flatten()
            .chain(&self.free_agents)
    }

    /// Highest player id present in the index, or `None` when empty.
    /// Used to seed the procedural id sequence so generated players never
    /// collide with externally-supplied ids.
    pub fn max_player_id(&self) -> Option<u32> {
        let club_max = self
            .by_physical_club
            .values()
            .flat_map(|v| v.iter().map(|p| p.id))
            .max();
        let fa_max = self.free_agents.iter().map(|p| p.id).max();
        match (club_max, fa_max) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_player(id: u32, club_id: u32, loan_to: Option<u32>) -> OdbPlayer {
        OdbPlayer {
            id,
            first_name: "Test".into(),
            last_name: "Player".into(),
            middle_name: None,
            nickname: None,
            birth_date: NaiveDate::from_ymd_opt(1995, 5, 15).unwrap(),
            country_id: 776,
            club_id,
            positions: vec![OdbPosition {
                code: "MC".into(),
                level: 18,
            }],
            preferred_foot: None,
            foots: None,
            height: None,
            weight: None,
            current_ability: 120,
            potential_ability: 130,
            value: None,
            reputation: None,
            contract: Some(OdbContract {
                salary: Some(100_000),
                expiration: NaiveDate::from_ymd_opt(2027, 6, 30).unwrap(),
                started: None,
                contract_type: None,
                shirt_number: None,
                squad_status: None,
            }),
            loan: loan_to.map(|to| OdbLoan {
                to_club_id: to,
                to_team_id: None,
                expiration: NaiveDate::from_ymd_opt(2026, 6, 30).unwrap(),
                salary: Some(100_000),
                match_fee: None,
                wage_contribution_pct: None,
                future_fee: None,
                future_fee_obligation: false,
                min_appearances: None,
            }),
            history: Vec::new(),
            international: None,
            team_type_hint: None,
            attrs: None,
        }
    }

    #[test]
    fn a_free_agent_copy_supersedes_an_expired_employer_in_either_order() {
        let opening = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        for (id, employer) in [(67_061_770, 12_005_104), (85_121_620, 1_201_001)] {
            let mut free = make_player(id, 0, None);
            free.contract = None;
            let mut registered = make_player(id, employer, None);
            for live in [false, true] {
                registered.contract.as_mut().unwrap().expiration = if live {
                    opening
                } else {
                    opening.pred_opt().unwrap()
                };
                for rows in [
                    vec![free.clone(), registered.clone()],
                    vec![registered.clone(), free.clone()],
                ] {
                    let odb = PlayersOdb::from_players_at(rows, opening);
                    assert_eq!(odb.records().count(), 1);
                    assert_eq!(odb.free_agents().len(), usize::from(!live));
                    assert_eq!(odb.has_club(employer), live);
                }
            }
        }
    }

    #[test]
    fn current_viudez_record_wins_in_either_export_order() {
        let opening = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let expired = make_player(2_000_009_466, 93, Some(120939));
        let mut current = make_player(expired.id, 130849, Some(120939));
        let loan = current.loan.as_mut().unwrap();
        loan.expiration = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        loan.future_fee = Some(75_000);
        let borrower = make_player(expired.id, 120939, None);
        for rows in [
            vec![expired.clone(), borrower.clone(), current.clone()],
            vec![current.clone(), borrower, expired.clone()],
        ] {
            let odb = PlayersOdb::from_players_at(rows, opening);
            assert_eq!(odb.records().count(), 1);
            let player = &odb.for_club(120939).unwrap()[0];
            assert_eq!(player.club_id, current.club_id);
            assert_eq!(
                player.loan.as_ref().unwrap().expiration,
                current.loan.as_ref().unwrap().expiration
            );
            assert_eq!(player.loan.as_ref().unwrap().future_fee, Some(75_000));
        }
        let lone = PlayersOdb::from_players_at(vec![expired], opening);
        assert_eq!(lone.for_club(120939).unwrap()[0].club_id, 93);
    }

    #[test]
    fn a_self_loan_discards_its_fee_and_equal_records_keep_the_first_slot() {
        let opening = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let mut first = make_player(7, 93, Some(93));
        first.loan.as_mut().unwrap().future_fee = Some(38_000_000);
        let mut second = make_player(7, 93, None);
        second.current_ability = 1;
        let other = make_player(8, 93, None);
        let odb = PlayersOdb::from_players_at(vec![first.clone(), other, second], opening);
        let group = odb.for_club(93).unwrap();
        assert_eq!(group.iter().map(|p| p.id).collect::<Vec<_>>(), [7, 8]);
        assert_eq!(group[0].current_ability, first.current_ability);
        assert!(group[0].loan.is_none());
        let mut due = make_player(7, 99, Some(93));
        due.loan.as_mut().unwrap().expiration = opening;
        let odb = PlayersOdb::from_players_at(vec![first, due], opening);
        assert_eq!(odb.records().count(), 1);
        assert_eq!(odb.for_club(93).unwrap()[0].club_id, 99);
    }

    #[test]
    fn indexes_by_physical_club() {
        let odb = PlayersOdb::from_players(vec![make_player(1, 1139, None)]);
        assert!(odb.has_club(1139));
        assert_eq!(odb.for_club(1139).unwrap().len(), 1);
    }

    #[test]
    fn free_agent_routed_out_of_club_index() {
        let mut p = make_player(99, 0, None);
        p.contract = None;
        let odb = PlayersOdb::from_players(vec![p]);
        assert!(
            odb.for_club(0).is_none(),
            "free agent must not occupy a synthetic club_id=0 bucket"
        );
        assert_eq!(odb.free_agents().len(), 1);
        assert_eq!(odb.free_agents()[0].id, 99);
    }

    #[test]
    fn loaned_player_indexed_under_borrower() {
        let odb = PlayersOdb::from_players(vec![make_player(2, 1139, Some(866))]);
        assert!(
            !odb.has_club(1139),
            "parent club must not list the loaned player in their squad"
        );
        assert!(
            odb.has_club(866),
            "borrower physically fields the loaned player"
        );
    }

    /// Smoke test: the embedded compiled DB loads and contains a non-trivial
    /// number of players.
    #[test]
    fn embedded_players_load() {
        let odb = PlayersOdb::load().expect("embedded DB should contain players");
        assert!(odb.max_player_id().unwrap_or(0) > 0);
    }

    /// Sortitoutsi exports loanees twice — once at the parent with the loan
    /// block, once at the borrower without it. Both records key into the
    /// borrower's bucket; only the record carrying the loan info should
    /// survive, so the borrower's squad lists exactly one Tiago with his
    /// loan-from-parent context intact.
    #[test]
    fn duplicate_id_keeps_record_with_loan_block() {
        let parent = make_player(2000444359, 1139, Some(2215));
        let mut borrower_dupe = make_player(2000444359, 2215, None);
        borrower_dupe.current_ability = 60;
        let odb = PlayersOdb::from_players(vec![borrower_dupe, parent]);

        let borrower_squad = odb.for_club(2215).expect("borrower indexed");
        assert_eq!(borrower_squad.len(), 1, "duplicate must collapse to one");
        let kept = &borrower_squad[0];
        assert_eq!(kept.club_id, 1139, "kept record is the parent's listing");
        assert!(kept.loan.is_some(), "kept record carries the loan block");
        assert!(!odb.has_club(1139), "loaned player not indexed at parent");
    }
}
