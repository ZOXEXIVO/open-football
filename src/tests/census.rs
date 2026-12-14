use simulator_core::utils::PerformanceProfiler;
use std::cmp::Reverse;
use std::env::var;
use std::thread::available_parallelism;
mod bands;
mod ratings;
mod spartak;
use spartak::SpartakKeepers;

use self::bands::SeasonBands;
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use simulator_core::TeamType;
use simulator_core::club::staff::perception::{
    CoachProfile, FootballObserver, RoleAssessment, RoleReading,
};
use simulator_core::context::NaiveDate;
use simulator_core::r#match::engine::flow::result::SubstitutionReason;
use simulator_core::r#match::squad::selection::TacticalDuty;
use simulator_core::r#match::squad::selection::observation::{
    CandidateEligibility, SelectionObservation, SelectionObserver, SelectionPool,
};
use simulator_core::r#match::{
    CompetitionKind, FieldSquad, FixtureContext, MatchResult, MatchResultRaw,
};
use simulator_core::utils::random::engine::RandomEngine;
use simulator_core::world::SimulatorData;
use simulator_core::{FootballSimulator, MatchRuntime};
use simulator_core::{Person, PlayerPositionType};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct ObservedSheet {
    coach: u32,
    profile: [f32; 3],
    limits: BTreeMap<String, u64>,
    available_keepers: Vec<u32>,
    stakes: &'static str,
    young: Vec<(u32, PlayerPositionType, TacticalDuty)>,
}

#[derive(Default, Debug)]
struct Opportunity {
    eligible: u64,
    starts: u64,
    unused_bench: u64,
    sub_apps: u64,
    sub_minutes: u64,
    forced_minutes: u64,
    protected_minutes: u64,
    next_opportunities: u64,
    next_starts: u64,
    late_minutes: [u64; 3],
}

#[derive(Debug)]
struct Cameo {
    fixture: String,
    player: u32,
    team: u32,
    coach: u32,
    date: NaiveDate,
    minute: u64,
    minutes_played: u16,
    score_difference: i32,
    shirt: PlayerPositionType,
    duty: TacticalDuty,
    next: Option<(NaiveDate, u32, u32, RoleReading)>,
}

#[derive(Default)]
struct Census {
    sheets: AtomicU64,
    following: AtomicBool,
    samples: Mutex<Vec<Cameo>>,
    eligible: AtomicU64,
    pending: Mutex<BTreeMap<u64, ObservedSheet>>,
}

impl Census {
    fn next_reading(&self, pool: &SelectionPool<'_>, profile: &CoachProfile) {
        if !self.following.load(Ordering::Relaxed) {
            return;
        }
        let mut samples = self.samples.lock().unwrap();
        if !self.following.load(Ordering::Relaxed) {
            return;
        }
        let Some((cameo, player)) = samples
            .iter_mut()
            .filter(|s| s.date < pool.context.date)
            .find_map(|s| {
                pool.available
                    .iter()
                    .find(|p| p.id == s.player)
                    .map(|p| (s, p))
            })
        else {
            return;
        };
        let reading = RoleAssessment::read(
            player,
            cameo.shirt,
            cameo.duty,
            FootballObserver::Staff {
                profile,
                club: Some(pool.team.club_id),
                team: Some(pool.team.id),
            },
            pool.context.date,
        );
        if let Some(reading) = reading.for_shirt() {
            cameo.next = Some((pool.context.date, pool.team.id, pool.staff.id, reading));
            self.following.store(false, Ordering::Relaxed);
        }
    }

    fn limits(pool: &SelectionPool<'_>) -> BTreeMap<String, u64> {
        let own = pool.team.players.iter().map(|p| (p, true));
        let offered = pool
            .offered
            .iter()
            .copied()
            .filter(|p| pool.team.players.find(p.id).is_none())
            .map(|p| (p, false));
        let mut limits = BTreeMap::new();
        for (player, own) in own
            .chain(offered)
            .filter(|(p, _)| p.age(pool.context.date) <= 21)
        {
            let accepted = pool.available.iter().any(|p| p.id == player.id);
            let ruling = CandidateEligibility::of(pool, player, own, accepted);
            if ruling != CandidateEligibility::Available {
                *limits.entry(format!("{ruling:?}")).or_default() += 1;
            }
        }
        limits
    }
}

