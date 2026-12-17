use super::counts::Counts;
use chrono::NaiveDate;
use simulator_core::transfers::deal::{
    NegotiationRejectionReason, NegotiationStatus, TransferNegotiation, TransferOffer,
};
use simulator_core::transfers::loan::observation::{LoanCheck, LoanReview};
use std::collections::BTreeMap;

type Id = (u32, u32);

#[derive(Default)]
pub(super) struct Talks(BTreeMap<Id, Talk>);

#[derive(Default)]
struct Talk {
    route: Option<String>,
    last: String,
    agreed: Option<NaiveDate>,
    failed: bool,
    receipt: bool,
    package: String,
    version: usize,
}

impl Talk {
    fn reason(reason: Option<&NegotiationRejectionReason>) -> String {
        reason.map_or_else(|| "unknown".to_owned(), |r| format!("{r:?}"))
    }

    fn offer(&mut self, o: &TransferOffer, version: usize) -> bool {
        let terms = o.personal_terms.as_ref();
        let package = format!(
            "{} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            o.base_fee.amount,
            o.loan_duration_months,
            o.loan_future_fee(),
            terms.and_then(|t| t.loan_end),
            terms.and_then(|t| t.playing_time.as_ref()),
            terms.and_then(|t| t.borrower_wage),
            terms.and_then(|t| t.loan_match_fee),
            terms.and_then(|t| t.loan_min_appearances),
            terms.and_then(|t| t.loan_expected_fixtures),
            terms.and_then(|t| t.placement_request),
            terms.and_then(|t| t.loan_start_bonus),
            terms.and_then(|t| t.home_share),
            terms.and_then(|t| t.loan_job)
        );
        if self.version == version && package == self.package {
            return false;
        }
        self.version = version;
        self.package = package;
        true
    }

    fn state(
        &self,
        status: &NegotiationStatus,
        reason: Option<&NegotiationRejectionReason>,
    ) -> &'static str {
        if self.receipt {
            return "registered";
        }
        if self.failed {
            return "delivery_failed";
        }
        match status {
            NegotiationStatus::Expired => "expired",
            NegotiationStatus::Pending | NegotiationStatus::Countered => "open",
            NegotiationStatus::Accepted => "agreed",
            NegotiationStatus::Rejected if self.agreed.is_some() => "agreement_withdrawn",
            NegotiationStatus::Rejected
                if reason == Some(&NegotiationRejectionReason::SquadNoLongerNeedsHim) =>
            {
                "withdrawn"
            }
            NegotiationStatus::Rejected => "refused",
        }
    }
}

impl Talks {
    pub fn install() {
        assert!(LoanReview::install(Self::review));
    }

    fn review(r: LoanReview) {
        let (party, reason) = r
            .decisive()
            .map_or(("none", "none".to_owned()), |(party, reason)| {
                (party, format!("{reason:?}"))
            });
        println!(
            "review {} {} {} {} {} {} {} {:?} {:?} {:?} {} {} {:?} {:?} {:?} {:?} {}",
            r.date,
            r.market,
            r.id,
            r.version,
            r.player,
            r.owner,
            r.buyer,
            r.phase,
            r.offered,
            r.registration,
            party,
            reason,
            r.charges,
            r.parent,
            r.role,
            r.capacity,
            r.completion
        );
    }

