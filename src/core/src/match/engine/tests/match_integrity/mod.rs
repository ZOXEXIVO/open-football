//! Audit the production match loop including light ticks and off-camera play.
//! The observer is local to the test thread. Other matches neither share
//! counters nor consume a different sequence of random draws.
//!
//! cargo test --locked -p core --profile fast --lib audit_seeded_matches -- --ignored --nocapture
//! MATCH_AUDIT_FIRST and MATCH_AUDIT_COUNT select consecutive fixture numbers.
//! Set MATCH_AUDIT_DIR to keep the counters, first violations and complete
//! match report for each fixture in a separate JSON file.

mod ball;
mod players;
mod result;

use super::kickoff_tests::{everybody_at, squad_for};
use super::synthetic_match::export;
use crate::Tactics;
use crate::club::team::tactics::MatchTacticType;
use crate::r#match::engine::{MatchEngineConfig, MatchEnvironment, Pitch, Weather};
use crate::r#match::{Ball, FootballEngine, MatchContext, MatchField, MatchResultRaw, MatchSquad};
use crate::utils::random::engine::RandomEngine;
use ball::Flight;
use chrono::NaiveDate;
use players::Pose;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::env;

thread_local! {
    static ACTIVE: RefCell<Option<Box<Monitor>>> = const { RefCell::new(None) };
}

#[derive(Default, Serialize)]
pub(crate) struct Monitor {
    tick: u64,
    ticks: u64,
    live: u64,
    player_ticks: u64,
    jumps: u64,
    header_entries: u64,
    restarting: bool,
    free: u64,
    turf: u64,
    frame: u64,
    keeper: u64,
    contacts: u64,
    headers: u64,
    peak: f32,
    fastest: f32,
    max_lift: f32,
    fastest_run: f32,
    #[serde(skip)]
    flight: Flight,
    #[serde(skip)]
    expected: Ball,
    #[serde(skip)]
    poses: Vec<Pose>,
    failures: BTreeMap<&'static str, usize>,
    examples: Vec<String>,
}

impl Monitor {
    fn observe(f: impl FnOnce(&mut Self)) {
        ACTIVE.with_borrow_mut(|slot| {
            if let Some(monitor) = slot {
                f(monitor);
            }
        });
    }

    fn fail(&mut self, rule: &'static str, detail: impl FnOnce() -> String) {
        let n = self.failures.entry(rule).or_default();
        *n += 1;
        if *n <= 2 {
            self.examples
                .push(format!("{}ms {rule} {}", self.tick * 10, detail()));
        }
    }

    pub(crate) fn before_ball(field: &MatchField, ctx: &MatchContext) {
        Self::observe(|m| {
            m.tick = ctx.current_tick();
            m.live += 1;
            m.flight = Flight::at(&field.ball);
            m.restarting = m.flight.stopped;
            m.poses.clear();
            m.poses.extend(field.players.iter().map(Pose::of));
        });
    }

    pub(crate) fn after_ball(field: &MatchField, ctx: &MatchContext) {
        Self::observe(|m| {
            // The carry tracker settles changes of owner during Ball::update.
            m.check_lifecycle(&field.ball);
            m.check_flight(field, ctx, true);
            m.flight = Flight::at(&field.ball);
        });
    }

    pub(crate) fn after_events(field: &MatchField, ctx: &MatchContext) {
        Self::observe(|m| {
            m.check_flight(field, ctx, false);
            m.check_state(field, true);
        });
    }

    pub(crate) fn dead(field: &MatchField, ctx: &MatchContext) {
        Self::observe(|m| {
            m.tick = ctx.current_tick();
            m.check_state(field, false);
        });
    }

    fn check_state(&mut self, field: &MatchField, live: bool) {
        self.ticks += 1;
        self.check_ball(field);
        self.check_players(field, live);
    }

    fn squad(team: u32, shape: MatchTacticType, level: f32) -> MatchSquad {
        let positions = Tactics::new(shape);
        let make = |offset, skill, reserve| {
            squad_for(
                team,
                team * 100 + offset,
                everybody_at(skill),
                shape,
                positions.positions(),
                reserve,
            )
        };
        let mut squad = make(0, level, false);
        squad.substitutes = make(11, level - 1.0, true).main_squad;
        squad
    }

