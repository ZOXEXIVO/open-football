//! Observers see the same inputs as the decision. There is no replay of a
//! negotiation or second draw, even when a wage round changes the offer.
use super::{MoveTerms, TransferMoveAssessment};
use crate::Country;
use crate::transfers::deal::TransferNegotiation;
use crate::transfers::loan::agreement::AgreementInputs;
use crate::transfers::loan::observation::{LoanCheck, LoanLook};
use crate::transfers::pipeline::PlayerSummary;
use chrono::NaiveDate;
use std::sync::OnceLock;

pub enum Decision<'a> {
    Approach {
        date: NaiveDate,
        market: u32,
        buyer: u32,
        target: &'a PlayerSummary,
        terms: MoveTerms,
        assessment: TransferMoveAssessment,
    },
    Placement(LoanLook, &'a AgreementInputs, LoanCheck),
    Negotiation {
        date: NaiveDate,
        market: u32,
        talk: &'a TransferNegotiation,
        round: Option<u8>,
        previous_wage: Option<u32>,
    },
}

static OBSERVER: OnceLock<fn(Decision<'_>)> = OnceLock::new();

impl Decision<'_> {
    pub fn install(record: fn(Decision<'_>)) -> bool {
        OBSERVER.set(record).is_ok()
    }

    pub(crate) fn record(self) {
        if let Some(record) = OBSERVER.get() {
            record(self);
        }
    }

    pub(crate) fn resolved(
        country: &Country,
        id: u32,
        day: NaiveDate,
        round: Option<u8>,
        wage: Option<u32>,
    ) {
        if let Some(record) = OBSERVER.get()
            && let Some(talk) = country.transfer_market.negotiations.get(&id)
        {
            record(Decision::Negotiation {
                date: day,
                market: country.id,
                talk,
                round,
                previous_wage: wage,
            });
        }
    }
}
