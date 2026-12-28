use super::ClubFinances;
use crate::transfers::market::{ClauseTrigger, PendingTransferClause};
use chrono::{Datelike, NaiveDate};

/// A player can return to the same club. Keep each registration separate,
/// including amounts outstanding after the player has been sold.
#[derive(Clone, Debug)]
pub struct RegistrationCost {
    pub player: u32,
    pub signed: NaiveDate,
    pub guaranteed: i64,
    pub months: u32,
    pub upfront: i64,
    pub outstanding: i64,
    pub book_value: i64,
    pub disposal: Option<Disposal>,
}

#[derive(Clone, Copy, Debug)]
pub struct Disposal {
    pub date: NaiveDate,
    pub proceeds: i64,
    pub written_off: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct RegistrationPayment {
    pub player: u32,
    pub signed: Option<NaiveDate>,
    pub date: NaiveDate,
    pub clause: u32,
    pub occurrence: u8,
    pub amount: i64,
    pub conditional: bool,
}

#[derive(Clone, Default, Debug)]
pub struct RegistrationLedger {
    pub purchases: Vec<RegistrationCost>,
    pub payments: Vec<RegistrationPayment>,
    pub last_month: Option<(i32, u32)>,
}

impl ClubFinances {
    pub fn outstanding_transfer_debt(&self) -> i64 {
        self.registrations
            .purchases
            .iter()
            .map(|r| r.outstanding)
            .sum()
    }

    pub fn buy_registration(
        &mut self,
        player: u32,
        date: NaiveDate,
        fee: f64,
        upfront: f64,
        years: u8,
    ) {
        let fee = fee.max(0.0).round() as i64;
        if fee == 0
            || self
                .registrations
                .purchases
                .iter()
                .any(|r| r.player == player && r.signed == date)
        {
            return;
        }
        let paid = (upfront.round() as i64).clamp(0, fee);
        let index = self.registrations.purchases.len();
        self.registrations.purchases.push(RegistrationCost {
            player,
            signed: date,
            guaranteed: fee,
            upfront: paid,
            outstanding: fee - paid,
            book_value: fee,
            disposal: None,
            months: 12 * u32::from(years.max(1)),
        });
        if let Some(budget) = &mut self.transfer_budget {
            budget.amount = (budget.amount - fee as f64).max(0.0);
        }
        self.book_purchase(fee as f64, paid as f64, years, Some(index));
    }

    pub(super) fn dispose_registration(&mut self, player: u32, date: NaiveDate, proceeds: i64) {
        let Some((index, cost)) = self
            .registrations
            .purchases
            .iter_mut()
            .enumerate()
            .rev()
            .find(|(_, r)| r.player == player && r.signed <= date && r.disposal.is_none())
        else {
            return;
        };
        cost.disposal = Some(Disposal {
            date,
            proceeds,
            written_off: cost.book_value,
        });
        self.balance.push_expense_amortization(cost.book_value);
        cost.book_value = 0;
        self.transfer_obligations
            .retain(|stream| stream.purchase != Some(index));
    }

    pub(crate) fn pay_clause(&mut self, clause: &PendingTransferClause, date: NaiveDate) -> bool {
        let ledger = &mut self.registrations;
        if ledger.payments.iter().any(|payment| {
            payment.clause == clause.id
                && payment.player == clause.player_id
                && payment.signed == clause.created_on
                && payment.occurrence == clause.fires_so_far
        }) {
            return false;
        }
        let amount = clause.amount.round() as i64;
        let conditional = !matches!(clause.trigger, ClauseTrigger::Installment { .. });
        ledger.payments.push(RegistrationPayment {
            player: clause.player_id,
            signed: clause.created_on,
            date,
            clause: clause.id,
            occurrence: clause.fires_so_far,
            amount,
            conditional,
        });
        if conditional || clause.is_loan {
            // Contingent consideration becomes an expense when earned.
            self.balance.push_outcome(amount);
        } else {
            if let Some(purchase) = ledger
                .purchases
                .iter_mut()
                .rev()
                .find(|r| r.player == clause.player_id && Some(r.signed) == clause.created_on)
            {
                purchase.outstanding = purchase.outstanding.saturating_sub(amount).max(0);
            }
            self.balance.push_cash_outflow(amount);
        }
        if !clause.is_loan {
            self.season_fees.paid += amount as f64;
        }
        true
    }

