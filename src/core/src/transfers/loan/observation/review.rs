//! Keep observations separate from market decisions. Repeated reads do not
//! consume a draw or reserve a place.
use crate::Country;
use chrono::NaiveDate;
#[cfg(any(feature = "career-census", test))]
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoanPhase {
    Offer,
    Club,
    Personal,
    Medical,
    Registration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoanCondition {
    Pass,
    Pending,
    Unknown,
    Charges,
    Control,
    Support,
    Deadline,
    Listing,
    Cover,
    Consent,
    Expired,
    Preference,
    Requirement,
    Position,
    Slot,
    Duty,
    Fixtures,
    Forecast,
    Projection,
    Commitment,
    Squad,
    ForeignLimit,
    Fee,
    Wage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoanReview {
    pub date: NaiveDate,
    pub phase: LoanPhase,
    pub completion: NaiveDate,
    pub market: u32,
    pub id: u32,
    pub version: usize,
    pub player: u32,
    pub owner: u32,
    pub buyer: u32,
    pub offered: Option<u32>,
    pub registration: Option<u32>,
    pub charges: LoanCondition,
    pub parent: LoanCondition,
    pub role: LoanCondition,
    pub capacity: LoanCondition,
}

#[cfg(any(feature = "career-census", test))]
static REVIEWS: OnceLock<fn(LoanReview)> = OnceLock::new();

impl LoanReview {
    #[cfg(any(feature = "career-census", test))]
    pub fn install(observer: fn(Self)) -> bool {
        REVIEWS.set(observer).is_ok()
    }

    pub(crate) fn offer(country: &Country, id: u32, day: NaiveDate) {
        #[cfg(any(feature = "career-census", test))]
        if let Some(record) = REVIEWS.get()
            && let Some(n) = country.transfer_market.negotiations.get(&id)
            && n.is_loan
        {
            record(Self::read(
                country,
                n,
                day,
                day,
                LoanPhase::Offer,
                n.selling_country_id.is_none().then_some(country),
            ));
        }
        #[cfg(not(any(feature = "career-census", test)))]
        let _ = (country, id, day);
    }

    pub(crate) fn record(self) {
        #[cfg(any(feature = "career-census", test))]
        if let Some(record) = REVIEWS.get() {
            record(self);
        }
    }

    pub fn decisive(&self) -> Option<(&'static str, LoanCondition)> {
        self.veto().map(|(_, party, reason)| (party, reason))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfers::deal::{TransferNegotiation, TransferOffer};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate};
    use crate::utils::random::engine::RandomEngine;

    #[test]
    fn checks_keep_independent_evidence_and_never_fill_in_a_foreign_decision() {
        let _seed = RandomEngine::hold_seed_for_test(17);
        let day = TestDate::today();
        let country = TestCountry::new(1)
            .clubs(vec![TestClub::new(2).build()])
            .build();
        let mut n = TransferNegotiation::new(
            9,
            77,
            0,
            1,
            2,
            TransferOffer::default(),
            day,
            0.4,
            0.4,
            24,
            0.5,
        );
        n.is_loan = true;
        n.selling_country_id = Some(3);
        n.counter_offers.push(n.current_offer.clone());
        let before = n.status.clone();
        let first = LoanReview::read(&country, &n, day, day, LoanPhase::Personal, None);
        assert_eq!((first.market, first.id, first.version), (1, 9, 1));
        assert_eq!(first.parent, LoanCondition::Pending);
        assert_eq!((first.registration, first.offered), (None, None));
        assert_eq!(first.role, LoanCondition::Unknown);
        let mut last = LoanReview::read(&country, &n, day, day, LoanPhase::Registration, None);
        last.role = LoanCondition::Fixtures;
        assert_eq!(last.decisive(), Some(("parent", LoanCondition::Control)));
        last.charges = LoanCondition::Charges;
        assert_eq!(last.decisive(), Some(("terms", LoanCondition::Charges)));
        assert_eq!(last.role, LoanCondition::Fixtures);
        assert_eq!(n.status, before);
        let draw = |inspect| {
            RandomEngine::with_country_stream(42, || {
                if inspect {
                    assert_eq!(
                        first,
                        LoanReview::read(&country, &n, day, day, LoanPhase::Personal, None)
                    );
                }
                RandomEngine::gen_f64()
            })
        };
        assert_eq!(draw(true), draw(false));
    }
}
