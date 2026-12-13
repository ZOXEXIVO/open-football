use super::super::context::HistoryContext;
mod boundaries;
mod examples;
mod matrix;
use super::*;
use crate::TeamType;
use crate::league::{DayMonthPeriod, SeasonCalendar};
use PlayerStatCompetitionKind::{DomesticCup, League};
use chrono::Duration;
use std::mem::take;

const JUVE: (&str, &str) = ("juventus", "serie-a");
const BARI: (&str, &str) = ("bari", "serie-b");
const SWE: (&str, &str) = ("ostersund", "superettan");
const TOR: (&str, &str) = ("torino", "serie-a");
const MIL: (&str, &str) = ("milan", "serie-a");
const PAL: (&str, &str) = ("palermo", "serie-b");

type Side = (&'static str, &'static str);
type Line = (PlayerStatCompetitionKind, String, u16);

#[derive(Debug, PartialEq, Clone)]
struct Expected {
    year: u16,
    team: String,
    division: String,
    loan: bool,
    fee: Option<f64>,
    buyout: Option<f64>,
    games: u16,
    lines: Vec<Line>,
}

impl Expected {
    fn fee(mut self, amount: f64) -> Self {
        self.fee = Some(amount);
        self
    }

    fn bought(mut self, amount: f64) -> Self {
        self.buyout = Some(amount);
        self
    }

    fn cup(mut self, slug: &str, games: u16) -> Self {
        self.lines.push((DomesticCup, slug.into(), games));
        self.games += games;
        self
    }
}

fn home(year: u16, side: Side, games: u16) -> Expected {
    Expected {
        year,
        team: side.0.into(),
        division: side.1.into(),
        loan: false,
        fee: None,
        buyout: None,
        games,
        lines: vec![(League, side.1.into(), games)],
    }
}

fn loan(year: u16, side: Side, games: u16) -> Expected {
    Expected {
        loan: true,
        fee: Some(0.0),
        ..home(year, side, games)
    }
}

fn team(side: Side) -> TeamInfo {
    TeamInfo {
        name: side.0.into(),
        slug: side.0.into(),
        reputation: 5000,
        league_name: side.1.into(),
        league_slug: side.1.into(),
    }
}

#[derive(Default, Clone)]
struct Career {
    history: PlayerStatisticsHistory,
    live: PlayerStatistics,
}

impl Career {
    fn with_previous(side: Side, games: u16) -> Self {
        let mut career = Self::default();
        career.visit(2025, side, false, games);
        career
    }

    fn visit(&mut self, year: u16, side: Side, loan: bool, games: u16) {
        self.history.append_to_ledger(
            year,
            &team(side),
            League,
            loan,
            loan.then_some(0.0),
            None,
            None,
            stats(games, 0),
        );
    }

    fn check(&self, name: &str, date: NaiveDate, expected: &[Expected]) -> PlayerStatistics {
        self.check_squads(name, date, expected, None)
    }

    fn check_squads(
        &self,
        name: &str,
        date: NaiveDate,
        expected: &[Expected],
        squad: Option<(Side, TeamType)>,
    ) -> PlayerStatistics {
        let empty = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &self.live,
            ..empty_live(&empty)
        };
        let mut context = HistoryContext::recorded(&self.history);
        if let Some((other, kind)) = squad {
            context.add_test_team(team(SWE), SWE.0, TeamType::Main);
            context.add_test_team(team(other), SWE.0, kind);
        }
        let report = context.report(&self.history, &live, date);
        let totals = report.totals;
        let actual: Vec<_> = report
            .rows
            .iter()
            .map(|season| {
                let r = &season.row;
                let lines = season
                    .competitions
                    .iter()
                    .map(|c| {
                        (
                            c.competition_kind,
                            c.competition_slug.clone(),
                            c.statistics.total_games(),
                        )
                    })
                    .collect();
                Expected {
                    year: r.season.start_year,
                    team: r.team_slug.clone(),
                    division: r.league_slug.clone(),
                    loan: r.is_loan,
                    fee: r.transfer_fee,
                    buyout: season.buyout_fee,
                    games: r.statistics.total_games(),
                    lines,
                }
            })
            .collect();
        assert_eq!(
            expected, actual,
            "{name} on {date} (expected on left, actual on right)"
        );
        assert!(
            actual.windows(2).all(|pair| pair[0].year >= pair[1].year),
            "{name}"
        );
        assert_eq!(
            totals.total_games(),
            expected.iter().map(|r| r.games).sum::<u16>(),
            "{name}"
        );
        totals
    }
}

