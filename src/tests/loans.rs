//! Run this ignored test in a separate process. Candidate checks can repeat,
//! talks have a market-local ID, and only the receiving club records an arrival.
use chrono::{Datelike, NaiveDate};
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use rayon::ThreadPoolBuilder;
use simulator_core::shared::{Currency, CurrencyValue};
mod campaigns;
mod choices;
use choices::Choices;
mod counts;
mod juventus;
use juventus::Juventus;
mod outreach;
mod report;
mod talks;
mod usage;
use campaigns::Campaigns;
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
use usage::{ReturnCensus, Sheets, Spell};

#[derive(Default)]
struct LoanAudit {
    campaigns: Campaigns,
    reviews: Option<Reviews>,
    talks: Talks,
    choices: Choices,
    offsets: HashMap<u32, usize>,
    arrivals: HashSet<(NaiveDate, u32, u32, u32)>,
    active: HashMap<(u32, u32), Spell>,
    returns: ReturnCensus,
    divisions: HashMap<u32, u32>,
}

impl LoanAudit {
    fn final_state(world: &SimulatorData) {
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            for club in &country.clubs {
                println!(
                    "balance {} {} {} {}",
                    club.id,
                    club.finance.balance.balance,
                    club.transfer_plan.reserved,
                    club.teams.main().map_or(0, |t| t.players.len())
                );
                for team in club.teams.iter() {
                    for p in team.players.iter() {
                        println!(
                            "roster {} {} {} {} {:?} {:?} {} {}",
                            club.id,
                            team.id,
                            p.id,
                            p.owner_wage(),
                            p.contract.as_ref().map(|c| c.expiration),
                            p.loan_spell_id(club.id),
                            p.roster_wage(),
                            p.official_appearances()
                        );
                    }
                }
            }
        }
        for p in &world.free_agents {
            println!("free {}", p.id);
        }
    }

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
            Talks::install();
            Choices::install();
            assert!(LoanLook::install(if mode == "full" {
                Counts::record
            } else {
                Counts::stage
            }));
            assert!(LoanLook::install_outreach(Self::outreach));
            assert!(LoanLook::install_access(|row| println!("{row}")));
            assert!(LoanLook::install_campaigns(Campaigns::review));
            assert!(SelectionObservation::install(sheets));
            assert!(LoanLook::install_returns(ReturnCensus::observe));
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
        if kind != "loan" {
            println!(
                "signed {day} {market} {:?} {player} {src} {dst}",
                row.negotiation_id()
            );
        }
        self.campaigns
            .arrival(player, dst, day, row.reason.key == "signing_reason_manual");
        let club = world.club(dst).unwrap();
        let league = self.divisions.get(&dst).copied().unwrap_or_default();
        let mut from_team = row.from_team_id;
        if let TransferType::Loan(end) = row.transfer_type {
            let team = club.teams.find_team_with_player(player).unwrap_or_else(|| {
                let countries = world.continents.iter().flat_map(|area| &area.countries);
                let history: Vec<_> = countries.clone()
                    .flat_map(|country| &country.transfer_market.transfer_history)
                    .filter(|deal| deal.player_id == player && deal.transfer_date == day)
                    .collect();
                let rosters: Vec<_> = countries.flat_map(|country| &country.clubs)
                    .filter(|club| club.teams.find_team_with_player(player).is_some())
                    .map(|club| club.id)
                    .collect();
                panic!("missing loan {day} {player} {src} -> {dst} in market {market}, rosters {rosters:?}, same-day deals {history:?}");
            });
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
            let registration = p.loan_spell_id(dst).unwrap();
            self.returns.open(registration);
            println!(
                "registration {day} {player} {src} {dst} {market} {:?} {} {} {} {} {:?} {} {:?} {:?}",
                row.negotiation_id(),
                registration.registration,
                row.fee.amount,
                p.owner_wage(),
                p.roster_wage(),
                contract.loan_match_fee,
                contract.loan_future_fee_obligation,
                contract.loan_payments.as_ref().and_then(|v| v.bonus),
                contract.loan_playing_time,
            );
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
            let spell = Spell::registered(
                day,
                registration,
                contract.loan_min_appearances,
                role.map(|r| r.share),
            );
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
        for n in market.negotiations.values() {
            if n.is_loan {
                self.talks.read(country.id, n, day);
            } else {
                self.choices.purchase(country.id, n, day);
            }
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

/// Generate the same opening population in a separate process. The comparison
/// joins these attributes after both simulations have finished. No market
/// participant or decision observer receives them.
#[test]
#[ignore = "exports opening cohorts for the loan market comparison"]
fn opening_market_cohorts() {
    let world = LoanAudit::generation(Arc::new(Sheets::default()));
    for country in world.continents.iter().flat_map(|area| &area.countries) {
        for club in &country.clubs {
            for team in club.teams.iter() {
                for p in team.players.iter() {
                    println!(
                        "cohort {} {} {} {} {:?}",
                        p.id,
                        club.id,
                        p.birth_date,
                        p.player_attributes.potential_ability,
                        p.position()
                    );
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "observes loan decisions in selected leagues using match-stub"]
async fn shipped_loan_market() {
    let days = var("LOAN_DAYS").map_or(215, |s| s.parse::<u32>().unwrap());
    assert!(days > 0);
    let sheets = Arc::new(Sheets::default());
    let mut world = LoanAudit::generation(sheets.clone());
    let juventus = match var("LOAN_JUVENTUS").as_deref() {
        Ok("1") => Some(Juventus::prepare(&mut world, false)),
        Ok("returns") => Some(Juventus::prepare(&mut world, true)),
        _ => None,
    };
    let compare_sheets = var("LOAN_VERIFY_SHEETS").as_deref() == Ok("1");
    let keeper_reviews = var("LOAN_KEEPER_REVIEWS").as_deref() == Ok("1");
    let mut audit = LoanAudit {
        reviews: (var("LOAN_CHECKS").as_deref() != Ok("off")).then(Reviews::default),
        ..Default::default()
    };
    if juventus.is_some() {
        for row in world
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.transfer_market.transfer_history)
        {
            if row.reason.key == "signing_reason_manual" && row.transfer_date == world.date.date() {
                audit
                    .campaigns
                    .arrival(row.player_id, row.to_club_id, row.transfer_date, true);
            }
        }
    }
    let start = Instant::now();
    for index in 1..=days {
        let day = world.date.date();
        if audit.reviews.is_some() {
            audit.campaigns.snapshot(&world, index == 1);
            if keeper_reviews {
                audit.keeper_orders(&world, day);
            }
        }
        let tick = FootballSimulator::simulate(&mut world).await;
        assert_eq!(tick.panicked_continents, 0, "{day}");
        assert_eq!(world.date.date(), day.succ_opt().unwrap());
        if let Some(replay) = &juventus {
            replay.observe(&world, day, &tick.match_results);
        }
        if compare_sheets {
            for game in &tick.match_results {
                if let Some(raw) = &game.details {
                    for side in [&raw.left_team_players, &raw.right_team_players] {
                        println!(
                            "lineup {day} {} {} {:?} {:?} {:?}",
                            game.id,
                            side.team_id,
                            side.main,
                            side.substitutes_used,
                            side.substitutes
                        );
                    }
                }
            }
        }
        audit.talks.decisions();
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            audit.market(&world, country, day, index == 1);
        }
        audit.returns.close(&world, day);
        if audit.reviews.is_some() {
            audit
                .campaigns
                .results(day, &tick.match_results, &mut audit.active);
        }
        sheets.games(
            day,
            &tick.match_results,
            &mut audit.active,
            &mut audit.returns,
        );
        audit.close(&world, day, index == days);
        Counts::month(day, index == days);
        if index % 14 == 0 || index == days {
            println!(
                "progress {index} {day} {} {:.2}",
                audit.arrivals.len(),
                start.elapsed().as_secs_f64()
            );
        }
    }
    LoanAudit::final_state(&world);
    audit.campaigns.report();
    if audit.reviews.is_some()
        && let Ok(path) = var("LOAN_ENTRANTS")
    {
        audit.campaigns.matched(&path);
    }
    audit.returns.report(world.date.date());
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
