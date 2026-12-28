//! Small, deterministic finals. Exercise the same draw, result and transition
//! code as the world tick, without selecting players or invoking an engine.

use super::bracket::FinalsDraw;
use super::finals::FinalsCalendar;
use super::qualification::Qualification;
use super::*;
use crate::competitions::GlobalCompetitions;
use crate::competitions::rules::{NationalRules, PlayoffRoute, ProfileSource};
use crate::continent::Continent;
use rustc_hash::FxHashSet;

pub(super) fn finals(
    level: NationalTeamLevel,
    groups: u32,
    thirds: u32,
) -> NationalTeamCompetition {
    let senior = level == NationalTeamLevel::Senior;
    let date = |month, day| ScheduleDate {
        month,
        day,
        year_offset: 2,
    };
    let config = NationalCompetitionConfig {
        profile_version: 1,
        id: if senior { 1 } else { 9_001 },
        name: if senior { "World Cup" } else { "U21 EURO" }.to_owned(),
        short_name: if senior { "WC" } else { "U21" }.to_owned(),
        scope: if senior {
            CompetitionScope::Global
        } else {
            CompetitionScope::Continental
        },
        continent_id: (!senior).then_some(1),
        team_level: level,
        cycle_years: if senior { 4 } else { 2 },
        cycle_offset: if senior { 2 } else { 0 },
        qualifying: QualifyingConfig { zones: Vec::new() },
        tournament: TournamentConfig {
            total_teams: groups * 4,
            group_count: groups,
            teams_per_group: 4,
            advance_per_group: 2,
            best_third_placed: thirds,
        },
        schedule: ScheduleConfig {
            clear_days: 2,
            qualifying_dates: Vec::new(),
            tournament_group_dates: if senior {
                [14, 15, 16, 18, 19, 20, 22, 23, 24]
                    .map(|day| date(6, day))
                    .to_vec()
            } else {
                [11, 14, 17].map(|day| date(6, day)).to_vec()
            },
            tournament_knockout_dates: vec![
                date(6, 28),
                date(7, 2),
                date(7, 6),
                date(7, 10),
                date(7, 14),
            ],
        },
    };
    let mut edition = NationalTeamCompetition::new(config, 2026);
    edition.qualified_teams = (1..=groups * 4).collect();
    edition.phase = CompetitionPhase::GroupStage;
    edition
}

pub(super) fn play_groups(edition: &mut NationalTeamCompetition) {
    for group in 0..edition.tournament_groups.len() {
        for fixture in 0..edition.tournament_groups[group].fixtures.len() {
            let game = &edition.tournament_groups[group].fixtures[fixture];
            // The first team in each pot beats all later pots. The
            // third-place teams in earlier groups have better goal difference.
            let (home, away) = (game.home_country_id, game.away_country_id);
            let margin = if home.min(away) > edition.config.tournament.group_count * 2 {
                12 - group as u8
            } else {
                1
            };
            let (h, a) = if home < away {
                (margin, 0)
            } else {
                (0, margin)
            };
            edition.record_tournament_group_result(group, fixture, h, a);
        }
    }
    edition.advance_finals(&NationalBookings::default());
}

#[test]
fn u21_plays_complete_rounds_on_three_dates() {
    let mut edition = finals(NationalTeamLevel::Under21, 4, 0);
    edition.advance_finals(&NationalBookings::default());
    assert_eq!(edition.tournament_groups.len(), 4);
    for group in &edition.tournament_groups {
        let mut opponents = FxHashSet::default();
        for (index, day) in [11, 14, 17].into_iter().enumerate() {
            let date = NaiveDate::from_ymd_opt(2026, 6, day).unwrap();
            let mut sides = FxHashSet::default();
            for fixture in group.fixtures.iter().filter(|f| f.date == date) {
                assert_eq!(fixture.matchday, index as u8 + 1);
                let (h, a) = (fixture.home_country_id, fixture.away_country_id);
                assert!(sides.insert(h) && sides.insert(a));
                assert!(opponents.insert((h.min(a), h.max(a))));
            }
            assert_eq!(sides.len(), 4, "group {} on {date}", group.id);
        }
        assert_eq!(opponents.len(), 6);
    }
}

