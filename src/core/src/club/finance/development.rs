use crate::PathwayStage;
use crate::club::board::mandate::SigningMandate;
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

#[derive(Clone, Copy, Debug)]
pub struct DevelopmentReturnReview {
    pub day: NaiveDate,
    pub borrower: u32,
    pub stage: PathwayStage,
    pub home_share: f32,
    pub outside_target: Option<u32>,
    pub covered_request: Option<u32>,
    pub bid: Option<(u32, i64)>,
}

/// Cash flows for one period of ownership. A sold player can still earn an instalment or sell-on.
#[derive(Clone, Debug)]
pub struct DevelopmentHolding {
    pub acquired: NaiveDate,
    pub returns: Vec<DevelopmentReturnReview>,
    pub original: SigningMandate,
    pub sold: Option<NaiveDate>,
    pub released: Option<NaiveDate>,
    pub acquisition: Option<i64>,
    pub wages: i64,
    pub agent: i64,
    pub signing_bonus: i64,
    pub loan_fees: i64,
    pub sale_receipts: i64,
    pub sell_on_paid: i64,
    pub sell_on_received: i64,
}

impl DevelopmentHolding {
    pub fn realised_net(&self) -> Option<i64> {
        if self.sold.is_none() && self.released.is_none() {
            return None;
        }
        Some(
            self.sale_receipts + self.loan_fees + self.sell_on_received
                - self.acquisition?
                - self.wages
                - self.agent
                - self.signing_bonus
                - self.sell_on_paid,
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct DevelopmentAccounts {
    pub players: FxHashMap<u32, Vec<DevelopmentHolding>>,
}

impl DevelopmentAccounts {
    /// Recent, settled comparable projects temper the next resale forecast.
    pub(crate) fn resale_confidence(
        &self,
        group: crate::PlayerFieldPositionGroup,
        date: NaiveDate,
    ) -> f64 {
        let mut realised = 0i64;
        let mut forecast = 0i64;
        for spell in self.players.values().flatten() {
            if spell.original.group != group
                || spell
                    .sold
                    .or(spell.released)
                    .is_none_or(|day| !(0..=730).contains(&(date - day).num_days()))
            {
                continue;
            }
            if let (Some(net), Some(appraisal)) =
                (spell.realised_net(), spell.original.prospect_appraisal)
            {
                let expected =
                    (appraisal.expected_receipts - appraisal.expected_cost).round() as i64;
                if expected > 0 {
                    realised = realised.saturating_add(net.clamp(0, expected));
                    forecast = forecast.saturating_add(expected);
                }
            }
        }
        if forecast == 0 {
            1.0
        } else {
            0.4 + 0.6 * realised as f64 / forecast as f64
        }
    }

    pub(crate) fn acquire(
        &mut self,
        player: u32,
        day: NaiveDate,
        original: Option<SigningMandate>,
        upfront: Option<i64>,
        agent: i64,
    ) {
        let Some(original) = original.filter(|m| m.development_objective().is_some()) else {
            return;
        };
        let spells = self.players.entry(player).or_default();
        if spells
            .last()
            .is_some_and(|s| s.sold.is_none() && s.released.is_none())
        {
            return;
        }
        spells.push(DevelopmentHolding {
            acquired: day,
            returns: Vec::new(),
            original,
            sold: None,
            released: None,
            acquisition: upfront,
            wages: 0,
            agent,
            signing_bonus: 0,
            loan_fees: 0,
            sale_receipts: 0,
            sell_on_paid: 0,
            sell_on_received: 0,
        });
    }

    pub(crate) fn active(&mut self, player: u32) -> Option<&mut DevelopmentHolding> {
        self.players
            .get_mut(&player)?
            .last_mut()
            .filter(|s| s.sold.is_none() && s.released.is_none())
    }

    pub(crate) fn sold(&mut self, player: u32, date: NaiveDate, proceeds: i64) {
        if let Some(spell) = self.active(player) {
            spell.sold = Some(date);
            spell.sale_receipts += proceeds;
        }
    }

    pub(crate) fn signing_bonus_paid(&mut self, player: u32, owned_on: NaiveDate, amount: i64) {
        if let Some(spell) = self.players.get_mut(&player).and_then(|spells| {
            spells.iter_mut().rev().find(|s| {
                s.acquired <= owned_on && s.sold.or(s.released).is_none_or(|end| owned_on <= end)
            })
        }) {
            spell.signing_bonus += amount;
        }
    }

    pub(crate) fn dated_cash(
        &mut self,
        player: u32,
        deal: Option<NaiveDate>,
        receipt: bool,
        is_loan: bool,
        amount: i64,
    ) {
        let Some(spells) = self.players.get_mut(&player) else {
            return;
        };
        let Some(deal) = deal else { return };
        if is_loan {
            if receipt
                && let Some(spell) = spells.iter_mut().rev().find(|s| {
                    s.acquired <= deal && s.sold.or(s.released).is_none_or(|end| end >= deal)
                })
            {
                spell.loan_fees += amount;
            }
            return;
        }
        let Some(spell) = spells.iter_mut().rev().find(|s| {
            if receipt {
                s.sold == Some(deal)
            } else {
                s.acquired == deal
            }
        }) else {
            return;
        };
        if receipt {
            spell.sale_receipts += amount;
        } else if let Some(cost) = &mut spell.acquisition {
            *cost += amount;
        }
    }

    pub(crate) fn sell_on(&mut self, player: u32, day: NaiveDate, received: bool, amount: i64) {
        let Some(spells) = self.players.get_mut(&player) else {
            return;
        };
        let Some(spell) = spells.iter_mut().rev().find(|s| {
            if received {
                s.sold.is_some_and(|sold| sold <= day)
            } else {
                s.sold == Some(day)
            }
        }) else {
            return;
        };
        if received {
            spell.sell_on_received += amount;
        } else {
            spell.sell_on_paid += amount;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerFieldPositionGroup;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, ProspectObjective};

    #[test]
    fn a_named_successor_has_an_ownership_account_for_the_shirt_he_was_bought_for() {
        let day = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let handover = NaiveDate::from_ymd_opt(2027, 7, 1).unwrap();
        let purpose = MandatePurpose::Heir {
            incumbent_id: 17,
            handover,
        };
        let mandate = |purpose| {
            SigningMandate::new(
                purpose,
                PlayerFieldPositionGroup::Forward,
                21,
                day,
                MandateAuthor::Board,
            )
        };
        let mut book = DevelopmentAccounts::default();
        book.acquire(8, day, Some(mandate(purpose)), Some(90_000), 3_600);
        book.acquire(
            9,
            day,
            Some(mandate(MandatePurpose::Starter)),
            Some(90_000),
            3_600,
        );
        let holding = &book.players[&8][0];
        assert_eq!(holding.original.purpose, purpose);
        assert_eq!(
            holding.original.development_objective(),
            Some(ProspectObjective::FirstTeam)
        );
        assert!(holding.original.prospect_appraisal.is_none());
        assert!(!book.players.contains_key(&9));
        book.sold(8, handover, 100_000);
        assert_eq!(book.players[&8][0].realised_net(), Some(6_400));
    }

    #[test]
    fn later_cash_settles_against_the_right_ownership_and_unknown_basis_stays_unknown() {
        let start = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let sold = NaiveDate::from_ymd_opt(2027, 7, 1).unwrap();
        let repurchased = NaiveDate::from_ymd_opt(2028, 7, 1).unwrap();
        let mandate = SigningMandate::new(
            MandatePurpose::Prospect,
            PlayerFieldPositionGroup::Forward,
            19,
            start,
            MandateAuthor::Board,
        );
        let mut book = DevelopmentAccounts::default();
        book.acquire(7, start, Some(mandate), None, 100);
        book.sold(7, sold, 15_000);
        book.acquire(7, repurchased, Some(mandate), Some(0), 100);
        book.dated_cash(7, Some(sold), true, false, 1_000);
        book.dated_cash(7, Some(start), true, true, 3_000);
        book.sell_on(7, repurchased, true, 400);
        assert_eq!(book.players[&7][0].sale_receipts, 16_000);
        assert_eq!(book.players[&7][0].loan_fees, 3_000);
        assert_eq!(book.players[&7][0].sell_on_received, 400);
        assert_eq!(book.players[&7][0].realised_net(), None);
        assert_eq!(book.players[&7][1].realised_net(), None);
        book.active(7).unwrap().released = Some(repurchased);
        book.signing_bonus_paid(7, repurchased, 200);
        assert_eq!(book.players[&7][1].realised_net(), Some(-300));
    }
}