impl SelectionObserver for Census {
    fn selected(&self, pool: SelectionPool<'_>) -> u64 {
        self.eligible
            .fetch_add(pool.available.len() as u64, Ordering::Relaxed);
        let id = self.sheets.fetch_add(1, Ordering::Relaxed) + 1;
        let young = pool
            .available
            .iter()
            .filter(|p| p.age(pool.context.date) <= 21)
            .map(|p| {
                let shirt = pool
                    .plan
                    .entry(p.id)
                    .and_then(|e| e.shirt)
                    .unwrap_or_else(|| p.position());
                (
                    p.id,
                    shirt,
                    TacticalDuty::for_shirt(shirt, pool.team.tactics.as_ref()),
                )
            })
            .collect();
        let stakes = if pool.context.room() == 0.0 {
            "must-win"
        } else if pool.context.match_importance >= 0.65 {
            "high"
        } else {
            "routine"
        };
        let profile = CoachProfile::from_staff(pool.staff);
        self.next_reading(&pool, &profile);
        let limits = Self::limits(&pool);
        self.pending.lock().unwrap().insert(
            id,
            ObservedSheet {
                coach: pool.staff.id,
                profile: [
                    profile.judging_accuracy,
                    profile.youth_preference,
                    profile.risk_tolerance,
                ],
                limits,
                available_keepers: pool
                    .available
                    .iter()
                    .filter(|player| player.positions.is_goalkeeper())
                    .map(|player| player.id)
                    .collect(),
                stakes,
                young,
            },
        );
        id
    }
}

type CensusRows = BTreeMap<(u32, &'static str, &'static str), Opportunity>;

#[derive(Default)]
struct SeniorSeason {
    last: BTreeMap<u32, (NaiveDate, Vec<u32>)>,
    last_league: BTreeMap<u32, Vec<u32>>,
    rotation: [[u64; 2]; 4],
    keepers: BTreeMap<(u8, u32), BTreeMap<u32, u32>>,
    league_changes: [u64; 2],
    league_starters: BTreeMap<u32, BTreeMap<u32, u32>>,
    cup_keepers: BTreeMap<u32, BTreeMap<u32, u32>>,
    small_bench: [u64; 2],
    outfield_with_keeper: u64,
}

impl SeniorSeason {
    // The historical spread and goalkeeper bands use clubs with at least twenty league sheets.
    const MIN_LEAGUE_SHEETS: u32 = 20;

