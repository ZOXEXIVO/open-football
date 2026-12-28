//! The shapes a free kick, a penalty and a throw-in are set up in.

#![cfg(test)]

use super::goal_celebration_tests::squad;
use crate::r#match::engine::ball::ball::PassOriginRestart;
use crate::r#match::engine::engine::FootballEngine;
use crate::r#match::engine::officiating::restart_shape::{RestartShape, RestartStation};
use crate::r#match::engine::player::events::players::{FoulSeverity, PlayerEventDispatcher};
use crate::r#match::engine::result::Score;
use crate::r#match::events::EventCollection;
use crate::r#match::{
    GameTickContext, MatchContext, MatchField, MatchPlayerCollection, PlayerSide,
    ResultMatchPositionData,
};
use nalgebra::Vector3;

const W: f32 = 840.0;
const H: f32 = 545.0;

fn pitch() -> (MatchField, MatchContext) {
    let home = squad(1, 100);
    let away = squad(2, 200);
    let players = MatchPlayerCollection::from_squads(&home, &away);
    let field = MatchField::new(840, 545, home, away);
    let context = MatchContext::new(&field, players, Score::new(1, 2), false, false);
    (field, context)
}

fn left_outfielder(field: &MatchField) -> u32 {
    field
        .players
        .iter()
        .find(|p| {
            p.side == Some(PlayerSide::Left)
                && !p.tactical_position.current_position.is_goalkeeper()
        })
        .map(|p| p.id)
        .unwrap()
}

#[test]
fn pressure_respects_the_spot_until_the_free_kick_or_throw_is_taken() {
    for (throw, distance) in [(false, RestartShape::RETREAT), (true, 16.0)] {
        let (mut field, context) = pitch();
        let taker = left_outfielder(&field);
        let y = if throw { 0.0 } else { 181.4 };
        field.ball.position = Vector3::new(213.5, if throw { 7.9 } else { y }, 0.);
        field.ball.kickoff_taker = None;
        let mut tick = GameTickContext::new(&field, &context.players);
        tick.ball.pass_origin_restart = PassOriginRestart::IndirectFreeKick;
        tick.ball.set_piece_kicker = (!throw).then_some(taker);
        tick.ball.throw_taker = throw.then_some(taker);
        tick.ball.held_in_hands = throw;
        let rival = field
            .players
            .iter_mut()
            .find(|p| p.side == Some(PlayerSide::Right))
            .unwrap();
        rival.position = Vector3::new(213.5 + distance + 0.2, y, 0.);
        rival.velocity = Vector3::new(-0.4, 0.1, 0.);
        RestartShape::hold_opponent(rival, &context, &tick);
        assert!((rival.velocity.x + 0.1).abs() < 0.001);
        assert_eq!(rival.velocity.y, 0.1);
        tick.ball.held_in_hands = false;
        tick.ball.set_piece_kicker = None;
        rival.velocity.x = -0.4;
        RestartShape::hold_opponent(rival, &context, &tick);
        assert_eq!(rival.velocity.x, -0.4);
    }
}

/// Everybody on the Right side crowded round a spot.
fn crowd_round(field: &mut MatchField, spot: Vector3<f32>) {
    for (i, p) in field
        .players
        .iter_mut()
        .filter(|p| {
            p.side == Some(PlayerSide::Right)
                && !p.tactical_position.current_position.is_goalkeeper()
        })
        .enumerate()
    {
        p.position = spot + Vector3::new(10.0 + i as f32 * 3.0, (i as f32 - 5.0) * 4.0, 0.0);
    }
}

fn station_of(stations: &[RestartStation], id: u32) -> Option<Vector3<f32>> {
    stations
        .iter()
        .find(|s| s.player_id == id)
        .map(|s| s.position)
}

#[test]
fn a_free_kick_in_range_gets_a_wall_and_everyone_else_steps_back() {
    let (mut field, _) = pitch();
    let taker = left_outfielder(&field);
    // 22 m out, central, attacking the right-hand goal.
    let spot = Vector3::new(W - 176.0, H * 0.5, 0.0);
    crowd_round(&mut field, spot);

    let stations = RestartShape::plan(
        PassOriginRestart::DirectFreeKick,
        &field.players,
        taker,
        spot,
        W,
        H,
    );

    let goal = Vector3::new(W, H * 0.5, 0.0);
    let dir = (goal - spot).normalize();
    let on_the_line = stations
        .iter()
        .filter(|s| {
            let rel = s.position - spot;
            let along = rel.dot(&dir);
            let across = (rel - dir * along).norm();
            (70.0..=90.0).contains(&along) && across <= 20.0
        })
        .count();
    assert!(on_the_line >= 3, "a wall of {on_the_line}");

    for p in field
        .players
        .iter()
        .filter(|p| p.side == Some(PlayerSide::Right))
    {
        let at = station_of(&stations, p.id).unwrap_or(p.position);
        assert!(
            (at - spot).norm() >= RestartShape::RETREAT,
            "{} is {:.1}u from the ball",
            p.id,
            (at - spot).norm()
        );
    }
}

