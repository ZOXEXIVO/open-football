use super::*;
use crate::club::player::statistics::CompetitiveTally;
use PlayerStatCompetitionKind::{ContinentalCup, Friendly};

#[test]
fn first_departures_and_established_loans_before_and_after_a_freeze() {
    for (parent, borrower, games) in [
        (("spartak", "rpl"), ("pari", "rpl"), 0),
        (JUVE, BARI, 8),
        (("river", "primera"), ("danubio", "primera"), 8),
        (("inter", "serie-a"), PAL, 0),
    ] {
        for prior in [true, false] {
            let mut c = if prior {
                Career::with_previous(parent, 15)
            } else {
                Career::default()
            };
            let start = d(2026, 8, 1);
            c.history.seed_initial_team(&team(parent), start, false);
            c.history
                .record_loan(stats(0, 0), &team(parent), &team(borrower), 0.0, start);
            let origin = if prior {
                home(2025, parent, 15)
            } else {
                home(2026, parent, 0)
            };
            c.check("day one", start, &[loan(2026, borrower, 0), origin.clone()]);
            let mut recalled = c.clone();
            recalled.history.record_loan_return(
                stats(games, 0),
                &team(borrower),
                &team(parent),
                d(2026, 8, 8),
                LoanReturnCause::Recall,
            );
            recalled
                .history
                .record_release(stats(0, 0), &team(parent), d(2026, 8, 10));
            let expected = [loan(2026, borrower, games), origin];
            recalled.check("closed short recall", d(2026, 9, 1), &expected);
            c.live = stats(games, 0);
            c.check("before snapshot", d(2027, 5, 20), &expected);
            c.history.record_season_end(
                Season::new(2026),
                take(&mut c.live),
                &team(borrower),
                true,
                Some(start),
            );
            c.check(
                "after snapshot",
                d(2027, 9, 1),
                &[
                    loan(2027, borrower, 0),
                    expected[0].clone(),
                    expected[1].clone(),
                ],
            );
        }
    }
}

#[test]
fn history_drops_zero_app_phantom_loan_alongside_played_parent_row() {
    let mut c = Career::default();
    let pari = ("pari", "rpl");
    let spartak = ("spartak", "rpl");
    c.history
        .seed_initial_team(&team(pari), d(2025, 8, 1), true);
    c.history
        .record_season_end(Season::new(2025), stats(15, 0), &team(pari), true, None);
    c.history.record_loan_return(
        stats(0, 0),
        &team(pari),
        &team(spartak),
        d(2026, 8, 1),
        LoanReturnCause::EndOfSpell,
    );
    let mut previous = loan(2025, pari, 15);
    previous.fee = None;
    for games in [0, 36] {
        let mut closed = c.clone();
        closed
            .history
            .record_release(stats(games, 0), &team(spartak), d(2027, 5, 31));
        closed.check(
            "automatic seed at rollover",
            d(2027, 6, 1),
            &[home(2026, spartak, games), previous.clone()],
        );
    }
}

#[test]
fn gaps_must_be_supported_by_a_continuous_stay() {
    let mut c = Career::default();
    c.history
        .seed_initial_team(&team(JUVE), d(2025, 8, 1), false);
    c.history
        .record_release(stats(15, 0), &team(JUVE), d(2026, 4, 30));
    c.history
        .record_free_agent_signing(stats(0, 0), &team(JUVE), d(2028, 9, 1));
    c.live = stats(6, 0);
    c.check(
        "re-signed after two years out",
        d(2028, 11, 1),
        &[home(2028, JUVE, 6).fee(0.0), home(2025, JUVE, 15)],
    );
    let mut c = Career::with_previous(JUVE, 15);
    c.visit(2028, TOR, false, 7);
    c.history
        .seed_initial_team(&team(BARI), d(2029, 8, 1), true);
    c.check(
        "different clubs and a future term",
        d(2029, 5, 1),
        &[home(2028, TOR, 7), home(2025, JUVE, 15)],
    );
    let mut c = Career::default();
    c.history
        .record_loan(stats(3, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 8, 1));
    c.history
        .record_season_end(Season::new(2026), stats(8, 0), &team(BARI), true, None);
    c.history
        .record_season_end(Season::new(2028), stats(21, 0), &team(BARI), true, None);
    c.check(
        "no middle snapshot",
        d(2029, 9, 1),
        &[
            loan(2029, BARI, 0),
            Expected {
                fee: None,
                ..loan(2028, BARI, 21)
            },
            loan(2027, BARI, 0),
            loan(2026, BARI, 8),
            home(2026, JUVE, 3),
        ],
    );
}