    fn record(
        &mut self,
        world: &SimulatorData,
        sheet: &FieldSquad,
        fixture: FixtureContext,
        pool: &ObservedSheet,
    ) {
        use CompetitionKind::{Continental, DomesticCup, League};
        if !matches!(fixture.competition, League | DomesticCup | Continental) {
            return;
        }
        let Some(team) = world
            .team(sheet.team_id)
            .filter(|t| t.team_type == TeamType::Main)
        else {
            return;
        };
        let Some(league) = team.league_id.and_then(|id| world.league(id)) else {
            return;
        };
        let tier = league.settings.tier;
        if !(1..=2).contains(&tier) {
            return;
        }
        let keeper = sheet
            .starter_slots
            .iter()
            .find(|(_, slot)| *slot == PlayerPositionType::Goalkeeper)
            .map(|(id, _)| *id);
        if !pool.available_keepers.is_empty()
            && keeper.is_some_and(|id| !pool.available_keepers.contains(&id))
        {
            self.outfield_with_keeper += 1;
        }
        if sheet.substitutes.len() <= 9 {
            self.small_bench[1] += 1;
            self.small_bench[0] += u64::from(
                sheet
                    .substitutes
                    .iter()
                    .filter(|id| pool.available_keepers.contains(id))
                    .count()
                    >= 2,
            );
        }
        if fixture.competition == League {
            if let Some(id) = keeper {
                *self
                    .keepers
                    .entry((tier, team.id))
                    .or_default()
                    .entry(id)
                    .or_default() += 1;
            }
            self.league_changes[0] += sheet.substitutes_used.len() as u64;
            self.league_changes[1] += 1;
        }
        if tier != 1 {
            return;
        }
        if fixture.competition == League {
            if let Some(previous) = self.last_league.insert(team.id, sheet.main.clone()) {
                self.rotation[0][0] += sheet
                    .main
                    .iter()
                    .filter(|id| !previous.contains(id))
                    .count() as u64;
                self.rotation[0][1] += 1;
            }
            let starters = self.league_starters.entry(team.id).or_default();
            for id in &sheet.main {
                *starters.entry(*id).or_default() += 1;
            }
        } else if fixture.competition == DomesticCup
            && let Some(id) = keeper
        {
            *self
                .cup_keepers
                .entry(team.id)
                .or_default()
                .entry(id)
                .or_default() += 1;
        }
        let Some((last, starters)) = self
            .last
            .insert(team.id, (fixture.date, sheet.main.clone()))
        else {
            return;
        };
        let changes = sheet
            .main
            .iter()
            .filter(|id| !starters.contains(id))
            .count() as u64;
        let compare = [
            fixture.competition == DomesticCup,
            fixture.competition == Continental,
            (fixture.date - last).num_days() <= 4,
        ];
        for (total, eligible) in self.rotation[1..].iter_mut().zip(compare) {
            if eligible {
                total[0] += changes;
                total[1] += 1;
            }
        }
    }

    fn print(&self) {
        let mut top_eleven_share = 0.0;
        let mut clubs = 0u32;
        for (team, starts) in &self.league_starters {
            let league_sheets = self
                .keepers
                .get(&(1, *team))
                .map_or(0, |k| k.values().sum());
            if league_sheets < Self::MIN_LEAGUE_SHEETS {
                continue;
            }
            clubs += 1;
            let mut counts: Vec<_> = starts.values().copied().collect();
            counts.sort_unstable_by(|a, b| b.cmp(a));
            top_eleven_share += f64::from(counts.iter().take(11).sum::<u32>())
                / f64::from(counts.iter().sum::<u32>());
        }
        let top_eleven = 100.0 * top_eleven_share / f64::from(clubs);
        SeasonBands::team_sheets(self.rotation, top_eleven, self.league_changes);
        if clubs > 0 {
            println!("senior_t1_top_eleven_share_pct={:.2}", top_eleven);
        }
        println!(
            "senior_small_benches_two_keepers_and_total={:?} outfield_with_available_keeper={}",
            self.small_bench, self.outfield_with_keeper
        );
        println!(
            "senior_t1_rotation_changes_and_sheets={:?} senior_t1_t2_league_subs_and_sheets={:?}",
            self.rotation, self.league_changes
        );
        for tier in [1, 2] {
            let mut clubs = 0u32;
            let mut share = 0.0;
            let mut used = 0usize;
            let mut above_85 = 0u32;
            let mut cup = [0u32; 2];
            for ((level, team), appearances) in &self.keepers {
                let league_sheets = appearances.values().sum::<u32>();
                if *level != tier || league_sheets < Self::MIN_LEAGUE_SHEETS {
                    continue;
                }
                clubs += 1;
                used += appearances.len();
                let (first_choice, starts) = appearances
                    .iter()
                    .max_by_key(|(id, starts)| (**starts, Reverse(**id)))
                    .unwrap();
                let fraction = f64::from(*starts) / f64::from(league_sheets);
                share += fraction;
                above_85 += u32::from(fraction >= 0.85);
                if tier == 1
                    && let Some(cup_starts) = self.cup_keepers.get(team)
                {
                    cup[0] += cup_starts.get(first_choice).copied().unwrap_or(0);
                    cup[1] += cup_starts.values().sum::<u32>();
                }
            }
            if clubs > 0 {
                let average = |sum| sum / f64::from(clubs);
                SeasonBands::keepers(
                    tier,
                    average(100.0 * share),
                    average(used as f64),
                    average(100.0 * f64::from(above_85)),
                    cup,
                );
                println!(
                    "senior_keeper_tier={tier} clubs={clubs} most_used_pct={:.2} keepers_per_club={:.2} clubs_at_85_pct={:.2} cup_first_choice_and_total={cup:?}",
                    100.0 * share / f64::from(clubs),
                    used as f64 / f64::from(clubs),
                    100.0 * f64::from(above_85) / f64::from(clubs)
                );
            }
        }
    }
}

