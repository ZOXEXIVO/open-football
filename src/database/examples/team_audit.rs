//! Play all 240 home and away fixtures with opening squads for calibration.
//! Run with the profile_match profile and pass an output directory.
#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

use chrono::NaiveDate;
use core::MatchRuntime;
use core::r#match::squad::{SelectionCompetition, SelectionContext};
use core::r#match::{
    FieldSquad, FootballEngine, MatchCalibrationStats, MatchEngineConfig, MatchResultRaw,
    MatchSquad, RecordingScope,
};
use core::utils::random::engine::RandomEngine;
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use flate2::Compression;
use flate2::write::GzEncoder;
use rayon::prelude::*;
use serde::Serialize;
use serde_json::{from_slice, to_writer};
use std::collections::BTreeMap;
use std::env::args;
use std::fs::{File, create_dir_all, read};
use std::io::{BufWriter, Write};
use std::path::Path;

#[derive(Default)]
struct TeamLine {
    goals: u32,
    own_goals: u32,
    shots: u32,
    on_target: u32,
    faced: u32,
    saves: u32,
    xg: f64,
}

impl TeamLine {
    fn read(result: &MatchResultRaw, squad: &FieldSquad, fixture: &str) -> Self {
        let mut line = Self::default();
        for id in squad.dressing_room() {
            let Some(p) = result.player_stats.get(&id) else {
                continue;
            };
            assert!(
                p.goals <= p.shots_on_target && p.shots_on_target <= p.shots_total,
                "{fixture} player {id} has {} goals from {} on target and {} attempts",
                p.goals,
                p.shots_on_target,
                p.shots_total
            );
            assert!(
                p.passes_completed <= p.passes_attempted,
                "{fixture} player {id}"
            );
            line.goals += u32::from(p.goals);
            line.own_goals += u32::from(p.own_goals);
            line.shots += u32::from(p.shots_total);
            line.on_target += u32::from(p.shots_on_target);
            line.faced += u32::from(p.shots_faced);
            line.saves += u32::from(p.saves);
            line.xg += f64::from(p.xg);
        }
        line
    }

    fn check(&self, opponent: &Self, scored: u32, fixture: &str) {
        assert_eq!(scored, self.goals + opponent.own_goals, "{fixture}");
        assert_eq!(self.on_target, self.goals + opponent.saves, "{fixture}");
        assert_eq!(self.on_target, opponent.faced, "{fixture}");
    }
}

#[derive(Default, Serialize)]
struct TeamTotals {
    matches: u32,
    goals_for: u32,
    goals_against: u32,
    shots: u32,
    on_target: u32,
    saves: u32,
    xg: f64,
}

impl TeamTotals {
    fn add(&mut self, line: &TeamLine, scored: u32, conceded: u32) {
        self.matches += 1;
        self.goals_for += scored;
        self.goals_against += conceded;
        self.shots += line.shots;
        self.on_target += line.on_target;
        self.saves += line.saves;
        self.xg += line.xg;
    }
}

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
        Self::save(&path, "events.json", &data.match_events());
        let file = File::create(path.join("positions.json.gz")).unwrap();
        let mut gz = GzEncoder::new(BufWriter::new(file), Compression::new(3));
        to_writer(&mut gz, data).unwrap();
        gz.finish().unwrap().flush().unwrap();
        File::create(path.join("complete")).unwrap();
        println!(
            "Finished {id} {} ms, {} ball samples, {} events",
            data.max_timestamp(),
            data.ball_track().len(),
            data.match_events().len()
        );
    }
    // Read the saved results so a resumed run checks every fixture, including
    // games already complete when this process started.
    fn audit(base: &Path, games: &[(&MatchSquad, &MatchSquad, u64)]) {
        let mut batch = MatchCalibrationStats::default();
        let mut teams = BTreeMap::<&str, TeamTotals>::new();
        for (home, away, seed) in games {
            let id = format!("{}_{}_{}", home.team_id, away.team_id, seed);
            let bytes = read(base.join(&id).join("result.json")).unwrap();
            let raw: MatchResultRaw = from_slice(&bytes).unwrap();
            let score = raw.score.as_ref().unwrap();
            let h = u32::from(score.home_team.get());
            let a = u32::from(score.away_team.get());
            let timeline = raw.goal_timeline();
            assert_eq!(timeline.len(), (h + a) as usize, "{id}");
            assert_eq!(timeline.iter().filter(|e| e.1).count(), h as usize, "{id}");
            let left = TeamLine::read(&raw, &raw.left_team_players, &id);
            let right = TeamLine::read(&raw, &raw.right_team_players, &id);
            left.check(&right, h, &id);
            right.check(&left, a, &id);
            teams.entry(&home.team_name).or_default().add(&left, h, a);
            teams.entry(&away.team_name).or_default().add(&right, a, h);
            batch.record(&raw);
        }
        Self::save(base, "team-totals.json", &teams);
        println!("Per game                   GF     GA  Shots    SoT  Saves     xG");
        for (team, t) in teams {
            let n = f64::from(t.matches);
            let mean = |v| f64::from(v) / n;
            println!(
                "{team:22} {:6.2} {:6.2} {:6.2} {:6.2} {:6.2} {:6.2}",
                mean(t.goals_for),
                mean(t.goals_against),
                mean(t.shots),
                mean(t.on_target),
                mean(t.saves),
                t.xg / n
            );
        }
        println!("{} fixtures checked", batch.matches);
        for metric in batch.report_lines() {
            if metric.checked && !metric.name.contains("equal teams") {
                let flag = if metric.in_band() { "OK" } else { "REVIEW" };
                println!(
                    "{} {:.4} [{}..{}] {flag}",
                    metric.name, metric.value, metric.accept_min, metric.accept_max
                );
            }
        }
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
            "use cargo run --profile profile_match -p database --example team_audit -- <directory>"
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
        let mut teams = Vec::new();
        for (a, b) in fixtures {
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
            teams.extend([select(a), select(b)]);
        }
        Self::save(base, "names.json", &names);
        let mut games = Vec::new();
        for (i, a) in teams.iter().enumerate() {
            for (j, b) in teams.iter().enumerate() {
                if i != j {
                    let seed = 2026081000 + (i * teams.len() + j) as u64;
                    games.push((a, b, seed));
                }
            }
        }
        games.par_iter().for_each(|&(a, b, seed)| {
            if !base
                .join(format!("{}_{}_{}", a.team_id, b.team_id, seed))
                .join("complete")
                .is_file()
            {
                Self::play(a.clone(), b.clone(), date, seed, base);
            }
        });
        Self::audit(base, &games);
    }
}
fn main() {
    Round::run()
}
