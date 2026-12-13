use super::counts::Counts;
use chrono::NaiveDate;
use simulator_core::transfers::deal::{
    NegotiationRejectionReason, NegotiationStatus, TransferNegotiation,
};
use simulator_core::transfers::loan::observation::LoanCheck;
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
}

impl Talk {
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
        let reason = n
            .rejection_reason
            .as_ref()
            .map_or_else(|| "unknown".to_owned(), |r| format!("{r:?}"));
        let phase = format!("{:?}", n.phase);
        let phase = phase.split_whitespace().next().unwrap();
        let row = format!("{state} {phase} {reason}");
        if talk.last == row {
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
        let o = &n.current_offer;
        let terms = o.personal_terms.as_ref();
        let wage = terms.and_then(|t| t.borrower_wage);
        let role = terms.and_then(|t| t.playing_time.as_ref());
        let share = role.map(|r| r.share);
        let job = role.map(|r| r.position);
        let home = terms.and_then(|t| t.home_share);
        println!(
            "talk {day} {market} {} {} {} {} {} {route} {row} {} {} {wage:?} {job:?} {share:?} {home:?} {:?}",
            n.id,
            n.created_date,
            n.player_id,
            n.selling_club_id,
            n.buying_club_id,
            n.reason.key,
            o.base_fee.amount,
            talk.agreed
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