#[test]
fn retreat_near_a_byline_is_reachable_without_encroaching() {
    let (mut field, _) = pitch();
    let taker = left_outfielder(&field);
    for (x, y, dx, dy) in [
        (815.3, 434.9, 24.7, 22.8),
        (24.7, 110.1, -24.7, -22.8),
        (815.2, 498.8, 24.8, 46.2),
        (24.8, 46.2, -24.8, -46.2),
    ] {
        let spot = Vector3::new(x, y, 0.0);
        let man = field
            .players
            .iter_mut()
            .find(|p| {
                p.side == Some(PlayerSide::Right)
                    && !p.tactical_position.current_position.is_goalkeeper()
            })
            .unwrap();
        let id = man.id;
        man.position = spot + Vector3::new(dx, dy, 0.0);
        let stations = RestartShape::restraint(
            PassOriginRestart::DirectFreeKick,
            &field.players,
            taker,
            spot,
            W,
            H,
        );
        let at = station_of(&stations, id).unwrap();
        assert!(at.x > 0.0 && at.x < W && at.y > 0.0 && at.y < H, "{at:?}");
        assert!((at - spot).norm() >= RestartShape::RETREAT);
    }
}

#[test]
fn a_penalty_empties_the_area_and_the_arc() {
    let (mut field, _) = pitch();
    let taker = left_outfielder(&field);
    let spot = Vector3::new(W - 88.0, H * 0.5, 0.0);
    crowd_round(&mut field, Vector3::new(W - 60.0, H * 0.5, 0.0));
    for p in field
        .players
        .iter_mut()
        .filter(|p| p.side == Some(PlayerSide::Left))
    {
        if p.id != taker && !p.tactical_position.current_position.is_goalkeeper() {
            p.position = Vector3::new(W - 100.0, H * 0.5 + 30.0, 0.0);
        }
    }

    let stations = RestartShape::plan(
        PassOriginRestart::Penalty,
        &field.players,
        taker,
        spot,
        W,
        H,
    );

    for (i, a) in stations.iter().enumerate() {
        for b in &stations[i + 1..] {
            assert!((a.position - b.position).norm() >= RestartShape::WALL_SPACING - 0.1);
        }
    }
    for p in field.players.iter() {
        let defending_keeper = p.side == Some(PlayerSide::Right)
            && p.tactical_position.current_position.is_goalkeeper();
        if p.id == taker || defending_keeper {
            continue;
        }
        let at = station_of(&stations, p.id).unwrap_or(p.position);
        let in_area = at.x > W - 132.0 && (at.y - H * 0.5).abs() < 161.3;
        assert!(!in_area, "{} still in the area at {at:?}", p.id);
        assert!(
            (at - spot).norm() >= RestartShape::RETREAT,
            "{} inside the arc",
            p.id
        );
    }
}

#[test]
fn a_throw_in_gets_two_short_options() {
    let (field, _) = pitch();
    let taker = left_outfielder(&field);
    let spot = Vector3::new(500.0, 0.0, 0.0);

    let stations = RestartShape::plan(
        PassOriginRestart::ThrowIn,
        &field.players,
        taker,
        spot,
        W,
        H,
    );

    assert_eq!(stations.len(), 2);
    for s in &stations {
        assert!(
            (s.position - spot).norm() < 160.0,
            "{:?} is no short option",
            s.position
        );
        assert!(s.position.y > 0.0, "an option inside the pitch");
    }
}

#[test]
fn a_throw_uses_the_touchline_mark_during_fetch_and_while_held() {
    for (line, inside) in [(0.0, 1.0), (H, -1.0)] {
        let (mut field, _) = pitch();
        let taker = left_outfielder(&field);
        let point = Vector3::new(380.0, line, 0.0);
        let at = |distance: f32| point + Vector3::y() * inside * distance;
        let mark = at(2.0);
        let origin = PassOriginRestart::ThrowIn;
        field.get_player_mut(210).unwrap().position = at(2.0);
        field.get_player_mut(209).unwrap().position = at(34.0);
        let stations = RestartShape::restraint(origin, &field.players, taker, mark, W, H);
        let back = station_of(&stations, 210).expect("a station for the encroaching opponent");
        assert!(station_of(&stations, 209).is_none());
        assert!((back - point).norm() >= 16.0 && back.y > 0.0 && back.y < H);
        let ready = |field: &MatchField| {
            RestartShape::formed(
                origin,
                &field.players,
                field.get_player(taker).unwrap(),
                mark,
                0.0,
                H,
            )
        };
        assert!(!ready(&field));
        field.get_player_mut(210).unwrap().position = at(16.1);
        assert!(ready(&field), "measure from the touchline");
        field.ball.throw_in_spot = mark;
        field.ball.throw_in_taker = Some(taker);
        field.ball.held_in_hands = true;
        field.ball.position = at(7.0);
        assert_eq!(field.ball.untaken_set_piece(), Some((origin, taker, mark)));
        field.ball.held_in_hands = false;
        assert!(field.ball.untaken_set_piece().is_none());
    }
}