#[test]
fn senior_field_observes_recovery_between_games() {
    let mut edition = finals(NationalTeamLevel::Senior, 8, 0);
    edition.advance_finals(&NationalBookings::default());
    for &side in &edition.qualified_teams {
        let mut dates: Vec<_> = edition
            .unplayed_dates()
            .filter_map(|(id, date)| (id == side).then_some(date))
            .collect();
        dates.sort_unstable();
        assert_eq!(dates.len(), 3);
        assert!(
            dates
                .windows(2)
                .all(|pair| (pair[1] - pair[0]).num_days() >= 3),
            "side {side} on {dates:?}"
        );
    }
}

#[test]
fn u21_knockout_opens_at_quarter_finals() {
    let mut edition = finals(NationalTeamLevel::Under21, 4, 0);
    edition.advance_finals(&NationalBookings::default());
    play_groups(&mut edition);
    assert_eq!(edition.knockout[0].round, KnockoutRound::QuarterFinals);
    assert_eq!(edition.knockout[0].fixtures.len(), 4);
}

#[test]
fn twelve_groups_supply_the_round_of_32() {
    let mut edition = finals(NationalTeamLevel::Senior, 12, 8);
    edition.advance_finals(&NationalBookings::default());
    assert_eq!(edition.unplayed_dates().count(), 144);
    play_groups(&mut edition);
    let bracket = &edition.knockout[0];
    assert_eq!(bracket.round.as_i18n_key(), "round_of_32");
    let entrants: FxHashSet<u32> = bracket
        .fixtures
        .iter()
        .flat_map(|f| [f.home_country_id, f.away_country_id])
        .collect();
    assert_eq!(entrants, (1..=32).collect());
}

#[test]
fn a_short_calendar_never_publishes_partial_groups() {
    let mut edition = finals(NationalTeamLevel::Under21, 4, 0);
    edition.config.schedule.tournament_group_dates.pop();
    edition.advance_finals(&NationalBookings::default());
    assert!(edition.tournament_groups.is_empty());
    assert_eq!(edition.unplayed_dates().count(), 0);
    let problem = edition.draw_error.unwrap();
    assert!(problem.contains("U21 EURO") && problem.contains("2026-06-14"));
    assert!(problem.contains("[1, 5, 9, 13]"));
}

#[test]
fn bookings_are_observed_across_competitions_but_not_levels() {
    let mut existing = finals(NationalTeamLevel::Under21, 4, 0);
    existing.advance_finals(&NationalBookings::default());
    let competitions = [existing];
    let booked = FinalsCalendar::bookings(NationalTeamLevel::Under21, &[], &competitions);
    let mut second = finals(NationalTeamLevel::Under21, 4, 0);
    second.advance_finals(&booked);
    assert!(second.draw_error.is_some());
    assert_eq!(second.unplayed_dates().count(), 0);
    assert!(FinalsCalendar::bookings(NationalTeamLevel::Senior, &[], &competitions).is_empty());
}

#[test]
fn occupied_dates_can_shift_one_group_without_shortening_rest() {
    let mut edition = finals(NationalTeamLevel::Senior, 8, 0);
    edition.config.schedule.clear_days = 3;
    let mut booked = NationalBookings::default();
    booked
        .entry(1)
        .or_default()
        .insert(NaiveDate::from_ymd_opt(2026, 6, 11).unwrap());
    edition.advance_finals(&booked);
    let days = |group: &QualifyingGroup| {
        group
            .fixtures
            .iter()
            .map(|fixture| fixture.date.day())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        days(&edition.tournament_groups[0]),
        [15, 15, 19, 19, 23, 23]
    );
    assert_eq!(
        days(&edition.tournament_groups[1]),
        [14, 14, 18, 18, 22, 22]
    );
}

