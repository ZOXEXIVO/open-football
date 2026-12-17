use super::LoanAudit;
use chrono::{Datelike, NaiveDate};
use simulator_core::club::player::mind::objective::Action;
use simulator_core::transfers::deal::NegotiationStatus;
use simulator_core::transfers::loan::LoanFeeReview;
use simulator_core::transfers::loan::observation::{LoanCheck, LoanLook, Outreach};
use simulator_core::transfers::pipeline::{LoanOutReason, LoanOutStatus};
use simulator_core::transfers::{TransferListingOrigin, TransferListingType};
use simulator_core::{Country, PlayerPositionType, TeamType};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

type Pair = (u32, u32);

#[derive(Default)]
pub(super) struct Reviews {
    last: HashMap<Pair, OwnerView>,
    sales: HashMap<Pair, NegotiationStatus>,
    fees: HashMap<Pair, LoanFeeReview>,
}

#[derive(Default)]
struct Public {
    loan: Option<NaiveDate>,
    sale: Option<(NaiveDate, TransferListingOrigin)>,
    reason: Option<String>,
}

#[derive(PartialEq)]
struct OwnerView {
    squad: TeamType,
    role: PlayerPositionType,
    blocked: bool,
    away: bool,
    search: Option<(LoanOutReason, LoanOutStatus)>,
    loan: Option<NaiveDate>,
    private: bool,
    sale: Option<(NaiveDate, TransferListingOrigin)>,
    reason: Option<String>,
    agreed: bool,
    aim: Option<(Action, NaiveDate)>,
}

