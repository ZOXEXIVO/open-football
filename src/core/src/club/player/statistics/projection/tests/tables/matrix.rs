use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
struct Pair {
    name: &'static str,
    parent: SeasonCalendar,
    borrower: SeasonCalendar,
    arrival: NaiveDate,
    // These are explicit local dates, independent of production season lookup.
    end_month: u32,
    end_year_offset: u16,
    home_year_offset: u16,
}

impl Pair {
    fn check(
        &self,
        name: &str,
        count: u16,
        prior: bool,
        played: u16,
        ending: Option<(LoanReturnCause, bool)>,
    ) {
        let mut c = if prior {
            Career::with_previous(JUVE, 15)
        } else {
            Career::default()
        };
        c.history.remember_calendar(JUVE.1, self.parent);
        c.history.remember_calendar(BARI.1, self.borrower);
        c.history
            .seed_initial_team(&team(JUVE), self.arrival, false);
        c.history
            .record_loan(stats(0, 0), &team(JUVE), &team(BARI), 0.0, self.arrival);
        let last = 2025 + count;
        for year in 2026..last {
            c.history.record_season_end(
                Season::new(year),
                stats(played, 0),
                &team(BARI),
                true,
                Some(self.arrival),
            );
        }
        let date = d(i32::from(last + self.end_year_offset), self.end_month, 5);
        let mut expected = Vec::new();
        if let Some((cause, played_back)) = ending {
            c.history
                .record_loan_return(stats(played, 0), &team(BARI), &team(JUVE), date, cause);
            assert_eq!(c.history.loan_returns[0].cause, cause, "{name}");
            c.live = stats(u16::from(played_back), 0);
            expected.push(home(
                last + self.home_year_offset,
                JUVE,
                u16::from(played_back),
            ));
        } else {
            c.live = stats(played, 0);
        }
        for year in (2026..=last).rev() {
            expected.push(loan(year, BARI, played));
        }
        if prior {
            expected.push(home(2025, JUVE, 15));
        } else if ending.is_none() || last + self.home_year_offset != 2026 {
            expected.push(home(2026, JUVE, 0));
        }
        c.check(name, date, &expected);
    }
}

#[test]
fn calendar_and_loan_combinations() {
    let italy = calendar((20, 8), (28, 5));
    let sweden = calendar((1, 4), (10, 11));
    let aligned = Pair {
        name: "aligned",
        parent: italy,
        borrower: italy,
        arrival: d(2026, 9, 1),
        end_month: 5,
        end_year_offset: 1,
        home_year_offset: 0,
    };
    let mut names = BTreeSet::new();
    for pair in [
        aligned,
        Pair {
            name: "different starts",
            borrower: calendar((26, 8), (11, 6)),
            ..aligned
        },
        Pair {
            name: "to calendar year",
            borrower: sweden,
            arrival: d(2026, 8, 1),
            end_month: 11,
            end_year_offset: 0,
            ..aligned
        },
        Pair {
            name: "from calendar year",
            parent: sweden,
            home_year_offset: 1,
            ..aligned
        },
    ] {
        for count in 1..=3 {
            for prior in [false, true] {
                for played in [0, 12] {
                    let endings = [
                        LoanReturnCause::EndOfSpell,
                        LoanReturnCause::Recall,
                        LoanReturnCause::Cancellation,
                    ]
                    .into_iter()
                    .flat_map(|cause| [Some((cause, false)), Some((cause, true))]);
                    for ending in [None].into_iter().chain(endings) {
                        let name = format!(
                            "{} {count} seasons prior={prior} played={played} ending={ending:?}",
                            pair.name
                        );
                        pair.check(&name, count, prior, played, ending);
                        assert!(names.insert(name));
                    }
                }
            }
        }
    }
    assert_eq!(names.len(), 336);
}
