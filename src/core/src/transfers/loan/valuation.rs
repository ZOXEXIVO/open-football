//! The owner's price basis stays fixed for one registration.
use super::LoanPipeline;
use crate::club::player::model::registration::LoanSpellId;
use crate::transfers::deal::TransferNegotiation;
use crate::transfers::value::PlayerValuationCalculator;
use crate::utils::FormattingUtils;
use crate::{Club, Country, Player};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LoanOpening {
    pub date: NaiveDate,
    amount: f64,
    league: u16,
    club: u16,
    price_level: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoanValuation {
    pub spell: LoanSpellId,
    pub opening: f64,
    pub current: f64,
}

impl LoanOpening {
    pub(crate) fn read(country: &Country, owner: &Club, p: &Player, date: NaiveDate) -> Self {
        let (league, club) = PlayerValuationCalculator::seller_context(country, owner);
        let mut basis = Self {
            date,
            league,
            club,
            price_level: country.settings.pricing.price_level,
            amount: 0.0,
        };
        basis.amount = basis.assess(p, date);
        basis
    }

    fn assess(&self, p: &Player, date: NaiveDate) -> f64 {
        FormattingUtils::round_fee(LoanPipeline::assessment_value(
            p,
            date,
            self.price_level,
            self.league,
            self.club,
        ))
    }

    pub(crate) fn register(self, p: &mut Player, borrower: u32) {
        let Some(spell) = p.loan_spell_id(borrower) else {
            return;
        };
        let performance = p
            .happiness
            .loan_performance
            .get_or_insert_with(Default::default);
        if performance.opening.is_none_or(|(id, _)| id != spell) {
            performance.opening = Some((spell, self));
        }
    }
}

impl LoanValuation {
    pub(crate) fn read(p: &Player, spell: LoanSpellId, date: NaiveDate) -> Option<Self> {
        let (active, basis) = p.happiness.loan_performance.as_deref()?.opening?;
        if active != spell
            || p.loan_spell_id(spell.borrower) != Some(spell)
            || basis.date > date
            || date >= spell.expires
        {
            return None;
        }
        Some(Self {
            spell,
            opening: basis.amount,
            current: basis.assess(p, date),
        })
    }

    pub(crate) fn appreciated(self, spell: LoanSpellId) -> bool {
        self.spell == spell
            && self.opening > 0.0
            && self.current.is_finite()
            && self.current > self.opening
    }

    pub(crate) fn qualifies(self, spell: LoanSpellId, fee: f64) -> bool {
        self.appreciated(spell) && fee.is_finite() && fee >= self.current
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoanFeeReview {
    pub date: NaiveDate,
    pub value: LoanValuation,
    pub fee: f64,
    pub mandatory: bool,
}

impl TransferNegotiation {
    pub(crate) fn review_loan_fee(&mut self, value: Option<LoanValuation>, date: NaiveDate) {
        let fee = self.current_offer.base_fee.amount;
        self.loan_fee_review = value.and_then(|value| {
            let purchase = self.after_loan.as_deref()?;
            (value.spell == purchase.id.spell && !self.is_loan).then(|| {
                Box::new(LoanFeeReview {
                    date,
                    value,
                    fee,
                    mandatory: value.qualifies(purchase.id.spell, fee),
                })
            })
        });
    }

    pub(crate) fn must_accept_fee(&self) -> bool {
        self.loan_fee_review.as_ref().is_some_and(|r| {
            r.mandatory
                && self
                    .after_loan
                    .as_ref()
                    .is_some_and(|p| p.id.spell == r.value.spell)
                && self.current_offer.base_fee.amount == r.fee
                && !self.is_loan
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerClubContract;
    use crate::PlayerStatusType;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
    use chrono::Duration;

    #[test]
    fn only_a_new_registration_replaces_the_owner_basis() {
        let start = TestDate::on(2026, 1, 10);
        let next = TestDate::on(2026, 8, 2);
        let owner = TestClub::new(1).reputation(5500).build();
        let c = TestCountry::new(1).clubs(vec![owner]).build();
        let mut p = TestPlayer::new(48)
            .on(start)
            .age(19)
            .proven()
            .contract_until(100_000, start + Duration::days(1200))
            .build();
        let baseline = LoanOpening::read(&c, &c.clubs[0], &p, start);
        p.contract_loan = Some(
            PlayerClubContract::new_loan(5_000, start + Duration::days(360), 1, 10, 2)
                .starting_on(start),
        );
        let spell = p.loan_spell_id(2).unwrap();
        assert!(LoanValuation::read(&p, spell, start).is_none());
        baseline.register(&mut p, 2);
        let first = LoanValuation::read(&p, spell, start).unwrap();
        assert_eq!(first.opening, first.current);
        p.statuses.add(start, PlayerStatusType::Loa);
        p.statuses.add(start, PlayerStatusType::Lst);
        p.contract_loan.as_mut().unwrap().salary = 90_000;
        p.player_attributes.current_ability = 199;
        p.player_attributes.potential_ability = 200;
        assert_eq!(LoanValuation::read(&p, spell, start), Some(first));
        let later = LoanOpening::read(&c, &c.clubs[0], &p, next);
        later.register(&mut p, 2);
        assert_eq!(
            LoanValuation::read(&p, spell, next).unwrap().opening,
            first.opening
        );
        assert!(LoanValuation::read(&p, p.loan_spell_id(3).unwrap(), next).is_none());
        p.begin_registration();
        let renewed = p.loan_spell_id(2).unwrap();
        assert!(LoanValuation::read(&p, spell, next).is_none());
        assert!(LoanValuation::read(&p, renewed, next).is_none());
        later.register(&mut p, 2);
        let value = LoanValuation::read(&p, renewed, next).unwrap();
        assert_eq!(value.opening, later.amount);
        for opening in [0.0, -1.0, value.current, value.current + 1.0] {
            assert!(!LoanValuation { opening, ..value }.qualifies(renewed, 1e9));
        }
    }
}