#[test]
fn knockout_waits_for_rest_and_rejects_an_unavailable_final() {
    let mut edition = finals(NationalTeamLevel::Under21, 4, 0);
    edition.config.schedule.tournament_knockout_dates = [18, 20, 23]
        .map(|day| ScheduleDate {
            month: 6,
            day,
            year_offset: 2,
        })
        .to_vec();
    edition.advance_finals(&NationalBookings::default());
    play_groups(&mut edition);
    assert_eq!(edition.knockout[0].fixtures[0].date.day(), 20);
    for (round, count) in [(0, 4), (1, 2)] {
        for game in 0..count {
            edition.record_knockout_result(round, game, 1, 0, None);
        }
        edition.advance_finals(&NationalBookings::default());
    }
    assert_eq!(edition.knockout.len(), 2);
    assert!(edition.draw_error.as_ref().unwrap().contains("2026-06-23"));
    assert!(edition.champion.is_none());
}

#[test]
fn all_world_cup_third_place_combinations_have_a_legal_route() {
    let mut edition = finals(NationalTeamLevel::Senior, 12, 8);
    edition.advance_finals(&NationalBookings::default());
    let mut combinations = 0;
    for mask in (0u16..1 << 12).filter(|mask| mask.count_ones() == 8) {
        for group in &mut edition.tournament_groups {
            group.standings[2].points = if mask & (1 << group.id) != 0 { 4 } else { 2 };
        }
        edition.tournament_groups.reverse();
        let field = FinalsDraw::entrants(&edition).unwrap();
        let mut routed = 0u16;
        assert_eq!(field.iter().collect::<FxHashSet<_>>().len(), 32);
        for pair in field.as_chunks::<2>().0.iter().filter(|p| p[1] > 24) {
            let eligible = match pair[0] {
                1 => "CEFHI",
                2 => "EFGIJ",
                4 => "BEFIJ",
                5 => "ABCDF",
                7 => "AEHIJ",
                9 => "CDFGH",
                11 => "DEIJL",
                12 => "EHIJK",
                id => panic!("unexpected group winner {id}"),
            };
            let index = pair[1] - 25;
            assert!(eligible.contains(char::from(b'A' + index as u8)));
            routed |= 1 << index;
        }
        assert_eq!(mask, routed);
        combinations += 1;
    }
    assert_eq!(combinations, 495);
}

#[test]
fn best_thirds_in_groups_a_to_h_follow_annexe_c_option_495() {
    let mut edition = finals(NationalTeamLevel::Senior, 12, 8);
    edition.advance_finals(&NationalBookings::default());
    play_groups(&mut edition);
    let ties: Vec<_> = edition.knockout[0]
        .fixtures
        .iter()
        .filter(|f| f.away_country_id > 24)
        .map(|f| (f.home_country_id, f.away_country_id))
        .collect();
    assert_eq!(
        ties,
        [
            (5, 27),
            (9, 30),
            (4, 26),
            (7, 25),
            (1, 32),
            (12, 29),
            (2, 31),
            (11, 28)
        ]
    );
}

#[test]
fn each_final_crowns_one_side_once_and_the_next_cycle_can_open() {
    for (level, groups, thirds, rounds) in [
        (NationalTeamLevel::Under21, 4, 0, 3),
        (NationalTeamLevel::Senior, 8, 0, 4),
        (NationalTeamLevel::Senior, 12, 8, 5),
        (NationalTeamLevel::Senior, 6, 4, 4),
    ] {
        let mut edition = finals(level, groups, thirds);
        edition.advance_finals(&NationalBookings::default());
        play_groups(&mut edition);
        for round in 0..rounds {
            let games = edition.knockout[round].fixtures.len();
            assert_eq!(games, 1 << (rounds - 1 - round));
            for game in 0..games {
                edition.record_knockout_result(round, game, 1, 0, None);
                edition.record_knockout_result(round, game, 0, 1, None);
            }
            edition.advance_finals(&NationalBookings::default());
        }
        assert_eq!(edition.phase, CompetitionPhase::Completed);
        let champion = edition.knockout[rounds - 1].fixtures[0].home_country_id;
        edition.advance_finals(&NationalBookings::default());
        assert_eq!(edition.champion, Some(champion));
        assert_eq!(edition.knockout.len(), rounds);
        let mut next = finals(level, groups, thirds);
        next.cycle_year += edition.config.cycle_years as u16;
        next.advance_finals(&FinalsCalendar::bookings(level, &[], &[edition]));
        assert!(next.champion.is_none());
        assert_eq!(next.tournament_groups.len(), groups as usize);
        assert!(
            next.unplayed_dates()
                .all(|(_, d)| d.year() == i32::from(next.cycle_year))
        );
    }
}

