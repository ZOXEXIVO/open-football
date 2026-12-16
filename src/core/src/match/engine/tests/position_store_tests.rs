//! The position store and the proximity grid find players by id through
//! open-addressed tables, and the hash reads only an id's low bits: ids
//! that agree modulo the table size share a home slot and queue behind
//! each other.

use super::goal_celebration_tests::squad;
use crate::PlayerPositionType;
use crate::r#match::{GameTickContext, MatchField, MatchPlayerCollection, PlayerSide, SpatialGrid};
use nalgebra::Vector3;

/// Twenty-two ids on one home slot — a probe run as long as the roster.
/// Lookups that gave up after eight probes lost everybody past the
/// eighth, and a real 36-man store (bench included) had one such man in
/// roughly one match in six.
#[test]
fn every_player_is_found_when_ids_share_a_slot() {
    let mut home = squad(1, 0);
    let mut away = squad(2, 0);
    for (k, player) in home
        .main_squad
        .iter_mut()
        .chain(away.main_squad.iter_mut())
        .enumerate()
    {
        player.id = 64 * (k as u32 + 1);
    }
    let players = MatchPlayerCollection::from_squads(&home, &away);
    let field = MatchField::new(840, 545, home, away);
    let tick = GameTickContext::new(&field, &players);

    for player in &field.players {
        let chase = tick
            .chase
            .rows()
            .iter()
            .find(|r| r.id == player.id)
            .unwrap();
        assert_eq!(tick.chase.cost_of(player.id), Some(chase.cost));
        assert_eq!(tick.chase.may_go(player.id), chase.eligible);
        assert_eq!(
            tick.roster.get(player.id).unwrap().position,
            player.position
        );
        assert_eq!(
            tick.positions.players.position(player.id),
            player.position,
            "position store lost player {}",
            player.id
        );
        assert_eq!(
            tick.grid.position_of(player.id),
            player.position,
            "grid lost player {}",
            player.id
        );
    }
}

#[test]
fn back_line_tracks_both_sides_and_refreshes_when_only_positions_change() {
    let home = squad(1, 100);
    let away = squad(2, 200);
    let mut players = MatchPlayerCollection::from_squads(&home, &away);
    let mut field = MatchField::new(840, 545, home, away);
    for p in &mut field.players {
        p.position.x = match p.id {
            101 => 100.0,
            102 => 200.0,
            103 => 504.0,
            104 => 700.0,
            _ => 620.0,
        };
    }
    let mut tick = GameTickContext::new(&field, &players);
    let line = |tick: &GameTickContext| tick.roster.back_line_x(1, PlayerSide::Left, 840);
    assert_eq!(line(&tick), Some(268.0));
    assert_eq!(
        tick.roster.back_line_x(2, PlayerSide::Right, 840),
        Some(620.0)
    );
    assert_eq!(
        tick.roster.back_line_x(1, PlayerSide::Left, 800),
        Some(150.0)
    );
    assert_eq!(line(&tick), Some(268.0));
    field.get_player_mut(101).unwrap().position.x = 130.0;
    tick.update(&field, &players);
    assert_eq!(line(&tick), Some(278.0));
    for p in &mut players.entries {
        if p.team_id == 1 && p.position.is_defender() {
            p.position = PlayerPositionType::DefensiveMidfielder;
        }
    }
    tick.update(&field, &players);
    assert_eq!(line(&tick), None);
}

#[test]
fn combined_neighbour_queries_match_separate_searches_after_grid_updates() {
    let mut field = MatchField::new(840, 545, squad(1, 100), squad(2, 200));
    let mut grid = SpatialGrid::new();
    for (i, p) in field.players.iter_mut().enumerate() {
        p.position = match p.id {
            100 => Vector3::zeros(),
            101 => Vector3::new(1.0, 0.0, 0.0),
            102 => Vector3::new(0.0, 40.0, 0.0),
            200 => Vector3::new(32.0, 0.0, 0.0),
            // These have d² just above 25, on opposite sides of the
            // rounding boundary for sqrt(d²) == 5.
            201 => Vector3::new(5.0, 0.0014, 0.0),
            202 => Vector3::new(5.0, 0.002, 0.0),
            203 => Vector3::new(0.0, 10.0, 0.0),
            _ => Vector3::new(200.0 + i as f32, 215.0, 0.0),
        };
    }
    for step in 0..5 {
        match step {
            1 => field.get_player_mut(200).unwrap().position.x = 32.0f32.next_up(),
            2 => field.players.reverse(),
            3 => field.get_player_mut(101).unwrap().position.x = 208.0,
            4 => field.players.truncate(16),
            _ => {}
        }
        grid.update(&field);
        if step == 0 {
            assert_eq!(grid.pressure_counts(100), (1, 3));
        }
        for p in &field.players {
            let (team, opponents) = grid.separation_neighbours(p, 40.0, 32.0);
            assert!(
                team.map(|(q, d)| (q.id, d))
                    .eq(grid.teammates(p.id, 1.0, 40.0))
            );
            assert!(
                opponents
                    .map(|(q, d)| (q.id, d))
                    .eq(grid.opponents(p.id, 32.0))
            );
            let expected = grid
                .opponents(p.id, 10.0)
                .fold((0, 0), |(near, total), (_, d)| {
                    (near + u32::from(d <= 5.0), total + 1)
                });
            assert_eq!(grid.pressure_counts(p.id), expected);
            let mates = grid.teammates(p.id, 0.0, 50.0).count() as u32;
            let (total, close) = grid
                .opponents(p.id, 60.0)
                .fold((0, 0), |(total, close), (_, d)| {
                    (total + 1, close + u32::from(d <= 30.0))
                });
            assert_eq!(grid.congestion_counts(p.id), (mates, total, close));
        }
    }
    assert_eq!(grid.pressure_counts(999), (0, 0));
    assert_eq!(grid.congestion_counts(999), (0, 0, 0));
}

