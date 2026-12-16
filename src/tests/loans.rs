//! Run this ignored test in a separate process. Candidate checks can repeat,
//! talks have a market-local ID, and only the receiving club records an arrival.
use chrono::{Datelike, NaiveDate};
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use rayon::ThreadPoolBuilder;
use simulator_core::shared::{Currency, CurrencyValue};
mod counts;
mod outreach;
mod talks;
mod usage;
use counts::Counts;
use outreach::Reviews;
use simulator_core::Person;
use simulator_core::r#match::squad::selection::observation::SelectionObservation;
use simulator_core::transfers::loan::observation::LoanLook;
use simulator_core::transfers::{CompletedTransfer, TransferReason, TransferType};
use simulator_core::utils::random::engine::RandomEngine;
use simulator_core::world::{CountryWorkers, SimulatorData};
use simulator_core::{Country, FootballSimulator, MatchRuntime};
use std::collections::{HashMap, HashSet};
use std::env::var;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Instant;
use talks::Talks;
use usage::{Sheets, Spell};

#[derive(Default)]
struct LoanAudit {
    reviews: Option<Reviews>,
    talks: Talks,
    offsets: HashMap<u32, usize>,
    arrivals: HashSet<(NaiveDate, u32, u32, u32)>,
    active: HashMap<(u32, u32), Spell>,
    divisions: HashMap<u32, u32>,
}

impl LoanAudit {
    fn generation(sheets: Arc<Sheets>) -> SimulatorData {
        let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let seed = var("LOAN_SEED").map_or(17, |s| s.parse().unwrap());
        let workers = var("LOAN_WORKERS").map_or(8, |s| s.parse().unwrap());
        ThreadPoolBuilder::new()
            .num_threads(1)
            .build_global()
            .unwrap();
        RandomEngine::set_seed(seed);
        CountryWorkers::configure(NonZeroUsize::new(workers).unwrap()).unwrap();
        WorldStart::pin_generation_date(start).unwrap();
        MatchRuntime::set_recordings_mode(false);
        MatchRuntime::init_engine_pool(workers);
        let mode = var("LOAN_CHECKS").unwrap_or_else(|_| "full".to_string());
        if mode != "off" {
            assert!(LoanLook::install(if mode == "full" {
                Counts::record
            } else {
                Counts::stage
            }));
            assert!(LoanLook::install_outreach(Self::outreach));
            assert!(SelectionObservation::install(sheets));
        }
        let mut data = DatabaseLoader::load();
        let selection = var("LOAN_COUNTRIES").unwrap_or_else(|_| "765,771,776".to_string());
        if selection != "all" {
            let ids: Vec<u32> = selection.split(',').map(|s| s.parse().unwrap()).collect();
            data.countries.retain(|c| ids.contains(&c.id));
            assert_eq!(data.countries.len(), ids.len());
        }
        let build = var("LOAN_BUILD").unwrap_or_else(|_| "unidentified".to_owned());
        println!("run {start} {seed} {workers} match-stub {build} {selection} {mode}");
        let world = DatabaseGenerator::generate(&data);
        let clubs: Vec<_> = world
            .continents
            .iter()
            .flat_map(|area| &area.countries)
            .flat_map(|country| &country.clubs)
            .collect();
        let players: usize = clubs
            .iter()
            .flat_map(|club| club.teams.iter())
            .map(|team| team.players.len())
            .sum();
        println!(
            "population {} {players} {}",
            clubs.len(),
            world.free_agents.len()
        );
        world
    }

