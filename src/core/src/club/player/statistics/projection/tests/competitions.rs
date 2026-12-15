use super::super::context::HistoryContext;
use super::*;
use crate::club::player::statistics::youth::tests::YouthRun;
use crate::{PlayerPositionType, TeamType};
use std::sync::Arc;

#[test]
fn history_breakdown_for_loan_spell_with_recorded_youth_starts() {
    let parent = active_home("juventus", "serie-a", 2026, 1).team_info();
    let borrower = active_loan("spartak", "premier-league", 2026, 2).team_info();
    let youth = active_loan("spartak-u19", "premier-league-u19", 2026, 2).team_info();
    let mut history = PlayerStatisticsHistory::new();
    history.seed_initial_team(&parent, d(2026, 8, 1), false);
    history.record_loan(stats(0, 0), &parent, &borrower, 0.0, d(2026, 8, 1));
    let mut context = HistoryContext::recorded(&history);
    context.add_test_team(borrower, "spartak", TeamType::Main);
    context.add_test_team(youth.clone(), "spartak", TeamType::U19);
    context.current = Some("spartak".into());
    context.active_loan = true;

    let mut friendly = stats(2, 0);
    for (day, fixture) in [
        (7, "2026-08-07_99100014_99100004"),
        (21, "2026-08-21_99100004_99100010"),
    ] {
        let date = d(2026, 8, day);
        let mut game = YouthRun::game(date, 1);
        let c = Arc::make_mut(&mut game.context);
        c.fixture_id = Some(fixture.into());
        c.date = Some(date);
        c.season = 2026;
        c.side = youth.clone();
        c.competition_slug.clone_from(&youth.league_slug);
        game.position = Some(PlayerPositionType::Goalkeeper);
        game.performance = None;
        friendly.add_appearance_evidence(game);
    }
    let empty = PlayerStatistics::default();
    let live = PlayerLiveStatsInput {
        friendly: &friendly,
        friendly_source_slug: &youth.league_slug,
        ..empty_live(&empty)
    };
    let report = context.report(&history, &live, d(2026, 8, 22));
    assert_eq!(report.totals.total_games(), 0);
    let loan = &report.rows[0];
    assert!(loan.row.is_loan);
    assert_eq!(loan.row.team_slug, "spartak");
    assert_eq!(loan.row.league_slug, "premier-league");
    assert_eq!(loan.competitions[0].statistics.total_games(), 0);
    let lines: Vec<_> = report
        .rows
        .iter()
        .flat_map(|row| {
            row.competitions
                .iter()
                .filter(|c| c.competition_kind == PlayerStatCompetitionKind::Friendly)
                .map(|c| {
                    (
                        row.row.team_slug.as_str(),
                        row.row.is_loan,
                        c.competition_slug.as_str(),
                        c.statistics.played,
                    )
                })
        })
        .collect();
    assert_eq!(lines, [("spartak", true, "premier-league-u19", 2)]);
    let rows = context.overview(&history, &live, None, d(2026, 8, 22));
    assert_eq!(
        totals(&rows),
        [("premier-league", 0), ("premier-league-u19", 2)]
    );
}

fn totals(rows: &[PlayerCompetitionStatsRow]) -> Vec<(&str, u16)> {
    rows.iter()
        .map(|r| (r.competition_slug.as_str(), r.statistics.total_games()))
        .collect()
}

#[test]
fn older_mixed_evidence_cannot_be_charged_to_the_last_youth_league() {
    let club = _team("home");
    let mut history = PlayerStatisticsHistory::new();
    history.seed_initial_team(&club, d(2026, 8, 1), false);
    let mut older = stats(3, 0);
    for (day, slug) in [(7, "u18"), (14, "u18"), (21, "u19")] {
        let date = d(2026, 8, day);
        let mut game = YouthRun::game(date, day.into());
        game.is_loan = false;
        let context = Arc::make_mut(&mut game.context);
        context.date = Some(date);
        context.season = 2026;
        context.competition_slug = slug.into();
        older.add_appearance_evidence(game);
    }
    history.record_friendly(2026, &club, "u19".into(), older);
    let empty = PlayerStatistics::default();
    let current = stats(2, 0);
    let live = PlayerLiveStatsInput {
        friendly: &current,
        friendly_source_slug: "u19",
        ..empty_live(&empty)
    };
    let date = d(2026, 9, 1);
    let rows = PlayerStatisticsProjection::player_overview_statistics(&history, &live, None, date);
    let report = PlayerStatisticsProjection::player_history_table(&history, &live, date);
    assert_eq!(totals(&rows), [("league", 0), ("", 3), ("u19", 2)]);
    // History sorts the two friendly lines by registration sequence.
    assert_eq!(
        totals(&report.rows[0].competitions),
        [("league", 0), ("u19", 2), ("", 3)]
    );
}