#[test]
fn congestion_observes_rounded_and_inclusive_radii() {
    let mut field = MatchField::new(840, 545, squad(1, 100), squad(2, 200));
    field.players.retain(|p| matches!(p.id, 100 | 101 | 200));
    let mut grid = SpatialGrid::new();
    field.get_player_mut(100).unwrap().position = Vector3::zeros();
    for radius in [0.0_f32, 30.0, 50.0, 60.0] {
        for x in [radius.next_down(), radius, radius.next_up()] {
            for y in [0.0, 0.002, 0.0056, 0.008] {
                let position = Vector3::new(x, y, 0.0);
                field.get_player_mut(101).unwrap().position = position;
                field.get_player_mut(200).unwrap().position = position;
                grid.update(&field);
                let d = x * x + y * y;
                assert_eq!(
                    grid.congestion_counts(100),
                    (
                        u32::from(d <= 2500.0),
                        u32::from(d <= 3600.0),
                        u32::from(d.sqrt() <= 30.0)
                    )
                );
            }
        }
    }
}

#[test]
fn roster_tracks_reordered_entries_and_a_replacement_at_the_same_length() {
    let home = squad(1, 100);
    let away = squad(2, 200);
    let mut players = MatchPlayerCollection::from_squads(&home, &away);
    let field = MatchField::new(840, 545, home, away);
    let mut tick = GameTickContext::new(&field, &players);
    players.entries.reverse();
    tick.update(&field, &players);
    for p in &field.players {
        assert_eq!(tick.roster.get(p.id).unwrap().position, p.position);
    }
    let former = players.entries[0].id;
    players.entries[0].id = 999;
    players.entries[0].team_id = 1;
    tick.update(&field, &players);
    assert!(tick.roster.get(former).is_none());
    assert_eq!(tick.roster.iter_team(1).next().unwrap().id, 999);
    assert_eq!(
        tick.roster.get(999).unwrap().position,
        tick.positions.players.position(999)
    );
}

#[test]
fn proximity_filters_in_cell_order_at_both_distance_bounds() {
    let mut field = MatchField::new(840, 545, squad(1, 100), squad(2, 200));
    let mut grid = SpatialGrid::new();
    let center = Vector3::new(200.0, 200.0, 0.0);
    for p in &mut field.players {
        p.position = match p.id {
            100 => center,
            101 => Vector3::new(230.0, 240.0, 0.0),
            102 => Vector3::new(197.0, 196.0, 0.0),
            103 => Vector3::new(203.0, 204.0, 0.0),
            104 => Vector3::new(200.0, 204.0, 0.0),
            200 => Vector3::new(200.0, 250.0, 0.0),
            _ => Vector3::new(701.0, 402.0, 0.0),
        };
    }
    grid.update(&field);
    assert_eq!(
        grid.teammates(100, 5.0, 50.0).collect::<Vec<_>>(),
        [(102, 5.0), (101, 50.0), (103, 5.0)]
    );
    assert_eq!(grid.opponents(100, 50.0).collect::<Vec<_>>(), [(200, 50.0)]);
    assert!(grid.teammates(999, 0.0, 1000.0).next().is_none());
    // Same cell, just beyond the radius. The cached order stays valid.
    field
        .players
        .iter_mut()
        .find(|p| p.id == 200)
        .unwrap()
        .position
        .y = 250.0f32.next_up();
    grid.update(&field);
    assert!(grid.opponents(100, 50.0).next().is_none());
    // A crowded cell keeps only its first eight entries query-visible.
    assert_eq!(grid.opponents(100, 1000.0).count(), 3);
    assert!(grid.player_at(210).is_some());
}
