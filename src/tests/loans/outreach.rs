use super::LoanAudit;
use chrono::NaiveDate;
use simulator_core::transfers::loan::observation::{LoanLook, Outreach};
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

type Pair = (u32, u32);

#[derive(Default)]
struct Search {
    keeper: bool,
    reviews: usize,
    borrowers: HashSet<u32>,
    contacts: usize,
    quotes: HashSet<(u32, u32, u32, u32, u64, u64)>,
    pending: Option<(NaiveDate, u32)>,
    opened: usize,
}

impl Search {
    fn record(&mut self, look: LoanLook, event: Outreach) {
        let borrower = look.borrower;
        match event {
            Outreach::Review { keeper, .. } => {
                self.keeper = keeper;
                self.reviews += 1;
            }
            Outreach::Quote {
                ordinary,
                extra,
                cap,
                expected,
                net,
            } => {
                // In the serial placement pass a reply immediately follows its
                // quote. Only the first decision on identical terms counts.
                self.pending = self
                    .quotes
                    .insert((borrower, ordinary, extra, cap, expected, net))
                    .then_some((look.date, borrower));
            }
            Outreach::Reply(reason) => {
                if matches!(
                    reason,
                    "scouting" | "no_evidence" | "alternative" | "opened" | "declined"
                ) {
                    self.contacts += 1;
                    self.borrowers.insert(borrower);
                }
                if self.pending.take() == Some((look.date, borrower)) && reason == "opened" {
                    self.opened += 1;
                }
            }
            Outreach::Paid { .. } => {}
        }
    }
}

static SEARCHES: Mutex<BTreeMap<Pair, Search>> = Mutex::new(BTreeMap::new());

impl LoanAudit {
    /// Keep the club pair and date on each event. Repeated decisions on the
    /// same quote and follow-up visits to the same borrower are observable.
    pub(super) fn outreach(look: LoanLook, event: Outreach) {
        let LoanLook {
            date,
            player,
            parent,
            borrower,
            ..
        } = look;
        if !matches!(event, Outreach::Paid { .. }) {
            SEARCHES
                .lock()
                .unwrap()
                .entry((player, parent))
                .or_default()
                .record(look, event);
        }
        match event {
            Outreach::Review {
                keeper,
                jobs,
                reason,
            } => {
                println!("search {date} {player} {parent} {keeper} {jobs} {reason}");
            }
            Outreach::Reply(reason) => {
                println!("reply {date} {player} {parent} {borrower} {reason}");
            }
            Outreach::Quote {
                ordinary,
                extra,
                cap,
                expected,
                net,
            } => {
                println!(
                    "quote {date} {player} {parent} {borrower} {ordinary} {extra} {cap} {expected} {net}"
                );
            }
            Outreach::Paid {
                extra,
                debit,
                credit,
            } => {
                assert_eq!(debit, credit, "unbalanced loan payment {look:?}");
                println!("paid {date} {player} {parent} {borrower} {extra} {debit} {credit}");
            }
        }
    }

    pub(super) fn finish_outreach() {
        let searches = SEARCHES.lock().unwrap();
        for ((player, parent), search) in searches.iter().filter(|(_, s)| s.reviews > 0) {
            println!(
                "outreach {player} {parent} {} {} {} {} {} {}",
                search.keeper,
                search.reviews,
                search.borrowers.len(),
                search.contacts,
                search.quotes.len(),
                search.opened
            );
        }
    }
}

#[test]
fn unchanged_offers_count_once_and_skipped_clubs_are_not_contacts() {
    use simulator_core::transfers::loan::observation::LoanRoute;
    let mut search = Search::default();
    let mut look = LoanLook {
        date: NaiveDate::from_ymd_opt(2026, 8, 2).unwrap(),
        route: LoanRoute::Invitation,
        player: 1,
        parent: 2,
        borrower: 3,
        request: None,
        deal: None,
    };
    search.record(
        look,
        Outreach::Review {
            keeper: true,
            jobs: 0,
            reason: "no_opening",
        },
    );
    search.record(look, Outreach::Reply("refusal"));
    assert!(search.borrowers.is_empty());
    look.date = NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
    search.record(
        look,
        Outreach::Review {
            keeper: true,
            jobs: 2,
            reason: "search",
        },
    );
    search.record(look, Outreach::Reply("scouting"));
    look.borrower = 4;
    for (extra, reply) in [(0, "alternative"), (0, "alternative"), (100, "opened")] {
        search.record(
            look,
            Outreach::Quote {
                ordinary: 400,
                extra,
                cap: extra * 5,
                expected: 2000,
                net: 1000,
            },
        );
        search.record(look, Outreach::Reply(reply));
    }
    assert_eq!(
        (search.reviews, search.borrowers.len(), search.contacts),
        (2, 2, 4)
    );
    assert_eq!((search.quotes.len(), search.opened), (2, 1));
}