    fn kind(row: &CompletedTransfer) -> Option<&'static str> {
        if row.to_club_id == 0
            || row.to_club_id == row.from_club_id
            || row.reason.key.starts_with("signing_reason_academy_")
            || row.reason.key == "signing_reason_loan_return"
        {
            return None;
        }
        Some(match row.transfer_type {
            TransferType::Loan(_) => "loan",
            _ if row.fee.amount > 0.0 => "paid",
            _ => "free",
        })
    }

    fn receipt(&mut self, world: &SimulatorData, market: u32, row: &CompletedTransfer) {
        let Some(kind) = Self::kind(row) else { return };
        let (day, player, src, dst) = (
            row.transfer_date,
            row.player_id,
            row.from_club_id,
            row.to_club_id,
        );
        if !self.arrivals.insert((day, player, src, dst)) {
            return;
        }
        let club = world.club(dst).unwrap();
        let league = self.divisions.get(&dst).copied().unwrap_or_default();
        let mut from_team = row.from_team_id;
        if let TransferType::Loan(end) = row.transfer_type {
            let team = club.teams.find_team_with_player(player).unwrap();
            let p = team.players.find(player).unwrap();
            let contract = p.contract_loan.as_ref().unwrap();
            assert!(
                p.is_loaned_out_from(src) && p.is_loaned_in_at(dst) && p.contract.is_some(),
                "loan {day} {player} {src} {dst} has owner {:?}, borrower {:?}, parent expiry {:?}",
                contract.loan_from_club_id,
                contract.loan_to_club_id,
                p.contract.as_ref().map(|c| c.expiration)
            );
            assert_eq!(contract.expiration, end);
            from_team = contract.loan_from_team_id.unwrap_or(from_team);
            assert_eq!(
                club.teams
                    .teams
                    .iter()
                    .filter(|t| t.players.find(player).is_some())
                    .count(),
                1
            );
            if let Some(id) = row.negotiation_id() {
                self.talks.register((market, id));
                Self::registration(player, src, dst, (market, id));
            }
            let role = contract.loan_playing_time.as_ref();
            let position = role.map_or(p.position(), |r| r.position);
            let share = role.map_or(-1., |r| r.share);
            let minimum = contract.loan_min_appearances.unwrap_or_default();
            let expected = contract.loan_expected_fixtures.unwrap_or_default();
            let wage = contract.salary;
            println!(
                "contract {day} {player} {dst} {position:?} {share} {minimum} {expected} {wage} {} {:?} {end} {} {:?}",
                p.age(day),
                team.team_type,
                market,
                row.negotiation_id()
            );
            let spell = Spell::new(day);
            if let Some(old) = self.active.insert((dst, player), spell) {
                old.print(dst, player, day, true);
            }
        }
        let receiving = club
            .teams
            .find_team_with_player(player)
            .map_or("unknown".to_string(), |t| format!("{:?}", t.team_type));
        let origin = world
            .club(src)
            .and_then(|c| c.teams.find(from_team))
            .map_or("unknown".to_string(), |t| format!("{:?}", t.team_type));
        println!(
            "move {day} {player} {src} {dst} {kind} {} {} {league} {receiving} {origin}",
            row.fee.amount, row.reason.key
        );
    }

    fn market(&mut self, world: &SimulatorData, country: &Country, day: NaiveDate, opening: bool) {
        if let Some(reviews) = &mut self.reviews {
            reviews.observe(country, day, opening);
        }
        let market = &country.transfer_market;
        for club in &country.clubs {
            let Some(team) = club.teams.main() else {
                continue;
            };
            let league = team.league_id.unwrap_or_default();
            let changed = self.divisions.insert(club.id, league) != Some(league);
            if changed || day.day() == 1 || opening {
                let tier = country.club_league(club.id).map_or(0, |l| l.settings.tier);
                let mut loans = 0;
                let mut youth = 0;
                let mut promises = 0;
                let mut keepers = 0;
                for p in team.players.iter() {
                    loans += usize::from(p.is_on_loan());
                    youth += usize::from(p.age(day) <= 21);
                    promises += p.promises().len();
                    keepers += usize::from(p.position().is_goalkeeper());
                }
                println!(
                    "club {day} {} {} {} {tier} {league} {} {} {loans} {youth} {promises} {keepers} {} {}",
                    club.id,
                    country.code,
                    country.id,
                    team.players.len(),
                    team.players.get_annual_salary(),
                    club.transfer_plan.reserved,
                    club.finance.wage_budget.as_ref().map_or(-1., |v| v.amount)
                );
                if changed {
                    println!("name {} {} {}", club.id, league, club.name);
                }
            }
        }
        let rows = &market.transfer_history;
        let old = self
            .offsets
            .insert(country.id, rows.len())
            .unwrap_or_default();
        let start = if old <= rows.len() { old } else { 0 };
        for row in &rows[start..] {
            if row.transfer_date == day {
                self.receipt(world, country.id, row);
            }
        }
        for n in market.negotiations.values().filter(|n| n.is_loan) {
            self.talks.read(country.id, n, day);
        }
    }

    fn close(&mut self, world: &SimulatorData, day: NaiveDate, last: bool) {
        self.active.retain(|&(club, player), spell| {
            let closed = world
                .player(player)
                .is_none_or(|p| !p.is_loaned_in_at(club));
            if closed || last {
                spell.print(club, player, day, closed);
            }
            !closed
        });
    }
}