#[test]
fn domestic_and_permanent_controls() {
    let mut career = Career::with_previous(TOR, 24);
    career.history.append_to_ledger(
        2026,
        &team(MIL),
        League,
        false,
        Some(3e6),
        None,
        None,
        stats(10, 0),
    );
    career.check(
        "Torino to Milan",
        d(2027, 9, 1),
        &[home(2026, MIL, 10).fee(3e6), home(2025, TOR, 24)],
    );
    let mut career = Career::with_previous(JUVE, 15);
    career.visit(2026, BARI, true, 7);
    career
        .history
        .record_domestic_cup(2026, &team(BARI), "coppa".into(), stats(1, 0));
    career.check(
        "Juventus to Bari",
        d(2027, 9, 1),
        &[loan(2026, BARI, 7).cup("coppa", 1), home(2025, JUVE, 15)],
    );
}

fn scarnato(prior: bool) -> Career {
    let mut career = if prior {
        Career::with_previous(JUVE, 15)
    } else {
        Career::default()
    };
    career
        .history
        .remember_calendar(SWE.1, calendar((1, 4), (10, 11)));
    career
        .history
        .remember_calendar(JUVE.1, calendar((20, 8), (28, 5)));
    let date = d(2026, 8, 1);
    // Transfer execution aliases the departing U18 squad to Juventus.
    career.history.seed_initial_team(&team(JUVE), date, false);
    career.history.record_departure_loan(
        stats(0, 0),
        &team(JUVE),
        &team(JUVE),
        &team(SWE),
        false,
        date,
    );
    let mut first = stats(13, 3);
    first.record_match_rating(7.0, 90, true);
    career
        .history
        .record_domestic_cup(2026, &team(SWE), "svenska-cupen".into(), stats(1, 1));
    career
        .history
        .record_season_end(Season::new(2026), first, &team(SWE), true, Some(date));
    career.live = stats(20, 5);
    career.live.record_match_rating(7.0, 90, true);
    career
        .history
        .record_domestic_cup(2027, &team(SWE), "svenska-cupen".into(), stats(1, 0));
    career
}

#[test]
fn juventus_u18_after_rollover() {
    for prior in [true, false] {
        let career = scarnato(prior);
        let totals = career.check(
            "Juventus U18 to Östersund through 10 November 2028",
            d(2027, 8, 15),
            &[
                loan(2027, SWE, 20).cup("svenska-cupen", 1),
                loan(2026, SWE, 13).cup("svenska-cupen", 1),
                if prior {
                    home(2025, JUVE, 15)
                } else {
                    home(2026, JUVE, 0)
                },
            ],
        );
        assert_eq!(totals.goals, 9);
        assert_eq!(totals.weighted_average_rating(), 7.0);
    }
}

#[test]
fn march_return_current_and_closed() {
    let mut career = Career::with_previous(JUVE, 15);
    career.visit(2026, SWE, true, 14);
    career.visit(2027, SWE, true, 0);
    career
        .history
        .record_domestic_cup(2027, &team(SWE), "svenska-cupen".into(), stats(2, 0));
    career
        .history
        .seed_initial_team(&team(JUVE), d(2027, 3, 28), false);
    career.live = stats(3, 0);
    let expected = [
        loan(2027, SWE, 0).cup("svenska-cupen", 2),
        loan(2026, SWE, 14),
        home(2026, JUVE, 3),
        home(2025, JUVE, 15),
    ];
    career.check("26 March recall", d(2027, 4, 30), &expected);
    career
        .history
        .record_release(take(&mut career.live), &team(JUVE), d(2027, 5, 20));
    career.check("17 May release", d(2027, 6, 1), &expected);
}