#[test]
fn short_new_loan_and_cup_play_are_distinct_from_an_empty_continuation() {
    for fresh in [true, false] {
        for days in [10, 35, 39, 40, 41] {
            for cup in [false, true] {
                let mut c = Career::with_previous(JUVE, 15);
                c.history
                    .remember_calendar(BARI.1, calendar((1, 8), (9, 11)));
                c.history
                    .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 8, 1));
                if fresh {
                    c.history.record_loan_return(
                        stats(8, 0),
                        &team(BARI),
                        &team(JUVE),
                        d(2026, 11, 8),
                        LoanReturnCause::EndOfSpell,
                    );
                    c.history.record_season_end(
                        Season::new(2026),
                        stats(0, 0),
                        &team(JUVE),
                        false,
                        None,
                    );
                    c.history.record_loan(
                        stats(0, 0),
                        &team(JUVE),
                        &team(BARI),
                        0.0,
                        d(2027, 8, 1),
                    );
                } else {
                    c.history.record_season_end(
                        Season::new(2026),
                        stats(8, 0),
                        &team(BARI),
                        true,
                        None,
                    );
                }
                let mut second = loan(2027, BARI, 0);
                if cup {
                    c.history
                        .record_domestic_cup(2027, &team(BARI), "coppa".into(), stats(1, 0));
                    second = second.cup("coppa", 1);
                }
                let end = d(2027, 8, 1) + Duration::days(days);
                c.history.record_loan_return(
                    stats(0, 0),
                    &team(BARI),
                    &team(JUVE),
                    end,
                    LoanReturnCause::Recall,
                );
                c.live = stats(1, 0);
                let mut expected = vec![home(2027, JUVE, 1)];
                if fresh || cup || days >= 40 {
                    expected.push(second);
                }
                expected.extend([loan(2026, BARI, 8), home(2025, JUVE, 15)]);
                c.check(
                    &format!("fresh={fresh}, days={days}, cup={cup}"),
                    end,
                    &expected,
                );
            }
        }
    }
}

#[test]
fn only_official_play_on_a_closed_return_changes_the_order() {
    let mut c = Career::default();
    c.history
        .record_loan(stats(4, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 9, 15));
    c.history.record_loan_return(
        stats(8, 0),
        &team(BARI),
        &team(JUVE),
        d(2027, 1, 1),
        LoanReturnCause::Recall,
    );
    c.history.loan_returns.clear();
    for kind in ["used substitute", "cup", "friendly", "unused"] {
        let mut career = c.clone();
        let mut parent = home(2026, JUVE, 4);
        let mut last = stats(0, 0);
        match kind {
            "used substitute" => {
                last.played_subs = 1;
                parent = home(2026, JUVE, 5);
            }
            "cup" => {
                career
                    .history
                    .record_domestic_cup(2026, &team(JUVE), "coppa".into(), stats(1, 0));
                parent = parent.cup("coppa", 1);
            }
            "friendly" => {
                career
                    .history
                    .record_friendly(2026, &team(JUVE), "exhibition".into(), stats(1, 0));
                parent.lines.push((Friendly, "exhibition".into(), 1));
            }
            _ => {}
        }
        career
            .history
            .record_release(last, &team(JUVE), d(2027, 5, 21));
        let mut expected = [loan(2026, BARI, 8), parent];
        if matches!(kind, "used substitute" | "cup") {
            expected.reverse();
        }
        career.check(kind, d(2027, 5, 22), &expected);
    }
}

#[test]
fn a_later_cup_write_does_not_change_substitutes_ratings_or_tallies() {
    let mut c = Career::default();
    let mut older = stats_with_subs(0, 1, 0);
    older.record_match_rating(6.0, 12, false);
    let mut newer = stats_with_subs(0, 1, 0);
    newer.record_match_rating(8.0, 30, false);
    let mut aggregate = older.clone();
    aggregate.merge_from(&newer);
    for (year, side, stats) in [(2025, JUVE, older), (2026, BARI, newer)] {
        c.history
            .append_to_ledger(year, &team(side), League, false, None, None, None, stats);
    }
    c.history
        .record_domestic_cup(2025, &team(JUVE), "coppa".into(), stats(2, 1));
    c.history
        .record_continental(2025, &team(JUVE), "europe".into(), stats(1, 0));
    c.history
        .record_friendly(2025, &team(JUVE), "test".into(), stats(7, 3));
    let live = CompetitiveTally::default();
    let before = (c.history.club_tally(live), c.history.career_tally(live));
    for _ in 0..2 {
        let report = PlayerStatisticsProjection::player_history_table(
            &c.history,
            &empty_live(&c.live),
            d(2027, 9, 1),
        );
        assert_eq!(report.rows[0].row.statistics.played_subs, 1);
        assert_eq!(report.rows[1].row.statistics.played_subs, 0);
        assert_eq!(report.rows[1].row.statistics.played, 4);
        let kinds: Vec<_> = report.rows[1]
            .competitions
            .iter()
            .map(|line| line.competition_kind)
            .collect();
        assert_eq!(kinds, [League, ContinentalCup, DomesticCup, Friendly]);
        assert_eq!(report.totals.total_games(), 5);
        assert_eq!(report.totals.goals, 1);
        assert_eq!(report.totals.mean_rating(), 7.0);
        assert_eq!(
            report.totals.weighted_average_rating(),
            aggregate.weighted_average_rating()
        );
        assert_eq!(
            before,
            (c.history.club_tally(live), c.history.career_tally(live))
        );
        c.history.season_ledger = c.history.season_ledger.iter().rev().cloned().collect();
    }
}