    pub fn decisions(&mut self) {
        for (look, check) in Counts::deals() {
            let key = look.deal.unwrap();
            let talk = self.0.entry(key).or_default();
            match check {
                LoanCheck::Opened => talk.route = Some(format!("{:?}", look.route)),
                LoanCheck::Agreed => talk.agreed = Some(look.date),
                LoanCheck::DeliveryFailed => talk.failed = true,
                _ => println!(
                    "decision {} {} {} {} {} {} {check:?}",
                    look.date, key.0, key.1, look.player, look.parent, look.borrower
                ),
            }
        }
    }
    pub fn register(&mut self, key: Id) {
        let t = self.0.entry(key).or_default();
        assert!(!t.failed && !t.receipt, "duplicate or failed {key:?}");
        t.receipt = true;
    }
    pub fn read(&mut self, market: u32, n: &TransferNegotiation, day: NaiveDate) {
        let talk = self.0.entry((market, n.id)).or_default();
        let state = talk.state(&n.status, n.rejection_reason.as_ref());
        if !n.status.is_active() && talk.last.starts_with(state) {
            return;
        }
        let reason = Talk::reason(n.rejection_reason.as_ref());
        let phase = format!("{:?}", n.phase);
        let phase = phase.split_whitespace().next().unwrap();
        let row = format!("{state} {phase} {reason}");
        let o = &n.current_offer;
        let changed = talk.offer(o, n.counter_offers.len());
        if talk.last == row && !changed {
            return;
        }
        let route = talk
            .route
            .as_deref()
            .unwrap_or(if n.selling_country_id.is_some() {
                "ShortlistForeign"
            } else {
                "Shortlist"
            });
        if changed {
            println!(
                "terms {day} {market} {} {} {} {} {} {}",
                n.id, n.player_id, n.selling_club_id, n.buying_club_id, talk.version, talk.package
            );
        }
        let terms = o.personal_terms.as_ref();
        let wage = terms.and_then(|t| t.borrower_wage);
        let role = terms.and_then(|t| t.playing_time.as_ref());
        let share = role.map(|r| r.share);
        let job = role.map(|r| r.position);
        let home = terms.and_then(|t| t.home_share);
        println!(
            "talk {day} {market} {} {} {} {} {} {route} {row} {} {} {wage:?} {job:?} {share:?} {home:?} {:?} {}",
            n.id,
            n.created_date,
            n.player_id,
            n.selling_club_id,
            n.buying_club_id,
            n.reason.key,
            o.base_fee.amount,
            talk.agreed,
            talk.version
        );
        talk.last = row;
    }
    pub fn finish(&self) {
        let receipts = self.0.values().filter(|t| t.receipt).count();
        let unregistered = self
            .0
            .values()
            .filter(|t| t.last.starts_with("agreed"))
            .count();
        println!("reconcile {} {receipts} {unregistered}", self.0.len());
        assert!(
            self.0
                .values()
                .all(|t| t.receipt == t.last.starts_with("registered"))
        );
    }
}

#[test]
fn revised_terms_are_visible_without_a_phase_change_or_a_known_refusal() {
    use simulator_core::shared::{Currency, CurrencyValue};
    let day = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    let mut offer = TransferOffer::new(CurrencyValue::new(5000., Currency::Usd), 1, day);
    let mut talk = Talk::default();
    assert!(talk.offer(&offer, 0));
    assert!(!talk.offer(&offer, 0));
    offer.base_fee.amount = 0.;
    assert!(talk.offer(&offer, 1));
    assert!(!talk.offer(&offer, 1));
    assert!(talk.offer(&offer, 2));
    assert_eq!(talk.version, 2);
    assert_eq!(Talk::reason(None), "unknown");
    assert_eq!(talk.state(&NegotiationStatus::Rejected, None), "refused");
    assert_eq!(talk.state(&NegotiationStatus::Pending, None), "open");
}

#[test]
fn agreement_alone_is_not_delivery_and_ids_are_local() {
    use NegotiationStatus::*;
    let mut talks = Talks::default();
    let day = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    let mut states = Vec::new();
    for (key, status, failed) in [
        ((1, 1), Accepted, false),
        ((2, 1), Rejected, true),
        ((1, 2), Pending, false),
        ((1, 3), Rejected, false),
        ((1, 4), Expired, false),
    ] {
        let t = talks.0.entry(key).or_default();
        if failed || status == Accepted {
            t.agreed = Some(day);
        }
        t.failed = failed;
        if status == Accepted {
            assert_eq!(t.state(&status, None), "agreed");
            talks.register(key);
        }
        let t = talks.0.get_mut(&key).unwrap();
        t.last = t.state(&status, None).to_owned();
        states.push(t.last.clone());
    }
    assert_eq!(
        states,
        [
            "registered",
            "delivery_failed",
            "open",
            "refused",
            "expired"
        ]
    );
    assert_eq!(talks.0.values().filter(|t| t.receipt).count(), 1);
    talks.finish();
}