// The first two windows suffice for the two-team qualifiers in these
// fixtures. March is reserved for the association and global play-offs.
fn qualifying(groups: u32, places: u32) -> (NationalCompetitionConfig, QualifyingZoneConfig) {
    let mut config = finals(NationalTeamLevel::Senior, 8, 0).config;
    config.schedule.qualifying_dates = [
        (9, 6, 0),
        (9, 9, 0),
        (10, 11, 0),
        (10, 14, 0),
        (11, 15, 0),
        (11, 18, 0),
        (3, 22, 1),
        (3, 25, 1),
    ]
    .map(|(month, day, year_offset)| ScheduleDate {
        month,
        day,
        year_offset,
    })
    .to_vec();
    let zone = QualifyingZoneConfig {
        continent_id: 0,
        spots: places,
        max_groups: groups,
        teams_per_group_target: 2,
        qualifiers_per_group: vec![QualifyingPosition::Winner],
        best_runners_up: 0,
        best_third_placed: 0,
    };
    (config, zone)
}

fn play_qualifiers(edition: &mut NationalTeamCompetition) {
    for index in 0..edition.qualifying_groups.len() {
        for game in 0..edition.qualifying_groups[index].fixtures.len() {
            let f = &edition.qualifying_groups[index].fixtures[game];
            let h = u8::from(f.home_country_id < f.away_country_id);
            edition.record_qualifying_result(index, game, h, 1 - h);
        }
    }
}

#[test]
fn ten_winners_play_for_five_places_independent_of_group_storage() {
    let (config, zone) = qualifying(10, 5);
    let mut edition = NationalTeamCompetition::new(config, 2026);
    edition.draw_qualifying_groups(
        &(1..=20).collect::<Vec<_>>(),
        2024,
        &zone,
        &NationalBookings::default(),
    );
    play_qualifiers(&mut edition);
    let mut reversed = edition.clone();
    reversed.qualifying_groups.reverse();
    for cycle in [&mut edition, &mut reversed] {
        cycle.check_qualifying_complete(&zone);
        assert!(cycle.qualified_teams.is_empty());
        assert_eq!(cycle.phase, CompetitionPhase::QualifyingPlayoff);
        let ties = &cycle.qualifying_playoffs[0];
        let winners: Vec<_> = ties.iter().map(|f| f.away_country_id).collect();
        assert_eq!(ties.len(), 5);
        assert_eq!(
            ties.iter()
                .flat_map(|f| [f.home_country_id, f.away_country_id])
                .collect::<FxHashSet<_>>(),
            (1..=10).collect()
        );
        for game in 0..5 {
            cycle.record_playoff(0, game, 0, 1, None);
        }
        cycle.check_qualifying_complete(&zone);
        assert_eq!(cycle.phase, CompetitionPhase::Completed);
        assert_eq!(cycle.qualified_teams, winners);
    }
    assert_eq!(edition.qualified_teams, reversed.qualified_teams);
}