#[test]
fn dated_visits_sort_by_end_before_sequence_and_storage_order() {
    let mut c = Career::default();
    for (id, division, day) in [(8, "serie-b", 1), (4, "serie-a", 2), (6, "serie-c", 2)] {
        let mut e = ledger_league(id, 2026, BARI.0, division, false, id as u16);
        e.spell_end = Some(d(2027, 1, day));
        c.history.season_ledger.push(e);
    }
    for _ in 0..2 {
        c.check(
            "same-day transfers after promotion",
            d(2027, 3, 1),
            &[
                home(2026, ("bari", "serie-c"), 6),
                home(2026, ("bari", "serie-a"), 4),
                home(2026, BARI, 8),
            ],
        );
        c.history.season_ledger = c.history.season_ledger.iter().rev().cloned().collect();
    }
}

#[test]
fn the_previous_completed_loan_stays_when_only_the_new_arrival_carries() {
    let mut c = Career::default();
    c.history
        .remember_calendar(BARI.1, calendar((1, 8), (9, 11)));
    c.history
        .record_loan(stats(2, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 8, 1));
    c.history.record_loan_return(
        stats(5, 0),
        &team(BARI),
        &team(JUVE),
        d(2026, 9, 1),
        LoanReturnCause::Recall,
    );
    c.history
        .record_loan(stats(1, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 10, 11));
    c.history
        .record_season_end(Season::new(2026), stats(0, 0), &team(BARI), true, None);
    c.check(
        "second arrival with 29 days left",
        d(2027, 8, 2),
        &[
            loan(2027, BARI, 0),
            home(2026, JUVE, 3),
            loan(2026, BARI, 5),
        ],
    );
}

#[test]
fn imported_and_ledger_only_careers_share_the_same_origin() {
    let mut c = Career::default();
    let mut borrower = frozen_in_league(2026, BARI.0, BARI.1, 0, 0, 8);
    borrower.is_loan = true;
    borrower.transfer_fee = Some(0.0);
    c.history = PlayerStatisticsHistory::from_items(vec![
        borrower,
        frozen_in_league(2026, JUVE.0, JUVE.1, 0, 0, 0),
    ]);
    let expected = [loan(2026, BARI, 0), home(2026, JUVE, 0)];
    c.check("imported first registration", d(2028, 9, 1), &expected);
    c.history.items = Default::default();
    c.check("ledger only", d(2028, 9, 1), &expected);
    c.history.season_ledger = c.history.season_ledger.iter().rev().cloned().collect();
    c.check("reordered ledger", d(2028, 9, 1), &expected);
}

#[test]
fn a_partial_import_does_not_merge_other_divisions_or_contracts_by_sequence() {
    let mut c = Career::default();
    c.visit(2026, BARI, true, 8);
    // Duplicate of the canonical loan plus an unrelated season and two
    // permanent stays. This older source used zero for every sequence.
    let mut duplicate = frozen_in_league(2026, BARI.0, BARI.1, 8, 0, 0);
    duplicate.is_loan = true;
    c.history.items.push(duplicate);
    c.history
        .items
        .push(frozen_in_league(2026, BARI.0, BARI.1, 5, 0, 0));
    c.history
        .items
        .push(frozen_in_league(2026, BARI.0, "serie-a", 3, 0, 0));
    c.history
        .items
        .push(frozen_in_league(2025, BARI.0, BARI.1, 9, 0, 0));
    let report = PlayerStatisticsProjection::player_history_table(
        &c.history,
        &empty_live(&c.live),
        d(2027, 5, 1),
    );
    let actual: Vec<_> = report
        .rows
        .iter()
        .map(|s| {
            (
                s.row.season.start_year,
                s.row.league_slug.as_str(),
                s.row.is_loan,
                s.row.statistics.total_games(),
            )
        })
        .collect();
    assert_eq!(report.totals.total_games(), 25);
    assert_eq!(actual.len(), 4);
    for row in [
        (2026, BARI.1, true, 8),
        (2026, BARI.1, false, 5),
        (2026, "serie-a", false, 3),
        (2025, BARI.1, false, 9),
    ] {
        assert!(actual.contains(&row), "{actual:?}");
    }
}