#[derive(Default)]
struct SeasonReadout {
    coaches: BTreeMap<u32, [f32; 3]>,
    limits: BTreeMap<String, u64>,
    awaiting_next_sheet: BTreeSet<(u32, u32)>,
    senior: SeniorSeason,
    rows: CensusRows,
    substituted: [u64; 4],
    first_changes: [u64; 2],
    keeper_starts: u64,
    previous: BTreeMap<u32, (Vec<u32>, Option<u32>)>,
    successive_sheets: u64,
    retained_starters: u64,
    keeper_changes: u64,
    sampled_players: BTreeSet<u32>,
}

impl SeasonReadout {
    fn settle(&mut self, game: &MatchResult, census: &Census, world: &SimulatorData) {
        let Some(raw) = &game.details else { return };
        let goals = raw.goal_timeline();
        for sheet in [&raw.left_team_players, &raw.right_team_players] {
            let Some(pool) = census
                .pending
                .lock()
                .unwrap()
                .remove(&sheet.selection.observation)
            else {
                continue;
            };
            self.side(sheet, &pool, raw, &goals);
            if let Some(fixture) = raw.fixture {
                self.senior.record(world, sheet, fixture, &pool);
            }
            let mut first = None;
            for change in raw
                .substitutions
                .iter()
                .filter(|s| s.team_id == sheet.team_id)
            {
                let minute = change.match_time_ms / 60_000;
                self.substituted[match minute {
                    0..=45 => 0,
                    46..=60 => 1,
                    61..=85 => 2,
                    _ => 3,
                }] += 1;
                first = Some(first.map_or(minute, |old: u64| old.min(minute)));
                if self.sampled_players.len() < 32
                    && (self.sampled_players.is_empty() || census.following.load(Ordering::Relaxed))
                    && !self.sampled_players.contains(&change.player_in_id)
                    && minute > 85
                    && let Some(&(_, shirt, duty)) = pool
                        .young
                        .iter()
                        .find(|(id, _, _)| *id == change.player_in_id)
                    && let Some(player) = world.player(change.player_in_id)
                    && let Some(row) = player
                        .public_appearances(world.date.date())
                        .find(|e| e.context.fixture_id.as_deref() == Some(&game.id))
                    && let Some(line) = raw.player_stats.get(&change.player_in_id)
                {
                    assert!(
                        sheet.substitutes.contains(&player.id)
                            && sheet.substitutes_used.contains(&player.id)
                    );
                    assert_eq!(row.minutes, Some(u32::from(line.minutes_played)));
                    let score_difference =
                        Self::difference_at(raw, &goals, sheet.team_id, change.match_time_ms);
                    census.samples.lock().unwrap().push(Cameo {
                        fixture: game.id.clone(),
                        team: sheet.team_id,
                        player: player.id,
                        coach: pool.coach,
                        date: raw.fixture.map_or(world.date.date(), |f| f.date),
                        minute,
                        minutes_played: line.minutes_played,
                        score_difference,
                        shirt,
                        duty,
                        next: None,
                    });
                    self.sampled_players.insert(player.id);
                    census.following.store(true, Ordering::Relaxed);
                }
            }
            if let Some(minute) = first {
                self.first_changes[0] += minute;
                self.first_changes[1] += 1;
            }
        }
    }

