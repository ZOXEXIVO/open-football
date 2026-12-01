use crate::world::SimulatorData;
use crate::{Player, PlayerClubContract};
use chrono::{Datelike, NaiveDate};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

/// Salary retained by the lender and signing bonuses on the primary contract.
pub struct LoanWageSettlement;

struct ParentPayday {
    player_id: u32,
    salary: i64,
    signing_bonus: i64,
}

impl ParentPayday {
    fn collect(
        player: &mut Player,
        owners: &FxHashSet<u32>,
        date: NaiveDate,
    ) -> Option<(u32, Self)> {
        let loan = player.contract_loan.as_ref()?;
        let owner = loan.loan_from_club_id.filter(|id| owners.contains(id))?;
        let paid = loan
            .parent_wages_paid_on
            .is_some_and(|last| (last.year(), last.month()) == (date.year(), date.month()));
        let salary = if paid {
            0
        } else {
            i64::from(player.owner_wage() / 12)
        };
        let signing_bonus = player
            .contract
            .as_mut()
            .map_or(0, PlayerClubContract::take_signing_bonus);
        if salary == 0 && signing_bonus == 0 {
            return None;
        }
        player.contract_loan.as_mut()?.parent_wages_paid_on = Some(date);
        Some((
            owner,
            Self {
                player_id: player.id,
                salary,
                signing_bonus,
            },
        ))
    }
}

impl LoanWageSettlement {
    pub fn settle(data: &mut SimulatorData) {
        let date = data.date.date();
        let owners: FxHashSet<_> = data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.clubs)
            .map(|c| c.id)
            .collect();
        let payments: Vec<_> = data
            .continents
            .par_iter_mut()
            .flat_map(|c| c.countries.par_iter_mut())
            .flat_map_iter(|country| {
                country
                    .clubs
                    .iter_mut()
                    .flat_map(|club| club.teams.teams.iter_mut())
                    .flat_map(|team| team.players.players.iter_mut())
                    .filter_map(|p| ParentPayday::collect(p, &owners, date))
            })
            .collect();
        let mut owed: FxHashMap<u32, Vec<ParentPayday>> = FxHashMap::default();
        for (owner, payment) in payments {
            owed.entry(owner).or_default().push(payment);
        }
        for club in data
            .continents
            .iter_mut()
            .flat_map(|c| &mut c.countries)
            .flat_map(|c| &mut c.clubs)
        {
            let Some(payments) = owed.remove(&club.id) else {
                continue;
            };
            let mut total = 0;
            for payment in payments {
                total += payment.salary + payment.signing_bonus;
                if let Some(spell) = club.finance.development.active(payment.player_id) {
                    spell.wages += payment.salary;
                    spell.signing_bonus += payment.signing_bonus;
                }
            }
            club.finance.balance.push_expense_player_wages(total);
        }
    }
}