#[tokio::test]
#[ignore = "observes loan decisions in selected leagues using match-stub"]
async fn shipped_loan_market() {
    let days = var("LOAN_DAYS").map_or(215, |s| s.parse::<u32>().unwrap());
    assert!(days > 0);
    let sheets = Arc::new(Sheets::default());
    let mut world = LoanAudit::generation(sheets.clone());
    let mut audit = LoanAudit {
        reviews: (var("LOAN_CHECKS").as_deref() != Ok("off")).then(Reviews::default),
        ..Default::default()
    };
    let start = Instant::now();
    for index in 1..=days {
        let day = world.date.date();
        let tick = FootballSimulator::simulate(&mut world).await;
        assert_eq!(tick.panicked_continents, 0, "{day}");
        assert_eq!(world.date.date(), day.succ_opt().unwrap());
        audit.talks.decisions();
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            audit.market(&world, country, day, index == 1);
        }
        sheets.games(day, &tick.match_results, &mut audit.active);
        audit.close(&world, day, index == days);
        if index % 14 == 0 || index == days {
            println!(
                "progress {index} {day} {} {:.2}",
                audit.arrivals.len(),
                start.elapsed().as_secs_f64()
            );
        }
    }
    Counts::finish();
    LoanAudit::finish_outreach();
    audit.talks.finish();
    println!(
        "draws {} {} {}",
        RandomEngine::gen_f64(),
        RandomEngine::gen_f64(),
        RandomEngine::gen_f64()
    );
    println!("end {} {}", world.date.date(), RandomEngine::gen_f64());
}

#[test]
fn loan_audit_a16_counts_external_registrations_only() {
    let day = NaiveDate::from_ymd_opt(2027, 7, 10).unwrap();
    let mut row = CompletedTransfer::new(
        1,
        String::new(),
        7,
        7,
        String::new(),
        9,
        String::new(),
        day,
        CurrencyValue::new(50000.0, Currency::Usd),
        TransferType::Loan(day),
    );
    assert_eq!(LoanAudit::kind(&row), Some("loan"));
    row.transfer_type = TransferType::Permanent;
    assert_eq!(LoanAudit::kind(&row), Some("paid"));
    row.fee.amount = 0.0;
    row.transfer_type = TransferType::Free;
    row.from_club_id = 0;
    assert_eq!(LoanAudit::kind(&row), Some("free"));
    row.reason = TransferReason::key("signing_reason_loan_return");
    assert_eq!(LoanAudit::kind(&row), None);
    row.reason = TransferReason::key("signing_reason_academy_graduation");
    assert_eq!(LoanAudit::kind(&row), None);
    row.reason = TransferReason::default();
    row.from_club_id = 9;
    assert_eq!(LoanAudit::kind(&row), None);
    row.to_club_id = 0;
    assert_eq!(LoanAudit::kind(&row), None);
}