#[test]
fn march_loan_to_italy() {
    let mut career = Career::default();
    career.visit(2026, SWE, false, 18);
    career.visit(2027, SWE, false, 5);
    career
        .history
        .seed_initial_team(&team(BARI), d(2027, 3, 25), true);
    career.history.current[0].transfer_fee = Some(0.0);
    career.live = stats(8, 0);
    career.check(
        "27 spring move to Bari",
        d(2027, 5, 15),
        &[home(2027, SWE, 5), loan(2026, BARI, 8), home(2026, SWE, 18)],
    );
}

#[test]
fn same_campaign_purchase() {
    let mut career = Career::with_previous(JUVE, 15);
    career
        .history
        .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 8, 25));
    career
        .history
        .record_domestic_cup(2026, &team(BARI), "coppa".into(), stats(1, 0));
    career
        .history
        .record_loan_buyout(stats(7, 0), &team(BARI), 2e6, d(2027, 1, 1));
    career.live = stats(4, 0);
    career
        .history
        .record_domestic_cup(2026, &team(BARI), "coppa".into(), stats(1, 0));
    let expected = [
        home(2026, BARI, 4).fee(2e6).cup("coppa", 1),
        loan(2026, BARI, 7).cup("coppa", 1),
        home(2025, JUVE, 15),
    ];
    career.check("10 buyout", d(2027, 3, 10), &expected);
    career.history.record_season_end(
        Season::new(2026),
        take(&mut career.live),
        &team(BARI),
        false,
        None,
    );
    career.check(
        "10 frozen buyout",
        d(2027, 8, 26),
        &[
            home(2027, BARI, 0),
            expected[0].clone(),
            expected[1].clone(),
            expected[2].clone(),
        ],
    );
}

#[test]
fn purchase_before_debut() {
    let mut career = Career::with_previous(JUVE, 15);
    career
        .history
        .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 8, 25));
    career
        .history
        .record_loan_buyout(stats(8, 0), &team(BARI), 2e6, d(2027, 1, 1));
    career.check(
        "13 buyout before debut",
        d(2027, 3, 10),
        &[loan(2026, BARI, 8).bought(2e6), home(2025, JUVE, 15)],
    );
}

#[test]
fn repeat_visits() {
    for (side, games) in [(BARI, 3), (PAL, 0)] {
        let mut career = if games > 0 {
            Career::default()
        } else {
            Career::with_previous(JUVE, 15)
        };
        career
            .history
            .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 8, 25));
        career.history.record_loan_return(
            stats(8, 0),
            &team(BARI),
            &team(JUVE),
            d(2027, 1, 1),
            LoanReturnCause::Recall,
        );
        career.history.record_loan(
            stats(games, 0),
            &team(JUVE),
            &team(side),
            0.0,
            d(2027, 2, 1),
        );
        career.live = stats(if games > 0 { 4 } else { 12 }, 0);
        if games > 0 {
            career.check(
                "11 Bari twice",
                d(2027, 4, 10),
                &[loan(2026, BARI, 12), home(2026, JUVE, 3)],
            );
        } else {
            career.check(
                "12 onward to Palermo",
                d(2027, 4, 10),
                &[
                    loan(2026, PAL, 12),
                    loan(2026, BARI, 8),
                    home(2025, JUVE, 15),
                ],
            );
        }
    }
}

fn calendar(open: (u8, u8), close: (u8, u8)) -> SeasonCalendar {
    SeasonCalendar::new(
        &DayMonthPeriod::new(open.0, open.1, 31, 12),
        &DayMonthPeriod::new(1, 1, close.0, close.1),
    )
}

#[test]
fn own_sides_and_affiliates_are_distinct() {
    let mut context = HistoryContext::default();
    for kind in [
        TeamType::Main,
        TeamType::B,
        TeamType::Second,
        TeamType::Reserve,
        TeamType::U18,
        TeamType::U19,
        TeamType::U20,
        TeamType::U21,
        TeamType::U23,
    ] {
        let own = matches!(kind, TeamType::Main | TeamType::B | TeamType::Second);
        assert_eq!(kind.is_own_team(), own);
        let slug = if kind == TeamType::Main {
            "juventus"
        } else {
            "squad"
        };
        context.add_test_team(team((slug, "serie-a")), JUVE.0, kind);
        assert_eq!(context.identity(slug), if own { slug } else { JUVE.0 });
    }
    context.add_test_team(team(BARI), BARI.0, TeamType::Main);
    assert_ne!(context.club(BARI.0), context.club(JUVE.0));
    assert_eq!(context.year("missing", d(2026, 7, 31)), 2025);
    assert_eq!(context.year("missing", d(2026, 8, 1)), 2026);
}