#[test]
fn unequal_groups_compare_runners_up_against_the_same_number_of_opponents() {
    let (config, mut zone) = qualifying(2, 3);
    zone.best_runners_up = 1;
    let mut edition = NationalTeamCompetition::new(config, 2026);
    edition.draw_qualifying_groups(
        &(1..=7).collect::<Vec<_>>(),
        2024,
        &zone,
        &NationalBookings::default(),
    );
    for index in 0..2 {
        for game in 0..edition.qualifying_groups[index].fixtures.len() {
            let f = &edition.qualifying_groups[index].fixtures[game];
            let (h, a) = (f.home_country_id, f.away_country_id);
            let margin = match (h.min(a), h.max(a)) {
                (3, 7) => 9,
                (4, 6) => 2,
                _ => 1,
            };
            let (home, away) = if h < a { (margin, 0) } else { (0, margin) };
            edition.record_qualifying_result(index, game, home, away);
        }
    }
    edition.check_qualifying_complete(&zone);
    assert!(edition.qualified_teams.contains(&4));
    assert!(!edition.qualified_teams.contains(&3));
}

#[test]
fn no_open_draw_when_the_zone_cannot_supply_all_places() {
    let (config, zone) = qualifying(2, 4);
    let mut edition = NationalTeamCompetition::new(config, 2026);
    edition.draw_qualifying_groups(
        &(1..=8).collect::<Vec<_>>(),
        2024,
        &zone,
        &NationalBookings::default(),
    );
    assert!(edition.qualifying_groups.is_empty());
    assert!(
        edition
            .draw_error
            .unwrap()
            .contains("2 routes for 4 places")
    );
}

#[test]
fn hosts_play_at_home_and_visitors_stay_neutral() {
    let mut finals = finals(NationalTeamLevel::Senior, 8, 0);
    finals.hosts = vec![25, 2];
    let mut global = GlobalCompetitions::new(Vec::new());
    global.tournaments.push(finals);
    global.check_phase_transitions(&[]);
    let games = global.get_todays_matches(NaiveDate::from_ymd_opt(2026, 6, 14).unwrap());
    assert_eq!(games.len(), 16);
    assert_eq!(games.iter().filter(|f| f.home_entitled).count(), 2);
    for game in games {
        assert_eq!(game.home_entitled, [2, 25].contains(&game.home_country_id));
        assert!(![2, 25].contains(&game.away_country_id));
    }
}

#[test]
fn global_assembly_rejects_missing_excess_and_stale_entries_then_recovers_once() {
    let (mut config, zone) = qualifying(32, 32);
    config.qualifying.zones.push(zone);
    let mut global = GlobalCompetitions::new(vec![config.clone()]);
    let mut rules = FootballRules::default();
    for id in 1..=33 {
        rules.affiliations.insert(id, 0);
    }
    let mut zone = Continent::new(0, String::new(), Vec::new(), Vec::new());
    let mut feeder = NationalTeamCompetition::new(config, 2026);
    feeder.qualification.association = Some(0);
    feeder.phase = CompetitionPhase::Completed;
    feeder.qualified_teams = (1..=28).collect();
    let mut stale = feeder.clone();
    stale.cycle_year = 2022;
    stale.qualified_teams = (29..=32).collect();
    zone.national_team_competitions.competitions = vec![feeder, stale];
    let mut zones = [zone];
    let date = |day| NaiveDate::from_ymd_opt(2026, 6, day).unwrap();
    global.check_tournament_assembly(date(1), &zones, &rules);
    assert!(global.tournaments.is_empty());
    assert!(
        global
            .blocked
            .values()
            .next()
            .unwrap()
            .contains("4 missing")
    );
    zones[0].national_team_competitions.competitions[0]
        .qualified_teams
        .extend(29..=33);
    global.check_tournament_assembly(date(2), &zones, &rules);
    assert!(global.tournaments.is_empty());
    assert!(global.blocked.values().next().unwrap().contains("1 excess"));
    zones[0].national_team_competitions.competitions[0]
        .qualified_teams
        .pop();
    for day in [3, 3, 4] {
        global.check_tournament_assembly(date(day), &zones, &rules);
    }
    assert!(global.blocked.is_empty());
    assert_eq!(global.tournaments.len(), 1);
    assert_eq!(global.tournaments[0].unplayed_dates().count(), 96);
}