    pub fn recognize_month(&mut self, date: NaiveDate) -> i64 {
        let key = (date.year(), date.month());
        if self
            .registrations
            .last_month
            .is_some_and(|prev| prev >= key)
        {
            return 0;
        }
        self.registrations.last_month = Some(key);
        self.tick_amortization()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfers::market::TransferMarket;

    #[test]
    fn three_annual_debits_clear_the_exact_registration_balance() {
        let signed = NaiveDate::from_ymd_opt(2026, 8, 24).unwrap();
        for deferred in [1_100_000, 1_400_000, 1_000_000] {
            let mut finance = ClubFinances::new(10_000_000, Vec::new());
            let mut market = TransferMarket::new();
            let total = deferred + 500_000;
            finance.buy_registration(7, signed, total as f64, 500_000.0, 3);
            market.schedule_installments(1851, 1854, 7, deferred as f64, 3, signed);
            let mut seller_receipts = 500_000;
            for year in 2027..=2029 {
                let today = signed.with_year(year).unwrap();
                let due = market.drain_due_installments(today);
                assert_eq!(due.len(), 1);
                assert_eq!(due[0].amount.fract(), 0.0);
                assert!(finance.pay_clause(&due[0], today));
                seller_receipts += due[0].amount as i64;
                let paid: i64 = finance
                    .registrations
                    .payments
                    .iter()
                    .map(|p| p.amount)
                    .sum();
                assert_eq!(deferred, paid + finance.outstanding_transfer_debt());
            }
            assert_eq!(seller_receipts, total);
            assert_eq!(finance.balance.balance, 10_000_000 - total);
            assert_eq!(finance.outstanding_transfer_debt(), 0);
        }
    }

    #[test]
    fn twelve_million_over_three_years_is_four_in_cash_and_four_in_first_year_expense() {
        let mut finance = ClubFinances::new(20_000_000, Vec::new());
        let signed = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let today = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        for _ in 0..2 {
            finance.buy_registration(7, signed, 12_000_000.0, 4_000_000.0, 3);
        }
        assert_eq!(finance.season_fees.committed, 12_000_000.0);
        assert_eq!(finance.registrations.purchases[0].outstanding, 8_000_000);
        for month in 1..=12 {
            let when = NaiveDate::from_ymd_opt(2026, month, 1).unwrap();
            finance.recognize_month(when);
            assert_eq!(finance.recognize_month(when), 0);
        }
        assert_eq!(finance.balance.expense_amortization, 4_000_000);
        assert_eq!(finance.balance.balance, 16_000_000);
        let mut clause = PendingTransferClause {
            is_loan: false,
            id: 1,
            buying_club_id: 10,
            selling_club_id: 20,
            player_id: 7,
            trigger: ClauseTrigger::Installment {
                scheduled_date: today,
            },
            amount: 4_000_000.0,
            max_fires: 1,
            fires_so_far: 1,
            expires_on: None,
            created_on: Some(signed),
        };
        finance.season_fees.reset();
        assert!(finance.pay_clause(&clause, today));
        assert!(!finance.pay_clause(&clause, today));
        assert_eq!(finance.balance.balance, 12_000_000);
        assert_eq!(finance.registrations.purchases[0].outstanding, 4_000_000);
        assert_eq!(finance.season_fees.committed, 0.0);
        clause.id = 2;
        clause.trigger = ClauseTrigger::Promotion;
        clause.amount = 100_000.0;
        assert!(finance.pay_clause(&clause, today));
        assert_eq!(finance.balance.outcome, 4_100_000);
        finance.record_player_sale(7, today, 10_000_000, 0);
        let asset = &finance.registrations.purchases[0];
        assert_eq!(asset.disposal.unwrap().written_off, 8_000_000);
        assert_eq!(asset.outstanding, 4_000_000);
        assert_eq!(finance.tick_amortization(), 0);
    }
}
