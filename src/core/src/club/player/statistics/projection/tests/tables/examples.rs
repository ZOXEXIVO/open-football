use super::*;
use std::collections::BTreeSet;

const SECOND: Side = ("ostersund-b", "division-two");
const YOUTH: Side = ("ostersund-u20", "u20");

#[derive(Default)]
struct Examples(BTreeSet<u8>);

impl Examples {
    fn check(
        &mut self,
        n: u8,
        moves: &str,
        career: &Career,
        date: NaiveDate,
        expected: &[Expected],
    ) {
        career.check(&format!("case {n} {moves}"), date, expected);
        self.0.insert(n);
    }

    fn returns(&mut self) {
        let start = d(2026, 8, 1);
        let mut c = Career::with_previous(JUVE, 15);
        c.history
            .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, start);
        c.history
            .record_season_end(Season::new(2026), stats(15, 0), &team(BARI), true, None);
        c.history.record_loan_return(
            stats(5, 0),
            &team(BARI),
            &team(JUVE),
            d(2027, 10, 5),
            LoanReturnCause::Recall,
        );
        let expected = [
            home(2027, JUVE, 0),
            loan(2027, BARI, 5),
            loan(2026, BARI, 15),
            home(2025, JUVE, 15),
        ];
        self.check(1, "current return", &c, d(2027, 10, 10), &expected);
        c.history
            .record_release(stats(0, 0), &team(JUVE), d(2028, 5, 20));
        self.check(1, "closed return", &c, d(2028, 7, 1), &expected[1..]);

