use super::LoanAudit;
use chrono::NaiveDate;
use simulator_core::PlayerPositionType;
use simulator_core::transfers::loan::observation::{LoanCheck, LoanLook, Outreach};
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

type Pair = (u32, u32);

struct Screen {
    date: NaiveDate,
    borrower: u32,
    position: PlayerPositionType,
    league: u32,
    tier: u8,
    first: Option<LoanCheck>,
}

#[derive(Default)]
struct Search {
    keeper: bool,
    reviews: usize,
    borrowers: HashSet<u32>,
    contacts: usize,
    quotes: HashSet<(u32, u32, u32, u32, u64, u64)>,
    pending: Option<(NaiveDate, u32)>,
    opened: usize,
    screen: Option<Screen>,
    visits: usize,
    assessments: usize,
    negotiations: HashSet<(u32, Pair)>,
    registrations: HashSet<(u32, Pair)>,
}

impl Search {
    fn check(&mut self, look: LoanLook, check: LoanCheck) {
        if check == LoanCheck::Opened {
            if let Some(key) = look.deal {
                self.negotiations.insert((look.borrower, key));
                self.borrowers.insert(look.borrower);
            }
        } else if !matches!(
            check,
            LoanCheck::Evaluated
                | LoanCheck::ProjectedRole
                | LoanCheck::Priced
                | LoanCheck::Offered
        ) && let Some(screen) = &mut self.screen
            && (screen.date, screen.borrower) == (look.date, look.borrower)
        {
            screen.first.get_or_insert(check);
        }
    }

    fn registered(&mut self, borrower: u32, key: Pair) {
        if self.negotiations.contains(&(borrower, key)) {
            self.registrations.insert((borrower, key));
        }
    }

    fn record(&mut self, look: LoanLook, event: Outreach) {
        let borrower = look.borrower;
        match event {
            Outreach::Screen {
                position,
                league,
                tier,
            } => {
                self.screen = Some(Screen {
                    date: look.date,
                    borrower,
                    position,
                    league,
                    tier,
                    first: None,
                });
            }
            Outreach::Visit { assessed, .. } => {
                self.visits += 1;
                self.assessments += usize::from(assessed);
                self.borrowers.insert(borrower);
            }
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
    pub(super) fn invitation_check(look: LoanLook, check: LoanCheck) {
        if let Some(search) = SEARCHES
            .lock()
            .unwrap()
            .get_mut(&(look.player, look.parent))
        {
            search.check(look, check);
        }
    }

    pub(super) fn registration(player: u32, owner: u32, borrower: u32, key: Pair) {
        if let Some(search) = SEARCHES.lock().unwrap().get_mut(&(player, owner)) {
            search.registered(borrower, key);
        }
    }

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
            let mut searches = SEARCHES.lock().unwrap();
            let search = searches.entry((player, parent)).or_default();
            search.record(look, event);
            if let Outreach::Reply(reason) = event
                && let Some(screen) = search.screen.take()
            {
                let obstacle = screen
                    .first
                    .map_or_else(|| reason.to_string(), |c| format!("{c:?}"));
                println!(
                    "reply {date} {player} {parent} {borrower} {obstacle} {reason} {:?} {} {}",
                    screen.position, screen.league, screen.tier
                );
                return;
            }
        }
        match event {
            Outreach::Screen { .. } => {}
            Outreach::Visit { observer, assessed } => {
                println!("visit {date} {player} {parent} {borrower} {observer} {assessed}");
            }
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
                "outreach {player} {parent} {} {} {} {} {} {} {} {} {} {}",
                search.keeper,
                search.reviews,
                search.borrowers.len(),
                search.contacts,
                search.quotes.len(),
                search.opened,
                search.visits,
                search.assessments,
                search.negotiations.len(),
                search.registrations.len()
            );
        }
    }
}

#[test]
fn a_deferred_pair_keeps_its_first_obstacle_and_separate_outcomes() {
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
    for first in [LoanCheck::WageBudget, LoanCheck::Unassessed] {
        search.record(
            look,
            Outreach::Screen {
                position: PlayerPositionType::Goalkeeper,
                league: 99,
                tier: 3,
            },
        );
        search.check(look, LoanCheck::Evaluated);
        search.check(look, first);
        search.check(look, LoanCheck::Unassessed);
        search.record(look, Outreach::Reply("no_evidence"));
        let screen = search.screen.take().unwrap();
        assert_eq!(
            (screen.date, screen.first, screen.tier),
            (look.date, Some(first), 3)
        );
        look.date = look.date.succ_opt().unwrap();
    }
    search.record(
        look,
        Outreach::Visit {
            observer: 5,
            assessed: true,
        },
    );
    assert!(search.negotiations.is_empty());
    look.deal = Some((77, 12));
    for _ in 0..2 {
        search.check(look, LoanCheck::Opened);
        search.registered(3, (77, 12));
    }
    assert_eq!(
        (
            search.contacts,
            search.borrowers.len(),
            search.visits,
            search.assessments
        ),
        (2, 1, 1, 1)
    );
    assert_eq!(
        (search.negotiations.len(), search.registrations.len()),
        (1, 1)
    );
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
