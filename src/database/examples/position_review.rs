//! Play the eight Russian Premier League opening fixtures with real squads.
//! Run with the profile_match profile and pass an output directory.
#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

use chrono::NaiveDate;
use core::MatchRuntime;
use core::r#match::squad::{SelectionCompetition, SelectionContext};
use core::r#match::{FootballEngine, MatchEngineConfig, MatchSquad, RecordingScope};
use core::utils::random::engine::RandomEngine;
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use rayon::prelude::*;
use serde::Serialize;
use serde_json::to_writer;
use std::env::args;
use std::fs::{File, create_dir_all};
use std::io::{BufWriter, Write};
use std::path::Path;

struct Round;
impl Round {
    fn save(dir: &Path, file: &str, value: &impl Serialize) {
        let mut w = BufWriter::with_capacity(256 * 1024, File::create(dir.join(file)).unwrap());
        to_writer(&mut w, value).unwrap();
        w.flush().unwrap();
    }
    fn play(home: MatchSquad, away: MatchSquad, date: NaiveDate, seed: u64, base: &Path) {
        let id = format!("{}_{}_{}", home.team_id, away.team_id, seed);
        let path = base.join(&id);
        create_dir_all(&path).unwrap();
        println!("Starting {} v {} ({id})", home.team_name, away.team_name);
        let cfg = MatchEngineConfig {
            today: date,
            seed: Some(seed),
            match_recordings: MatchRuntime::recordings_mode(),
            ..Default::default()
        };
        let raw = FootballEngine::<840, 545>::play_with_config(home, away, cfg);
        let data = &raw.position_data;
        assert!(data.recorded_segments().is_none());
        assert!(data.is_tracking_events() && !data.match_events().is_empty());
        assert!(
            data.ball_track()
                .windows(2)
                .any(|p| p[1].timestamp - p[0].timestamp == 10)
        );
        assert!(data.max_timestamp() > 5_400_000);
        Self::save(&path, "result.json", &raw);
        Self::save(
            &path,
            "passes.json",
            &data.get_passes_in_window(0, raw.match_time_ms + 1_000_000),
        );
        Self::save(&path, "positions.json", data);
        println!(
            "Finished {id} {} ms, {} ball samples, {} events",
            data.max_timestamp(),
            data.ball_track().len(),
            data.match_events().len()
        );
    }
    fn run() {
        let base = args().nth(1).expect("pass the output directory");
        let base = Path::new(&base);
        create_dir_all(base).unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        WorldStart::pin_generation_date(date).unwrap();
        RandomEngine::set_seed(17);
        assert!(
            MatchRuntime::events_mode()
                && MatchRuntime::recordings_mode()
                && MatchRuntime::recording_scope() == RecordingScope::Full,
            "use cargo run --profile profile_match -p database --example position_review -- <directory>"
        );
        let mut db = DatabaseLoader::load();
        let country = db.club_by_id(1529).unwrap().country_id;
        db.countries.retain(|c| c.id == country);
        let world = DatabaseGenerator::generate(&db);
        let fixtures = [
            (1529, 1301106),
            (130509, 1301104),
            (1518, 58145316),
            (1520, 58046584),
            (1523, 58029064),
            (1525, 1301108),
            (58145347, 58137861),
            (58145944, 58127493),
        ];
        let ctx = SelectionContext {
            date,
            match_importance: 1.0,
            competition: SelectionCompetition::League,
            ..Default::default()
        };
        let mut names = Vec::new();
        let mut inputs = Vec::new();
        for (i, (a, b)) in fixtures.into_iter().enumerate() {
            let mut select = |id| {
                let team = world
                    .team(id)
                    .unwrap_or_else(|| panic!("missing team {id}"));
                for p in team.players.iter() {
                    names.push((
                        id,
                        team.name.clone(),
                        p.id,
                        p.full_name.display_last_name().to_string(),
                    ));
                }
                team.get_enhanced_match_squad(&[], &ctx)
            };
            inputs.push((select(a), select(b), 2026080100 + i as u64));
        }
        Self::save(base, "names.json", &names);
        inputs
            .into_par_iter()
            .for_each(|(a, b, seed)| Self::play(a, b, date, seed, base));
    }
}
fn main() {
    Round::run()
}
