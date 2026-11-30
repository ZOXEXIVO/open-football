use chrono::{Datelike, NaiveDate};
use core::transfers::deal::{CompletedTransfer, NegotiationStatus, TransferType};
use core::transfers::market::{ClauseTrigger, PendingTransferClause};
use core::{Player, SimulatorData};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Default)]
struct Holding {
    acquired: Option<NaiveDate>,
    released: Option<NaiveDate>,
    paid: Option<f64>,
    receivable: f64,
    payable: f64,
    proceeds: f64,
    loan_fees: f64,
    wages: f64,
    agent: f64,
    sell_on_paid: f64,
    sell_on_received: f64,
    home_minutes: u32,
}

impl Holding {
    fn net(&self) -> Option<f64> {
        Some(
            self.proceeds + self.loan_fees + self.sell_on_received
                - self.paid?
                - self.wages
                - self.agent
                - self.sell_on_paid,
        )
    }

    fn outcome(&self) -> &'static str {
        match (self.released, self.net()) {
            (_, None) => "unknown_cost_basis",
            (None, _) if self.home_minutes > 0 => "integrated_still_owned",
            (None, _) => "still_owned",
            (Some(_), Some(value)) if value > 0.0 => "realised_gain",
            (Some(_), Some(value)) if value < 0.0 => "realised_loss",
            _ => "break_even",
        }
    }
}

#[derive(Default)]
pub(super) struct OwnershipBook {
    holdings: BTreeMap<(u32, u32), Vec<Holding>>,
    payroll: HashMap<u32, (u32, f64)>,
    sell_ons: HashMap<u32, Vec<(u32, f64)>>,
    clauses: HashMap<(u32, u32, u32, u32, Option<NaiveDate>), PendingTransferClause>,
    last_payday: Option<NaiveDate>,
}

impl OwnershipBook {
    fn open(&mut self, player: u32, owner: u32) -> &mut Holding {
        let spells = self.holdings.entry((player, owner)).or_default();
        if spells.last().is_none_or(|s| s.released.is_some()) {
            spells.push(Holding::default());
        }
        spells.last_mut().unwrap()
    }

    pub(super) fn player(&mut self, player: &Player, owner: Option<u32>, date: NaiveDate) {
        if let Some(owner) = owner {
            self.open(player.id, owner);
            let annual = player.owner_wage();
            let monthly = if player.is_on_loan() {
                f64::from(annual / 12)
            } else {
                f64::from(annual) / 12.0
            };
            self.payroll.insert(player.id, (owner, monthly));
            self.sell_ons.insert(
                player.id,
                player
                    .sell_on_obligations
                    .iter()
                    .map(|o| (o.beneficiary_club_id, f64::from(o.percentage)))
                    .collect(),
            );
        } else if let Some((owner, _)) = self.payroll.remove(&player.id)
            && let Some(last) = self
                .holdings
                .get_mut(&(player.id, owner))
                .and_then(|s| s.last_mut())
            && last.released.is_none()
        {
            last.released = Some(date);
        }
    }

    pub(super) fn payday(&mut self, date: NaiveDate) {
        if date.day() != 1 || self.last_payday == Some(date) {
            return;
        }
        self.last_payday = Some(date);
        for (&id, &(owner, monthly)) in &self.payroll {
            if let Some(last) = self
                .holdings
                .get_mut(&(id, owner))
                .and_then(|s| s.last_mut())
            {
                last.wages += monthly;
            }
        }
    }

    pub(super) fn integrated(&mut self, id: u32, owner: u32, minutes: u32) {
        self.open(id, owner).home_minutes += minutes;
    }

    pub(super) fn moved(&mut self, data: &SimulatorData, row: &CompletedTransfer) {
        if row.from_club_id == row.to_club_id {
            return;
        }
        let id = row.player_id;
        if matches!(row.transfer_type, TransferType::Loan(_)) {
            self.open(id, row.from_club_id).loan_fees += row.fee.amount;
            return;
        }
        let country = data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .find(|c| c.clubs.iter().any(|club| club.id == row.to_club_id));
        let pending = country.map_or(0.0, |c| {
            c.transfer_market
                .pending_clauses
                .iter()
                .filter(|p| {
                    p.player_id == id
                        && p.created_on == Some(row.transfer_date)
                        && p.buying_club_id == row.to_club_id
                        && matches!(p.trigger, ClauseTrigger::Installment { .. })
                })
                .map(|p| p.amount)
                .sum()
        });
        let upfront = (row.fee.amount - pending).max(0.0);
        if row.from_club_id != 0 {
            let sell_ons = self.sell_ons.remove(&id).unwrap_or_default();
            for (beneficiary, fraction) in &sell_ons {
                if let Some(previous) = self
                    .holdings
                    .get_mut(&(id, *beneficiary))
                    .and_then(|s| s.last_mut())
                {
                    previous.sell_on_received += row.fee.amount * fraction;
                }
            }
            let sold = self.open(id, row.from_club_id);
            sold.sell_on_paid += sell_ons
                .iter()
                .map(|(_, f)| row.fee.amount * f)
                .sum::<f64>();
            sold.proceeds += upfront;
            sold.receivable += pending;
            sold.released = Some(row.transfer_date);
        }
        if row.to_club_id == 0 {
            return;
        }
        let purchased = self.open(id, row.to_club_id);
        purchased.acquired = Some(row.transfer_date);
        purchased.paid = Some(upfront);
        purchased.payable += pending;
        purchased.agent = country
            .and_then(|c| {
                c.transfer_market
                    .negotiations
                    .values()
                    .filter(|n| {
                        n.player_id == id
                            && n.buying_club_id == row.to_club_id
                            && n.status == NegotiationStatus::Accepted
                    })
                    .max_by_key(|n| n.created_date)
            })
            .and_then(|n| n.current_offer.personal_terms.as_ref()?.agent_fee)
            .map_or(0.0, f64::from);
    }