#[test]
fn a_late_retreat_keeps_clear_of_an_existing_wall_slot() {
    let (mut field, _) = pitch();
    let spot = Vector3::new(520.0, 270.0, 0.0);
    let slot = spot + Vector3::x() * RestartShape::WALL_DISTANCE;
    field.get_player_mut(202).unwrap().set_piece_station = Some(slot);
    let next = RestartShape::vacant_station(&field.players, slot, spot, W, H);
    assert!((next - slot).norm() >= RestartShape::WALL_SPACING);
    assert!((next - spot).norm() >= RestartShape::RETREAT);
}

#[test]
fn a_wall_pair_starting_on_top_of_each_other_settles_shoulder_to_shoulder() {
    let (mut field, context) = pitch();
    let taker = left_outfielder(&field);
    let spot = Vector3::new(W - 176.0, H * 0.5, 0.0);
    let middle = spot + Vector3::x() * RestartShape::WALL_DISTANCE;
    field.ball.position = spot;
    field.ball.kickoff_taker = None;
    field.ball.current_owner = Some(taker);
    field.ball.set_piece_kicker = Some(taker);
    let origin = PassOriginRestart::DirectFreeKick;
    field.ball.pass_origin_restart = origin;
    for (id, sign) in [(202, 1.0), (204, -1.0)] {
        let player = field.get_player_mut(id).unwrap();
        player.position = middle;
        player.velocity = Vector3::zeros();
        player.set_piece_station = Some(middle + Vector3::y() * sign * 2.5);
    }
    assert!(!RestartShape::formed(
        origin,
        &field.players,
        field.get_player(taker).unwrap(),
        spot,
        W,
        H
    ));
    let mut tick = GameTickContext::new(&field, &context.players);
    let mut events = EventCollection::new();
    for _ in 0..160 {
        tick.update(&field, &context.players);
        for id in [202, 204] {
            let i = field.players.iter().position(|p| p.id == id).unwrap();
            let player = &mut field.players[i];
            player.update(i, &context, &tick, &mut events);
            player.move_to();
        }
    }
    let a = field.get_player(202).unwrap();
    let b = field.get_player(204).unwrap();
    for p in [a, b] {
        assert!((p.position - p.set_piece_station.unwrap()).norm() <= 0.21);
    }
    assert!((a.position - b.position).norm() > 4.5);
}

#[test]
fn stations_are_kept_while_the_free_kick_waits() {
    let (mut field, mut context) = pitch();
    let fouler = field
        .players
        .iter()
        .find(|p| {
            p.side == Some(PlayerSide::Right)
                && !p.tactical_position.current_position.is_goalkeeper()
        })
        .map(|p| p.id)
        .unwrap();
    let spot = Vector3::new(W - 176.0, H * 0.5, 0.0);
    crowd_round(&mut field, spot);
    field.ball.position = spot;

    PlayerEventDispatcher::award_restart_for_foul(
        fouler,
        FoulSeverity::Normal,
        spot,
        &mut field,
        &mut context,
    );
    let mut match_data = ResultMatchPositionData::empty();
    let mut tick_context = GameTickContext::new(&field, &context.players);
    FootballEngine::<840, 545>::game_tick(
        &mut field,
        &mut context,
        &mut match_data,
        &mut tick_context,
    );

    let held = field
        .players
        .iter()
        .filter(|p| p.set_piece_station.is_some())
        .count();
    assert!(held >= 3, "{held} players have a station");
    assert!(
        field.ball.awaiting_restart.is_some(),
        "the taker is still walking to it"
    );
    // Another tick of waiting does not clear them.
    context.increment_time();
    FootballEngine::<840, 545>::game_tick(
        &mut field,
        &mut context,
        &mut match_data,
        &mut tick_context,
    );
    assert_eq!(
        field
            .players
            .iter()
            .filter(|p| p.set_piece_station.is_some())
            .count(),
        held
    );
}
