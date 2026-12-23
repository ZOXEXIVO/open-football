//! Audit of the blueprint projection: every player of the opening world and a
//! thousand academy intakes, read for weights held at the edge of their band
//! and for targets that do not score the player's potential.
//!
//! `cargo test -p database --release blueprint_audit -- --ignored --nocapture`

use crate::{DatabaseGenerator, DatabaseLoader, WorldStart};
use chrono::NaiveDate;
use core::club::player::development::{SkillBlueprint, SkillKey};
use core::utils::random::engine::RandomEngine;
use core::world::CountryWorkers;
use core::{PeopleNameGeneratorData, Player, PlayerGenerator, PlayerPositionType};
use rayon::ThreadPoolBuilder;
use std::num::NonZeroUsize;

type Values = [f32; SkillKey::ALL.len()];

#[derive(Default)]
struct BlueprintAudit {
    players: usize,
    clamped: usize,
    light: usize,
    heavy: usize,
    weights: usize,
    off_potential: usize,
    worst: f32,
    exhausted: usize,
    unreachable: usize,
    overspent: usize,
    over_three: usize,
    worst_retained: f32,
}

impl BlueprintAudit {
    fn scores(position: PlayerPositionType, opening: &Values, targets: &Values) -> (f32, f32) {
        let retained = SkillKey::ALL.map(|k| opening[k.idx()].max(targets[k.idx()]));
        (
            SkillBlueprint::score(position, targets),
            SkillBlueprint::score(position, &retained),
        )
    }

    fn read(&mut self, player: &Player) {
        self.players += 1;
        let blueprint = player.development.blueprint;
        if blueprint.clamped() {
            self.clamped += 1;
        }
        for w in blueprint.weights().into_iter().filter(|w| *w > 0.0) {
            self.weights += 1;
            if w <= 0.05 {
                self.light += 1;
            }
            if w >= 2.5 {
                self.heavy += 1;
            }
        }
        let position = player.position();
        let pa = player.player_attributes.potential_ability;
        let targets = SkillBlueprint::targets(&blueprint.weights(), position, pa);
        let mut opening = [0.; SkillKey::ALL.len()];
        for (value, (_, v)) in opening.iter_mut().zip(player.skills.iter_all()) {
            *value = v;
        }
        let (score, retained) = Self::scores(position, &opening, &targets);
        let raw = SkillBlueprint::score(position, &opening);
        let miss = (score - f32::from(pa)).abs();
        self.worst = self.worst.max(miss);
        if miss > 1.0 {
            self.off_potential += 1;
        }
        if [2000588349, 2000241044].contains(&player.id) {
            println!(
                "{} {position:?} raw={raw} pa={pa} target={score} retained={retained} targets={targets:?}",
                player.id
            );
        }
        let maximum = opening.map(|v| if v > 0. { 20. } else { 0. });
        if player.skills.calculate_ability_for_position(position) >= pa {
            self.exhausted += 1;
        } else if SkillBlueprint::score(position, &maximum) < f32::from(pa) {
            self.unreachable += 1;
        } else {
            let excess = retained - f32::from(pa);
            self.overspent += usize::from(excess.abs() > 1.);
            self.over_three += usize::from(excess > 3.);
            self.worst_retained = self.worst_retained.max(excess.abs());
        }
    }

    fn print(&self, label: &str) {
        println!(
            "{label} eligible={} exhausted={} unreachable={} retained_misses={} over_three={} worst_retained={}",
            self.players - self.exhausted - self.unreachable,
            self.exhausted,
            self.unreachable,
            self.overspent,
            self.over_three,
            self.worst_retained
        );
        println!(
            "{label}: {} players, {} with a clamped weight ({:.2}%; of {} weights {} at the floor, {} at the cap), {} whose targets miss their potential by more than 1 (worst {:.2})",
            self.players,
            self.clamped,
            100.0 * self.clamped as f32 / self.players.max(1) as f32,
            self.weights,
            self.light,
            self.heavy,
            self.off_potential,
            self.worst
        );
    }
}

#[test]
fn projection_cost_keeps_the_continuous_endpoints() {
    let position = PlayerPositionType::MidfielderCenter;
    for (level, expected) in [(1., -91.), (310. / 19., 200.), (20., 270.)] {
        let (score, retained) = BlueprintAudit::scores(position, &[20.; 50], &[level; 50]);
        assert!((score - expected).abs() < 0.001);
        assert!((retained - 270.).abs() < 0.001);
    }
}

#[test]
#[ignore]
fn blueprint_audit() {
    let today = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
    WorldStart::pin_generation_date(today).unwrap();
    ThreadPoolBuilder::new()
        .num_threads(1)
        .build_global()
        .unwrap();
    RandomEngine::set_seed(17);
    CountryWorkers::configure(NonZeroUsize::new(16).unwrap()).unwrap();
    let data = DatabaseGenerator::generate(&DatabaseLoader::load());
    let mut world = BlueprintAudit::default();
    for continent in &data.continents {
        for country in &continent.countries {
            for club in &country.clubs {
                for player in &club.academy.players.players {
                    world.read(player);
                }
                for team in &club.teams.teams {
                    for player in &team.players.players {
                        world.read(player);
                    }
                }
            }
        }
    }
    for player in data.free_agents.iter() {
        world.read(player);
    }
    world.print("opening world");

    let names = PeopleNameGeneratorData {
        first_names: vec!["Audit".into()],
        last_names: vec!["Intake".into()],
        nicknames: vec![],
    };
    let positions = [
        PlayerPositionType::Goalkeeper,
        PlayerPositionType::DefenderCenter,
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefensiveMidfielder,
        PlayerPositionType::MidfielderCenter,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::AttackingMidfielderCenter,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::Striker,
    ];
    let mut intakes = BlueprintAudit::default();
    for i in 0..1000 {
        let player = PlayerGenerator::generate(1, today, positions[i % 9], (i % 20) as u8, &names);
        intakes.read(&player);
    }
    intakes.print("academy intakes");
    assert_eq!(
        world.overspent, 0,
        "opening strengths would crowd out other gains"
    );
    assert_eq!(
        intakes.overspent, 0,
        "academy strengths would crowd out other gains"
    );
    assert_eq!(
        world.off_potential, 0,
        "a world player's blueprint misses his potential"
    );
    assert_eq!(
        intakes.off_potential, 0,
        "an intake's blueprint misses his potential"
    );
}