    fn difference_at(raw: &MatchResultRaw, goals: &[(u64, bool)], team: u32, time: u64) -> i32 {
        let home = team == raw.left_team_players.team_id;
        let carry = i32::from(raw.fixture.and_then(|f| f.first_leg_lead).unwrap_or(0));
        goals.iter().take_while(|(at, _)| *at < time).fold(
            if home { carry } else { -carry },
            |difference, (_, for_home)| difference + if *for_home == home { 1 } else { -1 },
        )
    }

    fn side(
        &mut self,
        sheet: &FieldSquad,
        pool: &ObservedSheet,
        raw: &MatchResultRaw,
        goals: &[(u64, bool)],
    ) {
        let keeper = sheet
            .starter_slots
            .iter()
            .find(|(_, s)| *s == PlayerPositionType::Goalkeeper)
            .map(|&(id, _)| id);
        self.keeper_starts += u64::from(keeper.is_some());
        if let Some((previous, gloves)) = self
            .previous
            .insert(sheet.team_id, (sheet.main.clone(), keeper))
        {
            self.successive_sheets += 1;
            self.retained_starters +=
                sheet.main.iter().filter(|p| previous.contains(p)).count() as u64;
            self.keeper_changes += u64::from(keeper != gloves);
        }
        self.coaches.insert(pool.coach, pool.profile);
        for (reason, count) in &pool.limits {
            *self.limits.entry(reason.clone()).or_default() += count;
        }
        for &(id, _, duty) in &pool.young {
            let row = self
                .rows
                .entry((pool.coach, duty.as_i18n_key(), pool.stakes))
                .or_default();
            row.eligible += 1;
            if self.awaiting_next_sheet.remove(&(sheet.team_id, id)) {
                row.next_opportunities += 1;
                row.next_starts += u64::from(sheet.main.contains(&id));
            }
            row.starts += u64::from(sheet.main.contains(&id));
            row.unused_bench +=
                u64::from(sheet.substitutes.contains(&id) && !sheet.substitutes_used.contains(&id));
            if let Some(change) = raw.substitutions.iter().find(|c| c.player_in_id == id)
                && let Some(stats) = raw.player_stats.get(&id)
            {
                self.awaiting_next_sheet.insert((sheet.team_id, id));
                row.sub_apps += 1;
                let minutes = u64::from(stats.minutes_played);
                row.sub_minutes += minutes;
                row.forced_minutes += u64::from(change.reason.is_forced()) * minutes;
                row.protected_minutes +=
                    u64::from(change.reason == SubstitutionReason::YouthProtection) * minutes;
                if change.match_time_ms <= 85 * 60_000 {
                    continue;
                }
                let difference =
                    Self::difference_at(raw, goals, sheet.team_id, change.match_time_ms);
                row.late_minutes[(difference.signum() + 1) as usize] +=
                    u64::from(stats.minutes_played);
            }
        }
    }
}