    pub(super) fn settlements(
        &mut self,
        data: &SimulatorData,
        date: NaiveDate,
        followed: &BTreeMap<u32, super::Followed>,
    ) {
        let current: HashMap<_, _> = data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| {
                c.transfer_market
                    .pending_clauses
                    .iter()
                    .filter(|p| followed.contains_key(&p.player_id))
                    .map(move |p| {
                        (
                            (c.id, p.id, p.player_id, p.buying_club_id, p.created_on),
                            p.clone(),
                        )
                    })
            })
            .collect();
        for (key, clause) in std::mem::replace(&mut self.clauses, current) {
            if self.clauses.contains_key(&key) || clause.expires_on.is_some_and(|end| end < date) {
                continue;
            }
            let installment = matches!(clause.trigger, ClauseTrigger::Installment { .. });
            if let Some(h) = self
                .holdings
                .get_mut(&(clause.player_id, clause.buying_club_id))
                .and_then(|spells| {
                    spells
                        .iter_mut()
                        .rev()
                        .find(|s| s.acquired == clause.created_on)
                })
            {
                if let Some(cost) = &mut h.paid {
                    *cost += clause.amount;
                }
                if installment {
                    h.payable = (h.payable - clause.amount).max(0.0);
                }
            }
            if let Some(h) = self
                .holdings
                .get_mut(&(clause.player_id, clause.selling_club_id))
                .and_then(|spells| {
                    spells
                        .iter_mut()
                        .rev()
                        .find(|s| s.released == clause.created_on)
                })
            {
                h.proceeds += clause.amount;
                if installment {
                    h.receivable = (h.receivable - clause.amount).max(0.0);
                }
            }
        }
    }

    pub(super) fn report(&self) {
        let mut outcomes = BTreeMap::new();
        let mut total = 0;
        for (&(player, owner), spells) in &self.holdings {
            for h in spells {
                *outcomes.entry(h.outcome()).or_insert(0usize) += 1;
                total += 1;
                println!(
                    "pathway ownership player={player} owner={owner} acquired={:?} released={:?} paid={:?} wages={:.0} agent={} loan_fees={} sale_received={} sell_on_paid={} sell_on_received={} payable={} receivable={} home_minutes_after_loan={} net={:?} outcome={}",
                    h.acquired,
                    h.released,
                    h.paid,
                    h.wages,
                    h.agent,
                    h.loan_fees,
                    h.proceeds,
                    h.sell_on_paid,
                    h.sell_on_received,
                    h.payable,
                    h.receivable,
                    h.home_minutes,
                    h.net(),
                    h.outcome()
                );
            }
        }
        for kind in [
            "realised_gain",
            "realised_loss",
            "break_even",
            "integrated_still_owned",
            "still_owned",
            "unknown_cost_basis",
        ] {
            println!(
                "pathway ownership-outcome kind={kind} spells={} all_sampled_holdings={total}",
                outcomes.get(kind).unwrap_or(&0)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subsidised_loan_charges_the_owner_its_monthly_residual_once() {
        use core::shared::fullname::FullName;
        use core::{PlayerClubContract, PlayerPosition, PlayerPositionType, PlayerPositions};
        let date = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let player = Player::builder()
            .id(11)
            .country_id(1)
            .full_name(FullName::new("Loan".into(), "Player".into()))
            .birth_date(NaiveDate::from_ymd_opt(2004, 1, 1).unwrap())
            .attributes(Default::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::Striker,
                    level: 20,
                }],
            })
            .skills(Default::default())
            .player_attributes(Default::default())
            .contract(Some(PlayerClubContract::new(100_005, date)))
            .contract_loan(Some(PlayerClubContract::new_loan(40_000, date, 1, 10, 2)))
            .build()
            .unwrap();
        let mut book = OwnershipBook::default();
        book.player(&player, Some(1), date);
        book.payday(date);
        book.payday(date);
        assert_eq!(book.holdings[&(11, 1)][0].wages, 5_000.0);
    }

    #[test]
    fn cash_results_and_observed_first_team_integration_have_separate_denominators() {
        let mut h = Holding::default();
        assert_eq!(h.outcome(), "unknown_cost_basis");
        h.paid = Some(500.0);
        assert_eq!(h.outcome(), "still_owned");
        h.home_minutes = 90;
        assert_eq!(h.outcome(), "integrated_still_owned");
        h.released = NaiveDate::from_ymd_opt(2028, 6, 1);
        h.proceeds = 550.0;
        h.wages = 100.0;
        assert_eq!(h.outcome(), "realised_loss");
        h.loan_fees = 80.0;
        assert_eq!(h.net(), Some(30.0));
        assert_eq!(h.outcome(), "realised_gain");
    }
}