#[test]
fn overview_keeps_both_youth_leagues_and_a_filed_secondary_side() {
    let parent = active_home("juventus", "serie-a", 2026, 1).team_info();
    let borrower = active_loan("spartak", "premier-league", 2026, 2).team_info();
    let mut history = PlayerStatisticsHistory::new();
    history.record_friendly(2025, &parent, "serie-a-u18".into(), stats(19, 0));
    history.seed_initial_team(&parent, d(2026, 8, 1), false);
    history.record_friendly(2026, &parent, "serie-a-u18".into(), stats(1, 0));
    *history.secondary_team_statistics_mut(
        2026,
        "juventus-b",
        "Juventus B",
        500,
        "serie-c",
        "Serie C",
    ) = stats(3, 0);
    history.freeze_secondary_into_ledger();
    history.record_loan(stats(0, 0), &parent, &borrower, 0.0, d(2026, 9, 1));
    let empty = PlayerStatistics::default();
    let youth = stats(2, 0);
    let live = PlayerLiveStatsInput {
        friendly: &youth,
        friendly_source_slug: "premier-league-u19",
        ..empty_live(&empty)
    };
    let rows = PlayerStatisticsProjection::player_overview_statistics(
        &history,
        &live,
        None,
        d(2026, 10, 1),
    );
    assert_eq!(
        totals(&rows),
        [
            ("serie-c", 3),
            ("premier-league", 0),
            ("serie-a-u18", 1),
            ("premier-league-u19", 2)
        ]
    );
}

#[test]
fn overview_merges_a_return_by_slug_even_when_two_divisions_share_a_name() {
    let mut history =
        PlayerStatisticsHistory::from_items(vec![frozen_in_league(2025, "a", "first", 20, 0, 1)]);
    let mut first = current_entry("a", d(2026, 8, 1), Some(d(2026, 9, 1)));
    first.seq_id = 2;
    first.league_slug = "first".into();
    first.league_name = "Premier League".into();
    first.statistics = stats(4, 0);
    first.statistics.clean_sheets = 1;
    let mut second = current_entry("b", d(2026, 9, 1), Some(d(2026, 11, 1)));
    second.seq_id = 3;
    second.league_slug = "second".into();
    second.league_name = first.league_name.clone();
    second.statistics = stats(9, 0);
    second.statistics.conceded = 2;
    let mut back = current_entry("a", d(2026, 11, 1), None);
    back.league_slug = first.league_slug.clone();
    back.league_name = first.league_name.clone();
    history.current.extend([first, second, back]);
    let empty = PlayerStatistics::default();
    let league = stats(2, 0);
    let live = PlayerLiveStatsInput {
        league: &league,
        ..empty_live(&empty)
    };
    let rows = PlayerStatisticsProjection::player_overview_statistics(
        &history,
        &live,
        None,
        d(2026, 12, 1),
    );
    assert_eq!(totals(&rows), [("first", 6), ("second", 9)]);
    assert!(rows.iter().all(|r| r.competition_name == "Premier League"));
    let a = &rows[0].statistics;
    let b = &rows[1].statistics;
    assert_eq!((a.clean_sheets, a.conceded), (1, 0));
    assert_eq!((b.clean_sheets, b.conceded), (0, 2));
}

#[test]
fn same_league_combines_starts_and_subs_but_history_keeps_the_clubs() {
    let mut history = PlayerStatisticsHistory::new();
    let mut first = current_entry("a", d(2026, 8, 1), Some(d(2026, 9, 1)));
    first.seq_id = 1;
    first.statistics = stats(2, 1);
    first.statistics.passes = 90;
    first.statistics.record_match_rating(6.0, 90, true);
    first.statistics.record_match_rating(7.0, 90, true);
    history
        .current
        .extend([first, current_entry("b", d(2026, 9, 1), None)]);
    let mut sub = stats_with_subs(0, 1, 0);
    sub.record_match_rating(8.0, 15, false);
    sub.passes = 60;
    let empty = PlayerStatistics::default();
    let live = PlayerLiveStatsInput {
        league: &sub,
        ..empty_live(&empty)
    };
    let date = d(2026, 10, 1);
    let rows = PlayerStatisticsProjection::player_overview_statistics(&history, &live, None, date);
    assert_eq!(totals(&rows), [("league", 3)]);
    let combined = &rows[0].statistics;
    assert_eq!(
        (combined.played, combined.played_subs, combined.goals),
        (2, 1, 1)
    );
    assert_eq!(combined.display_average_rating(), "7.00");
    assert_eq!(combined.passes, 80);
    let report = PlayerStatisticsProjection::player_history_table(&history, &live, date);
    let clubs: Vec<_> = report
        .rows
        .iter()
        .map(|s| (s.row.team_slug.as_str(), s.row.statistics.total_games()))
        .collect();
    assert_eq!(clubs, [("b", 1), ("a", 2)]);
}
