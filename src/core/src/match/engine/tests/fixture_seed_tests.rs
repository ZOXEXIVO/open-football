//! A pinned sim seed reaches the engine through the fixture: the same
//! fixture plays out the same whatever batch carries it, and an unpinned
//! world keeps drawing every match from entropy.

#![cfg(test)]

use super::goal_celebration_tests::squad;
use crate::r#match::engine::context::MatchEngineConfig;
use crate::r#match::{
    CompetitionKind, FixtureContext, MatchPlayEnginePool, MatchResultRaw, SquadFixture,
};
use crate::utils::random::engine::RandomEngine;
use chrono::NaiveDate;
use std::fmt::Write as _;

fn fixture(id: &str) -> FixtureContext {
    FixtureContext::new(
        id,
        NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
        CompetitionKind::League,
        false,
    )
}

fn first(index: usize) -> SquadFixture {
    (index, squad(1, 100), squad(2, 200), fixture("seed-first"))
}

fn second(index: usize) -> SquadFixture {
    (index, squad(3, 300), squad(4, 400), fixture("seed-second"))
}

/// Score plus every player's line, in player order.
fn outcome(raw: &MatchResultRaw) -> String {
    let mut out = format!("{:?}", raw.score);
    let mut stats: Vec<_> = raw.player_stats.iter().collect();
    stats.sort_by_key(|(id, _)| **id);
    for (id, line) in stats {
        let _ = write!(out, "|{id}:{line:?}");
    }
    out
}

fn played(results: &[(usize, MatchResultRaw)], index: usize) -> String {
    results
        .iter()
        .find(|(i, _)| *i == index)
        .map(|(_, raw)| outcome(raw))
        .expect("every fixture comes back")
}

#[test]
fn club_match_carries_its_official_appearance_sheet_in_either_engine() {
    use crate::continent::competitions::{CompetitionStage, CompetitionTier};
    use crate::r#match::Match;
    let id = String::from("quarter-final-leg-2");
    let mut context = FixtureContext::new(
        &id,
        NaiveDate::from_ymd_opt(2027, 4, 8).unwrap(),
        CompetitionKind::Continental,
        true,
    );
    context.continental_round = Some(CompetitionStage::QuarterFinals);
    let tier = CompetitionTier::EuropaLeague;
    let home = squad(1, 100);
    let away = squad(2, 200);
    let starters: Vec<_> = home.main_squad.iter().map(|p| p.id).collect();
    let result = Match::make(
        id.clone(),
        tier.league_id(),
        tier.slug(),
        home,
        away,
        context,
    )
    .play();
    assert_eq!(result.id, id);
    let raw = result.details.unwrap();
    assert_eq!(raw.fixture, Some(context));
    assert_eq!(raw.left_team_players.team_id, 1);
    assert_eq!(raw.left_team_players.main, starters);
    assert!(starters.iter().all(|id| raw.player_stats.contains_key(id)));
    assert!(
        raw.left_team_players
            .substitutes_used
            .iter()
            .all(|id| raw.left_team_players.substitutes.contains(id))
    );
}

#[test]
fn a_fixture_plays_the_same_whichever_order_its_batch_is_in() {
    let _seed = RandomEngine::hold_seed_for_test(0x5EED_F1C7);
    let pool = MatchPlayEnginePool::new(2);

    // Built once: `PlayerBuilder` draws each man's traits, so two calls to
    // `squad` are two different teams.
    let (one, two) = (first(0), second(1));
    let forward = pool.play_squads_local(vec![one.clone(), two.clone()]);
    let backward = pool.play_squads_local(vec![two, one]);

    assert_eq!(played(&forward, 0), played(&backward, 0));
    assert_eq!(played(&forward, 1), played(&backward, 1));
}

#[test]
fn a_pinned_fixture_draws_its_own_stream() {
    let _seed = RandomEngine::hold_seed_for_test(0x5EED_F1C7);
    let seed = MatchEngineConfig::for_fixture(&fixture("seed-first"), false).seed;

    assert!(seed.is_some());
    assert_eq!(
        seed,
        MatchEngineConfig::for_fixture(&fixture("seed-first"), false).seed
    );
    assert_ne!(
        seed,
        MatchEngineConfig::for_fixture(&fixture("seed-second"), false).seed
    );
}

#[test]
fn an_unpinned_fixture_keeps_drawing_from_entropy() {
    let _unpinned = RandomEngine::hold_seed_for_test(0);
    assert_eq!(
        MatchEngineConfig::for_fixture(&fixture("seed-first"), false).seed,
        None
    );
}