        let mut c = Career::default();
        c.history
            .record_loan(stats(4, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 10, 1));
        c.history.record_loan_return(
            stats(8, 0),
            &team(BARI),
            &team(JUVE),
            d(2027, 1, 1),
            LoanReturnCause::Recall,
        );
        c.live = stats(6, 0);
        self.check(
            2,
            "four before and six after",
            &c,
            d(2027, 4, 10),
            &[home(2026, JUVE, 10), loan(2026, BARI, 8)],
        );
        c.live = stats(0, 0);
        self.check(
            3,
            "four before, none after",
            &c,
            d(2027, 4, 10),
            &[home(2026, JUVE, 4), loan(2026, BARI, 8)],
        );
        c.history
            .record_release(stats(0, 0), &team(JUVE), d(2027, 5, 15));
        self.check(
            3,
            "empty return closed",
            &c,
            d(2027, 6, 1),
            &[loan(2026, BARI, 8), home(2026, JUVE, 4)],
        );
        for (n, offset, end) in [(4, 60, 100), (5, 0, 40)] {
            let mut c = Career::with_previous(JUVE, 15);
            c.history
                .remember_calendar(JUVE.1, calendar((1, 8), (9, 11)));
            c.history.seed_initial_team(&team(JUVE), start, false);
            c.history.record_loan(
                stats(0, 0),
                &team(JUVE),
                &team(BARI),
                0.0,
                start + Duration::days(offset),
            );
            c.history.record_loan_return(
                stats(8, 0),
                &team(BARI),
                &team(JUVE),
                start + Duration::days(end),
                LoanReturnCause::Recall,
            );
            c.history
                .record_release(stats(0, 0), &team(JUVE), d(2026, 11, 9));
            self.check(
                n,
                "60% unplayed at home",
                &c,
                d(2026, 11, 10),
                &[loan(2026, BARI, 8), home(2025, JUVE, 15)],
            );
        }
        for (n, days) in [(6, 30), (20, 0)] {
            let mut c = Career::default();
            c.history
                .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, start);
            let cause = if days == 0 {
                LoanReturnCause::Cancellation
            } else {
                LoanReturnCause::Recall
            };
            c.history.record_loan_return(
                stats(0, 0),
                &team(BARI),
                &team(JUVE),
                start + Duration::days(days),
                cause,
            );
            c.live = stats(8, 0);
            self.check(
                n,
                "registered then recalled or cancelled",
                &c,
                d(2026, 11, 1),
                &[home(2026, JUVE, 8), loan(2026, BARI, 0)],
            );
        }
    }

    fn transfers(&mut self) {
        for (n, fee) in [(8, 2e6), (9, 0.0)] {
            let mut c = Career::with_previous(TOR, 24);
            let date = d(2026, 8, 7);
            c.history
                .record_transfer(stats(0, 0), &team(TOR), &team(JUVE), fee, date);
            c.history
                .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, date);
            c.live = stats(18, 0);
            self.check(
                n,
                "Torino to Juventus then Bari loan",
                &c,
                d(2027, 2, 2),
                &[loan(2026, BARI, 18), home(2025, TOR, 24)],
            );
            assert_eq!(
                c.history
                    .current
                    .iter()
                    .find(|e| e.team_slug == JUVE.0)
                    .unwrap()
                    .transfer_fee,
                Some(fee)
            );
        }
        for (n, days, fee) in [
            (15, 60, 2e6),
            (21, 10, 2e6),
            (30, 10, 0.0),
            (31, 60, 0.0),
            (16, 70, 0.0),
        ] {
            let mut c = Career::with_previous(TOR, 24);
            let start = d(2026, 8, 1);
            let mut expected = vec![home(2026, MIL, 10).fee(3e6)];
            c.history.seed_initial_team(&team(TOR), start, false);
            let from = if n == 31 || n == 16 {
                TOR
            } else {
                c.history
                    .record_transfer(stats(0, 0), &team(TOR), &team(JUVE), fee, start);
                expected.push(home(2026, JUVE, 0).fee(fee));
                JUVE
            };
            c.history
                .remember_calendar(JUVE.1, calendar((1, 8), (9, 11)));
            c.history.record_transfer(
                stats(0, 0),
                &team(from),
                &team(MIL),
                if n == 16 { 0.0 } else { 3e6 },
                start + Duration::days(days),
            );
            if n == 16 {
                c.history
                    .record_release(stats(0, 0), &team(MIL), d(2026, 11, 9));
                expected[0] = home(2026, MIL, 0).fee(0.0);
            } else {
                c.live = stats(10, 0);
            }
            expected.push(home(2025, TOR, 24));
            self.check(
                n,
                "Torino via signing or directly to Milan",
                &c,
                d(2026, 11, 9),
                &expected,
            );
        }

        for (n, amount) in [(14, 2e6), (29, 0.0)] {
            let mut c = Career::with_previous(JUVE, 15);
            c.history
                .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, d(2026, 9, 10));
            c.history
                .record_loan_buyout(stats(8, 0), &team(BARI), amount, d(2027, 1, 10));
            let mut expected = vec![loan(2026, BARI, 8).bought(amount), home(2025, JUVE, 15)];
            if n == 14 {
                c.history.record_season_end(
                    Season::new(2026),
                    stats(0, 0),
                    &team(BARI),
                    false,
                    None,
                );
                c.live = stats(5, 0);
                expected.insert(0, home(2027, BARI, 5));
            }
            self.check(
                n,
                "Bari buys loanee",
                &c,
                if n == 14 {
                    d(2027, 10, 1)
                } else {
                    d(2027, 3, 1)
                },
                &expected,
            );
        }
    }

    fn thresholds(&mut self) {
        for (n, date) in [(18, d(2027, 6, 10)), (22, d(2027, 5, 1))] {
            let mut c = Career::default();
            c.history
                .remember_calendar(BARI.1, calendar((1, 8), (31, 5)));
            c.history
                .seed_initial_team(&team(JUVE), d(2026, 8, 1), false);
            c.history
                .record_loan(stats(15, 0), &team(JUVE), &team(BARI), 0.0, date);
            if n == 18 {
                self.check(
                    n,
                    "after the May close",
                    &c,
                    date,
                    &[loan(2027, BARI, 0), home(2026, JUVE, 15)],
                );
            }
            c.history.record_season_end(
                Season::new(2026),
                stats(0, 0),
                &team(BARI),
                true,
                Some(date),
            );
            c.live = stats(12, 0);
            self.check(
                n,
                "late loan continues",
                &c,
                d(2027, 11, 1),
                &[loan(2027, BARI, 12), home(2026, JUVE, 15)],
            );
        }
        for days in [10, 35, 39, 40, 41] {
            let n = if days == 10 { 19 } else { 32 };
            let mut c = Career::default();
            c.history
                .remember_calendar(BARI.1, calendar((1, 8), (9, 11)));
            c.history
                .seed_initial_team(&team(BARI), d(2026, 8, 1), true);
            c.history.current[0].transfer_fee = Some(0.0);
            c.history
                .record_season_end(Season::new(2026), stats(15, 0), &team(BARI), true, None);
            let date = d(2027, 8, 1) + Duration::days(days);
            self.check(
                n,
                "continuation before return",
                &c,
                date,
                &[loan(2027, BARI, 0), loan(2026, BARI, 15)],
            );
            c.history.record_loan_return(
                stats(0, 0),
                &team(BARI),
                &team(JUVE),
                date,
                LoanReturnCause::Recall,
            );
            c.live = stats(7, 0);
            let mut expected = vec![home(2027, JUVE, 7)];
            if days >= 40 {
                expected.push(loan(2027, BARI, 0));
            }
            expected.push(loan(2026, BARI, 15));
            self.check(
                n,
                "continuation after return",
                &c,
                d(2027, 11, 1),
                &expected,
            );
        }
    }

    fn squads(&mut self) {
        let mut c = scarnato(false);
        c.history
            .record_season_end(Season::new(2027), take(&mut c.live), &team(SWE), true, None);
        self.check(
            7,
            "third season",
            &c,
            d(2028, 4, 1),
            &[
                loan(2028, SWE, 0),
                loan(2027, SWE, 20).cup("svenska-cupen", 1),
                loan(2026, SWE, 13).cup("svenska-cupen", 1),
                home(2026, JUVE, 0),
            ],
        );
        for (n, kind) in [
            (23, TeamType::B),
            (23, TeamType::Second),
            (24, TeamType::U20),
            (28, TeamType::B),
        ] {
            let mut c = Career::default();
            if n != 28 {
                c.visit(2026, JUVE, false, 0);
            }
            c.visit(2026, SWE, true, 14);
            c.visit(2027, SWE, true, if n == 23 { 21 } else { 0 });
            let other = if n == 24 { YOUTH } else { SECOND };
            c.visit(2027, other, true, 2);
            c.visit(2028, SWE, true, 4);
            let mut expected = vec![loan(2028, SWE, 4)];
            if n == 23 {
                expected.push(loan(2027, SWE, 21));
            }
            if n == 24 {
                expected.push(loan(2027, SWE, 0));
            } else {
                expected.push(loan(2027, SECOND, 2));
            }
            expected.push(loan(2026, SWE, 14));
            if n != 28 {
                expected.push(home(2026, JUVE, 0));
            }
            c.check_squads(
                &format!("{n} Swedish squads"),
                d(2028, 10, 4),
                &expected,
                Some((other, kind)),
            );
            self.0.insert(n);
        }
        let mut c = Career::default();
        c.visit(2026, BARI, false, 8);
        let promoted = ("bari", "serie-a");
        c.visit(2026, promoted, false, 6);
        self.check(
            25,
            "two divisions",
            &c,
            d(2027, 8, 1),
            &[home(2026, promoted, 6), home(2026, BARI, 8)],
        );
    }

    fn legacy(&mut self) {
        let mut c = Career::default();
        c.visit(2026, BARI, true, 0);
        c.visit(2026, JUVE, false, 18);
        self.check(
            33,
            "undated loan",
            &c,
            d(2027, 7, 1),
            &[home(2026, JUVE, 18), loan(2026, BARI, 0)],
        );
        let mut c = Career::with_previous(JUVE, 22);
        c.visit(2027, JUVE, false, 14);
        self.check(
            34,
            "quiet middle year",
            &c,
            d(2028, 7, 1),
            &[
                home(2027, JUVE, 14),
                home(2026, JUVE, 0),
                home(2025, JUVE, 22),
            ],
        );
        let mut c = Career::default();
        c.history
            .seed_initial_team(&team(JUVE), d(2025, 8, 5), false);
        c.history
            .record_release(stats(22, 0), &team(JUVE), d(2026, 5, 31));
        c.history
            .record_free_agent_signing(stats(0, 0), &team(MIL), d(2027, 9, 10));
        c.live = stats(14, 0);
        self.check(
            35,
            "one whole season unattached",
            &c,
            d(2028, 5, 1),
            &[home(2027, MIL, 14).fee(0.0), home(2025, JUVE, 22)],
        );
    }
}

#[test]
fn approved_examples() {
    let mut cases = Examples::default();
    cases.returns();
    cases.transfers();
    cases.thresholds();
    cases.squads();
    cases.legacy();
    same_campaign_purchase();
    cases.0.insert(10);
    repeat_visits();
    cases.0.extend([11, 12]);
    purchase_before_debut();
    cases.0.insert(13);
    march_return_current_and_closed();
    cases.0.extend([17, 26]);
    march_loan_to_italy();
    cases.0.insert(27);
    assert_eq!(cases.0, (1..=35).collect());
}