#[test]
fn local_turnover_and_playing_window_are_independent() {
    let mut context = HistoryContext::default();
    context
        .calendars
        .insert("italy".into(), calendar((20, 8), (28, 5)));
    context
        .calendars
        .insert("sweden".into(), calendar((1, 4), (10, 11)));
    for (league, turnover, open, close) in [
        ("italy", d(2027, 7, 9), d(2027, 8, 20), d(2028, 5, 28)),
        ("sweden", d(2027, 1, 20), d(2027, 4, 1), d(2027, 11, 10)),
    ] {
        assert_eq!(context.window(league, 2027), (open, close));
        for offset in [-1, 0, 1] {
            let days = Duration::days(offset);
            assert_eq!(
                context.year(league, turnover + days),
                if offset < 0 { 2026 } else { 2027 },
                "{league} {offset}"
            );
            assert_eq!(context.year(league, open + days), 2027);
            assert_eq!(context.year(league, close + days), 2027);
        }
    }
    for day in [
        d(2027, 12, 31),
        d(2028, 1, 1),
        d(2028, 1, 2),
        d(2028, 2, 29),
    ] {
        assert_eq!(context.year("italy", day), 2027);
    }
    assert_eq!(context.year("sweden", d(2028, 2, 29)), 2028);
}

#[test]
fn only_a_documented_origin_survives() {
    let mut career = Career::default();
    career
        .history
        .record_loan(stats(0, 0), &team(JUVE), &team(SWE), 0.0, d(2026, 8, 1));
    assert_eq!(career.history.current[0].seq_id, 0);
    let date = d(2026, 10, 1);
    let expected = [loan(2026, SWE, 0), home(2026, JUVE, 0)];
    career.check("genuine sequence zero", date, &expected);
    career.history.current.remove(0);
    career.check("only the departure names Juventus", date, &expected);
    career.history.registrations.loans.clear();
    career.check("borrower only", date, &[loan(2026, SWE, 0)]);
    let mut career = Career::default();
    career.visit(2026, JUVE, false, 0);
    career.visit(2026, SWE, true, 14);
    career.check(
        "no source link",
        date,
        &[loan(2026, SWE, 14), home(2026, JUVE, 0)],
    );
    career
        .history
        .items
        .push(frozen_in_league(2025, TOR.0, TOR.1, 24, 0, 50));
    career.check(
        "imported prior club",
        date,
        &[loan(2026, SWE, 14), home(2025, TOR, 24)],
    );
}

#[test]
fn arrival_threshold_and_new_standalone_loans() {
    for remaining in [29, 30, 31] {
        for cup in [false, true] {
            let mut career = Career::default();
            let start = d(2027, 5, 12) - Duration::days(remaining);
            career
                .history
                .remember_calendar(BARI.1, calendar((1, 2), (12, 5)));
            career
                .history
                .remember_calendar(JUVE.1, calendar((20, 8), (28, 5)));
            career
                .history
                .record_loan(stats(15, 0), &team(JUVE), &team(BARI), 0.0, start);
            if cup {
                career
                    .history
                    .record_domestic_cup(2027, &team(BARI), "coppa".into(), stats(1, 0));
            }
            let mut ended = career.clone();
            ended.history.record_loan_return(
                stats(0, 0),
                &team(BARI),
                &team(JUVE),
                start + Duration::days(1),
                LoanReturnCause::Recall,
            );
            let first = if cup {
                loan(2027, BARI, 0).cup("coppa", 1)
            } else {
                loan(2027, BARI, 0)
            };
            ended.check(
                "completed before close",
                d(2027, 5, 20),
                &[first.clone(), home(2026, JUVE, 15)],
            );
            career.history.record_season_end(
                Season::new(2027),
                stats(0, 0),
                &team(BARI),
                true,
                Some(start),
            );
            let mut expected = vec![loan(2028, BARI, 0)];
            if cup || remaining >= 30 {
                expected.push(first);
            }
            expected.push(home(2026, JUVE, 15));
            career.check("100-day arrival", d(2028, 2, 2), &expected);
        }
    }
}