#[test]
fn world_allocations_charge_hosts_to_their_zone_and_play_the_remaining_places() {
    for (groups, year, direct, extra, hosts) in [
        (
            12,
            2026,
            [9, 16, 6, 6, 8, 1],
            [1, 0, 2, 1, 1, 1],
            vec![201, 202, 203],
        ),
        (8, 2022, [5, 13, 3, 4, 4, 1], [0, 0, 1, 1, 1, 1], vec![401]),
    ] {
        let (mut config, base_zone) = qualifying(1, 1);
        config.tournament = finals(
            NationalTeamLevel::Senior,
            groups,
            if groups == 12 { 8 } else { 0 },
        )
        .config
        .tournament;
        config.qualifying.zones = direct
            .iter()
            .enumerate()
            .map(|(i, &spots)| QualifyingZoneConfig {
                continent_id: i as u32,
                spots,
                max_groups: spots,
                ..base_zone.clone()
            })
            .collect();
        let profile = NationalRules {
            config: config.clone(),
            from_year: 1,
            source: ProfileSource::Database,
            guests: Vec::new(),
            hosts_by_year: [(year, hosts.clone())].into_iter().collect(),
            playoff_places: 2,
            intercontinental: extra
                .iter()
                .enumerate()
                .filter(|(_, count)| **count > 0)
                .map(|(i, &entrants)| PlayoffRoute {
                    confederation: i as u32,
                    entrants,
                })
                .collect(),
        };
        let mut rules = FootballRules {
            national_profiles: vec![profile],
            ..FootballRules::default()
        };
        let mut continents = Vec::new();
        for (index, &places) in direct.iter().enumerate() {
            let id = index as u32;
            let ids: Vec<_> = (1..=2 * places
                + hosts.iter().filter(|&&host| host / 100 == id).count() as u32)
                .map(|local| id * 100 + local)
                .collect();
            for &country in &ids {
                rules.affiliations.insert(country, id);
            }
            let mut zone = Continent::new(id, String::new(), Vec::new(), vec![config.clone()]);
            let comps = &mut zone.national_team_competitions;
            comps.check_new_cycles(
                NaiveDate::from_ymd_opt(i32::from(year) - 2, 9, 1).unwrap(),
                &ids,
                id,
                &rules,
            );
            play_qualifiers(&mut comps.competitions[0]);
            comps.check_qualifying(id);
            if comps.competitions[0].phase == CompetitionPhase::QualifyingPlayoff {
                for game in 0..comps.competitions[0].qualifying_playoffs[0].len() {
                    comps.competitions[0].record_playoff(0, game, 1, 0, None);
                }
                comps.check_qualifying(id);
            }
            assert_eq!(comps.competitions[0].qualified_teams.len(), places as usize);
            continents.push(zone);
        }
        let mut globals = GlobalCompetitions::new(vec![config.clone()]);
        let dates =
            Qualification::playoff_dates(&config, year, extra.iter().sum::<u32>() as usize, 2);
        for date in dates {
            globals.check_tournament_assembly(date, &continents, &rules);
            let ties = globals.get_todays_matches(date);
            assert_eq!(ties.len(), 2);
            for f in ties {
                globals.record_result(&f, 0, 1, None);
            }
            globals.check_phase_transitions(&continents);
        }
        assert!(globals.tournaments.is_empty());
        let playoff = &globals.feeder_playoffs[0];
        assert_eq!(playoff.qualified_teams.len(), 2);
        let winners = playoff.qualified_teams.clone();
        let opening = NaiveDate::from_ymd_opt(i32::from(year), 6, 1).unwrap();
        globals.check_tournament_assembly(opening, &continents, &rules);
        assert!(globals.blocked.is_empty(), "{:?}", globals.blocked);
        let field = &globals.tournaments[0].qualified_teams;
        assert_eq!(field.len(), groups as usize * 4);
        assert_eq!(field.iter().collect::<FxHashSet<_>>().len(), field.len());
        assert!(hosts.iter().chain(&winners).all(|id| field.contains(id)));
    }
}