#[tokio::test]
#[ignore = "advances the shipped world for a season in the optimized census"]
async fn shipped_world_selection_census() {
    let days = var("OF_CENSUS_DAYS").map_or(365, |value| {
        value.parse::<u32>().expect("positive day count")
    });
    assert!(days > 0);
    let workers = available_parallelism().unwrap().get();
    RandomEngine::set_seed(17);
    WorldStart::pin_generation_date(NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()).unwrap();
    MatchRuntime::set_recordings_mode(false);
    MatchRuntime::init_engine_pool(workers);
    let census = Arc::new(Census::default());
    assert!(SelectionObservation::install(census.clone()));
    let mut world = DatabaseGenerator::generate(&DatabaseLoader::load());
    let mut spartak = SpartakKeepers::default();
    spartak.report(&world, 0);
    let start = Instant::now();
    let mut matches = 0;
    let mut goals = [0_u64; 2];
    let mut draws = 0;
    let mut goalless = 0;
    let mut readout = SeasonReadout::default();
    let mut ratings = ratings::RatingCensus::default();
    ratings.sample(&world, 0, days);
    for day in 1..=days {
        let date = world.date;
        let result = FootballSimulator::simulate(&mut world).await;
        assert_eq!(
            result.panicked_continents, 0,
            "seed=17 day={day} date={date}"
        );
        for game in &result.match_results {
            if day <= 35 {
                spartak.record(game);
            }
            readout.settle(game, &census, &world);
            let home = u64::from(game.score.home_team.get());
            let away = u64::from(game.score.away_team.get());
            matches += 1;
            goals[0] += home;
            goals[1] += away;
            draws += u64::from(home == away);
            goalless += u64::from(home + away == 0);
        }
        if day <= 35 {
            spartak.report(&world, day);
        }
        census.pending.lock().unwrap().clear();
        if day == days / 2 || day == days {
            ratings.sample(&world, day, days);
        }
        if day % 7 == 0 || day == days {
            println!(
                "seed=17 workers={workers} day={day} matches={matches} elapsed_s={:.3}",
                start.elapsed().as_secs_f64()
            );
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    PerformanceProfiler::report("shipped-world census");
    println!(
        "seed=17 workers={workers} days={days} cases={matches} seconds_per_day={:.3} cases_per_second={:.2} goals={goals:?} draws={draws} goalless={goalless} sheets={} eligible={}",
        elapsed / f64::from(days),
        f64::from(matches) / elapsed,
        census.sheets.load(Ordering::Relaxed),
        census.eligible.load(Ordering::Relaxed)
    );
    println!(
        "keeper_starts={} timing={:?} first_change_minutes_and_sides={:?}",
        readout.keeper_starts, readout.substituted, readout.first_changes
    );
    println!(
        "consecutive_sheets={} retained_starters={} keeper_changes={}",
        readout.successive_sheets, readout.retained_starters, readout.keeper_changes
    );
    SeasonBands::fixtures(matches, goals, draws, goalless, readout.first_changes);
    readout.senior.print();
    println!("youth_selection_limits={:?}", readout.limits);
    for (coach, profile) in &readout.coaches {
        println!("coach_profile={coach} judging_youth_risk={profile:?}");
    }
    for ((coach, duty, stakes), row) in &readout.rows {
        println!(
            "coach={coach} duty={duty} stakes={stakes} eligible={} starts={} unused={} sub_apps={} sub_minutes={} forced_minutes={} youth_protection_minutes={} next_eligible={} next_starts={} late_minutes_behind_level_ahead={:?}",
            row.eligible,
            row.starts,
            row.unused_bench,
            row.sub_apps,
            row.sub_minutes,
            row.forced_minutes,
            row.protected_minutes,
            row.next_opportunities,
            row.next_starts,
            row.late_minutes
        );
    }
    let samples = census.samples.lock().unwrap();
    if let Some(sample) = samples.iter().find(|s| s.next.is_some()) {
        println!(
            "cameo fixture={} team={} player={} coach={} date={} entered_minute={} credited_minutes={} score_difference={} shirt={:?} duty={:?} next_eligible_coach_assessment={:?}",
            sample.fixture,
            sample.team,
            sample.player,
            sample.coach,
            sample.date,
            sample.minute,
            sample.minutes_played,
            sample.score_difference,
            sample.shirt,
            sample.duty,
            sample.next
        );
    } else {
        println!(
            "tracked_cameos={} next_eligible_coach_assessment=unknown",
            samples.len()
        );
        assert!(
            days < 365,
            "no sampled cameo reached a subsequent eligible coach assessment"
        );
    }
    assert!(matches > 0 && census.sheets.load(Ordering::Relaxed) > 0);
}