impl Reviews {
    pub(super) fn observe(&mut self, country: &Country, day: NaiveDate, opening: bool) {
        let market = &country.transfer_market;
        let mut listings = HashMap::<Pair, Public>::new();
        for l in market
            .listings
            .iter()
            .filter(|l| l.status.is_open() && l.is_seller_advertised())
        {
            let public = listings.entry((l.player_id, l.club_id)).or_default();
            if l.is_live_sale() {
                public.sale = Some((l.listed_date, l.origin));
                public.reason.clone_from(&l.reason);
            } else if l.listing_type == TransferListingType::Loan {
                public.loan = Some(l.listed_date);
            }
        }
        for n in market.negotiations.values().filter(|n| !n.is_loan) {
            let key = (country.id, n.id);
            if let Some(review) = n.loan_fee_review.as_deref()
                && self.fees.get(&key) != Some(review)
            {
                self.fees.insert(key, *review);
                let reason = if review.mandatory {
                    "appreciated"
                } else {
                    "ordinary"
                };
                println!(
                    "fee {} {} {} {} {} {} {} {} {} {reason}",
                    review.date,
                    n.player_id,
                    n.selling_club_id,
                    n.buying_club_id,
                    country.id,
                    n.id,
                    review.value.opening,
                    review.value.current,
                    review.fee
                );
            }
            if self.sales.get(&key) != Some(&n.status) {
                self.sales.insert(key, n.status.clone());
                println!(
                    "purchase {day} {} {} {} {} {} {:?} {}",
                    key.0,
                    key.1,
                    n.player_id,
                    n.selling_club_id,
                    n.buying_club_id,
                    n.status,
                    n.current_offer.base_fee.amount
                );
            }
        }
        for club in &country.clubs {
            for team in club.teams.iter() {
                for p in team.players.iter() {
                    let owner = p
                        .contract_loan
                        .as_ref()
                        .and_then(|c| c.loan_from_club_id)
                        .unwrap_or(club.id);
                    let key = (p.id, owner);
                    let public = listings.get(&key);
                    let plan = &club.transfer_plan;
                    let home = &p.mind.career.history.home;
                    let view = OwnerView {
                        squad: team.team_type,
                        role: p.position(),
                        blocked: owner == club.id
                            && team.team_type != TeamType::Main
                            && home.club == owner
                            && home.cause.is_some()
                            && !home.internal,
                        away: owner != club.id,
                        search: plan
                            .loan_out_candidates
                            .iter()
                            .find(|c| c.player_id == p.id && owner == club.id)
                            .map(|c| (c.reason, c.status.clone())),
                        loan: public.and_then(|l| l.loan),
                        private: owner == club.id && plan.is_marketed(p.id),
                        sale: public.and_then(|l| l.sale),
                        reason: public.and_then(|l| l.reason.clone()),
                        agreed: p.move_is_agreed(),
                        aim: p.mind.career.objective.map(|a| (a.action, a.review)),
                    };
                    if opening
                        || (day.month() == 8 && day.day() == 1)
                        || self.last.get(&key) != Some(&view)
                    {
                        let sale = view.sale.map_or("none", |(_, origin)| match origin {
                            TransferListingOrigin::PlayerAsked => "request",
                            _ => "club",
                        });
                        let reason = view.reason.as_deref().unwrap_or(sale);
                        println!(
                            "owner {day} {} {owner} {:?} {:?} {} {} {:?} {} {} {sale} {reason} {} {:?} {:?}",
                            p.id,
                            view.squad,
                            view.role,
                            view.blocked,
                            view.away,
                            view.search.as_ref().map(|r| r.0),
                            view.loan.is_some(),
                            view.private,
                            view.agreed,
                            view.aim.map(|a| a.0),
                            view.aim.map(|a| a.1)
                        );
                        self.last.insert(key, view);
                    }
                }
            }
        }
    }
}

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
    outcome: Option<(NaiveDate, &'static str)>,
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
            Outreach::Plan { grounds, .. } | Outreach::LeadEnded(grounds) => {
                self.outcome = Some((look.date, grounds));
            }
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
            Outreach::Review { keeper, reason, .. } => {
                self.outcome = Some((look.date, reason));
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
                    "booked" | "scouting" | "no_evidence" | "alternative" | "opened" | "declined"
                ) {
                    self.contacts += 1;
                    self.borrowers.insert(borrower);
                }
                if self.pending.take() == Some((look.date, borrower)) && reason == "opened" {
                    self.opened += 1;
                }
            }
            Outreach::Paid { .. } | Outreach::Preference { .. } | Outreach::Package { .. } => {}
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
            Outreach::Preference {
                consent,
                owner_allows_alternatives,
                position,
                minimum_pct,
                review,
            } => {
                println!(
                    "preference {date} {player} {parent} {position:?} {minimum_pct} {review} {owner_allows_alternatives} {consent:?}"
                );
            }
            Outreach::Package {
                market,
                fee,
                salary,
                wage,
                charge,
                forecast_pct,
                end,
            } => {
                println!(
                    "package {date} {player} {parent} {borrower} {market} {fee} {salary} {wage:?} {charge:?} {forecast_pct} {end}"
                );
            }
            Outreach::Plan {
                squad,
                position,
                action,
                alternative,
                player_review,
                decision,
                grounds,
                next,
            } => {
                println!(
                    "plan {date} {player} {parent} {squad:?} {position:?} {action:?} {alternative:?} {player_review:?} {decision} {grounds} {next:?}"
                );
            }
            Outreach::LeadEnded(reason) => {
                println!("lapsed {date} {player} {parent} {borrower} {reason}");
            }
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
fn decisions_without_watchers_have_distinct_dates_and_grounds() {
    use simulator_core::transfers::loan::observation::LoanRoute;
    let day = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
    let mut look = LoanLook {
        date: day,
        route: LoanRoute::Invitation,
        player: 11,
        parent: 8,
        borrower: 0,
        request: None,
        deal: None,
    };
    let mut search = Search::default();
    let events = [
        Outreach::Plan {
            squad: TeamType::Main,
            position: PlayerPositionType::Goalkeeper,
            action: Some(Action::Move),
            alternative: Some(Action::SeekPlacement),
            player_review: Some(day),
            decision: "retain",
            grounds: "cover",
            next: day.succ_opt(),
        },
        Outreach::Review {
            keeper: true,
            jobs: 0,
            reason: "no_opening",
        },
        Outreach::LeadEnded("expired"),
    ];
    for (event, reason) in events.into_iter().zip(["cover", "no_opening", "expired"]) {
        search.record(look, event);
        assert_eq!(search.outcome, Some((look.date, reason)));
        assert!(search.borrowers.is_empty());
        look.date = look.date.succ_opt().unwrap();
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
