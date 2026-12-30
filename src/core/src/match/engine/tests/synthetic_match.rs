//! Shared squads, recordings and trace export for synthetic matches.
use super::goal_celebration_tests::squad_in;
use super::recording_globals::RecordingGlobals;
use crate::club::team::tactics::MatchTacticType;
use crate::r#match::{FootballEngine, MatchResultRaw, MatchSquad, RecordingScope};
use crate::{MatchRuntime, Tactics};
use serde::Serialize;
use std::env::var_os;
use std::fs::{create_dir_all, write};
use std::path::PathBuf;

pub(super) type Engine = FootballEngine<840, 545>;

pub(super) fn squads(shape: MatchTacticType) -> (MatchSquad, MatchSquad) {
    let tactics = Tactics::new(shape);
    let mut home = squad_in(1, 100, shape, tactics.positions());
    let mut away = squad_in(2, 200, shape, tactics.positions());
    for team in [&mut home, &mut away] {
        for p in &mut team.main_squad {
            p.skills.mental.raise_floor(12.);
            p.skills.technical.raise_floor(12.);
            p.skills.physical.raise_floor(12.);
            if p.tactical_position.current_position.is_goalkeeper() {
                p.skills.goalkeeping.raise_floor(12.);
            }
        }
    }
    (home, away)
}

pub(super) fn full_match(shape: MatchTacticType, seed: u64) -> MatchResultRaw {
    let _guard = RecordingGlobals::lock();
    let (mut home, mut away) = squads(shape);
    // Break the penalty skill tie so the lowest id (the keeper) does not take every kick.
    for team in [&mut home, &mut away] {
        let taker = team
            .main_squad
            .iter_mut()
            .find(|p| p.tactical_position.current_position.is_forward())
            .unwrap();
        taker.skills.technical.penalty_taking = 18.;
    }
    let previous = (MatchRuntime::recording_scope(), MatchRuntime::events_mode());
    MatchRuntime::set_recording_scope(RecordingScope::Full);
    MatchRuntime::set_events_mode(true);
    let result = Engine::play_seeded(home, away, true, false, false, Some(seed));
    MatchRuntime::set_recording_scope(previous.0);
    MatchRuntime::set_events_mode(previous.1);
    result
}

pub(super) fn export(variable: &str, name: &str, data: &impl Serialize) {
    if let Some(path) = var_os(variable) {
        let dir = PathBuf::from(path);
        create_dir_all(&dir).unwrap();
        write(
            dir.join(format!("{name}.json")),
            serde_json::to_vec(data).unwrap(),
        )
        .unwrap();
    }
}