    fn run(index: usize) -> bool {
        let shapes = [
            MatchTacticType::T442,
            MatchTacticType::T433,
            MatchTacticType::T4231,
        ];
        let (left, right) = [(14., 14.), (10., 17.), (16., 9.), (8., 8.), (18., 18.)][index % 5];
        // PlayerBuilder draws traits before MatchContext's RNG exists.
        // Give that draw its own stream, independent of fixture order and
        // test thread. Release the shared seed before kickoff.
        let seed = index as u64 + 1;
        let (home, away) = {
            let _guard = RandomEngine::hold_seed_for_test(seed);
            RandomEngine::with_country_stream(seed, || {
                (
                    Self::squad(1, shapes[index % 3], left),
                    Self::squad(2, shapes[index / 3 % 3], right),
                )
            })
        };
        let (weather, pitch) = [
            (Weather::Clear, Pitch::Normal),
            (Weather::Rain, Pitch::Wet),
            (Weather::Wind, Pitch::DryFast),
            (Weather::Snow, Pitch::Worn),
            (Weather::HeavyRain, Pitch::Muddy),
            (Weather::Hot, Pitch::Perfect),
            (Weather::Cold, Pitch::Normal),
        ][index % 7];
        let config = MatchEngineConfig {
            seed: Some(seed),
            today: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
            environment: MatchEnvironment {
                weather,
                pitch,
                ..Default::default()
            },
            is_knockout: index % 4 == 3,
            ..Default::default()
        };
        ACTIVE.set(Some(Box::default()));
        let result = FootballEngine::<840, 545>::play_with_config(home, away, config);
        let mut m = ACTIVE.take().unwrap();
        m.check_result(&result);
        #[derive(Serialize)]
        struct Report<'a> {
            seed: u64,
            levels: [f32; 2],
            monitor: &'a Monitor,
            result: &'a MatchResultRaw,
        }
        export(
            "MATCH_AUDIT_DIR",
            &format!("fixture-{index}"),
            &Report {
                seed,
                levels: [left, right],
                monitor: &m,
                result: &result,
            },
        );
        let score = result.score.as_ref().unwrap();
        println!(
            "fixture={index} seed={seed} {weather:?}/{pitch:?} {left}v{right} {}-{} ticks={} field={} players={} flight={} bounces={} frame={} contacts={} high={} jumps={} heading={} keeper={} peak={:.2}m speed={:.1}m/s lift={:.2}m run={:.1}m/s errors={:?}",
            score.home_team.get(),
            score.away_team.get(),
            m.ticks,
            m.live,
            m.player_ticks,
            m.free,
            m.turf,
            m.frame,
            m.contacts,
            m.headers,
            m.jumps,
            m.header_entries,
            m.keeper,
            m.peak,
            m.fastest,
            m.max_lift,
            m.fastest_run,
            m.failures
        );
        for example in m.examples {
            println!("  {example}");
        }
        m.failures.is_empty()
    }
}

#[test]
fn a_full_match_obeys_contact_and_state_invariants() {
    assert!(Monitor::run(0));
}

#[test]
#[ignore = "multi-fixture audit, run with --profile fast"]
fn audit_seeded_matches() {
    let first = env::var("MATCH_AUDIT_FIRST").map_or(0, |v| v.parse::<usize>().unwrap());
    let count = env::var("MATCH_AUDIT_COUNT").map_or(16, |v| v.parse::<usize>().unwrap());
    assert!(count > 0);
    let failed: Vec<_> = (first..first.checked_add(count).unwrap())
        .filter(|&fixture| !Monitor::run(fixture))
        .collect();
    assert!(failed.is_empty(), "failed fixtures {failed:?}");
}

#[test]
fn the_monitor_rejects_an_invented_bounce_and_an_unearned_header() {
    let (mut field, ctx, _) = FootballEngine::<840, 545>::prepare_match(
        Monitor::squad(1, MatchTacticType::T442, 12.),
        Monitor::squad(2, MatchTacticType::T442, 12.),
        &MatchEngineConfig {
            seed: Some(84),
            ..Default::default()
        },
    );
    let b = &mut field.ball;
    *b = Ball::with_coord(840., 545.);
    b.position.z = 2.63;
    b.velocity.x = 1.5;
    let mut m = Monitor {
        flight: Flight::at(b),
        ..Default::default()
    };
    b.update_velocity();
    b.apply_movement();
    m.check_flight(&field, &ctx, true);
    assert!(m.failures.is_empty());

    field.ball.velocity.x *= -1.;
    m.check_flight(&field, &ctx, true);
    assert_eq!(m.failures["unattributed change"], 1);

    let p = &mut field.players[1];
    p.position = m.flight.at;
    p.position.z = 0.;
    let id = p.id;
    field.ball.record_touch(id, p.team_id, 1, false);
    m.check_flight(&field, &ctx, true);
    assert_eq!(m.failures["high contact"], 1);
    field.get_player_mut(id).unwrap().height = 0.8;
    m.check_flight(&field, &ctx, true);
    assert_eq!(m.headers, 1);

    field.ball.velocity.z = f32::NAN;
    m.check_ball(&field);
    assert_eq!(m.failures["ball bounds"], 1);
}
