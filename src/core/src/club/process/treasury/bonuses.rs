use crate::Club;
use crate::ContractBonusType;
use chrono::{Datelike, NaiveDate};

impl Club {
    /// Pay every lump-sum bonus owed to a player on this monthly tick.
    /// Walks the club's player contracts and, for each one:
    ///   - SigningBonus pays once on the first finance pass after
    ///     acceptance. Mutates `signing_bonus_paid = true` so subsequent
    ///     passes skip it.
    ///   - LoyaltyBonus pays once per calendar year — the contract's
    ///     `last_loyalty_paid_year` memo prevents same-year double pay.
    ///   - InternationalCapFee pays per cap gained since the last pass.
    ///     Tracked via `last_intl_caps_paid` so the difference is the new
    ///     caps.
    ///
    /// Returns the total expense to charge to the club this month.
    pub(in crate::club::process) fn settle_lump_sum_bonuses(&mut self, date: NaiveDate) -> i64 {
        let year = date.year();
        let mut total: i64 = 0;
        for (player, owned_on, amount) in self.finance.signing_bonuses_due.drain(..) {
            total += amount;
            self.finance
                .development
                .signing_bonus_paid(player, owned_on, amount);
        }
        for team in self.teams.teams.iter_mut() {
            for player in team.players.players.iter_mut() {
                // Cap-tracking baseline lives on the player; caps cumulative
                // count is `player.player_attributes.international_apps`.
                let current_caps = player.player_attributes.international_apps;
                let baseline_caps = player.last_intl_caps_paid;

                let on_loan = player.contract_loan.is_some();
                if let Some(contract) = player.contract.as_mut() {
                    if !on_loan {
                        let paid = contract.take_signing_bonus();
                        total += paid;
                        if paid > 0
                            && let Some(spell) = self.finance.development.active(player.id)
                        {
                            spell.signing_bonus += paid;
                        }
                    }
                    for bonus in &contract.bonuses {
                        if bonus.value <= 0 {
                            continue;
                        }
                        match bonus.bonus_type {
                            ContractBonusType::LoyaltyBonus => {
                                // Pay only when the calendar date is on or
                                // past the contract's month/day anniversary
                                // for the current year. A Dec-31 signing
                                // therefore pays nothing on Jan 1 of the
                                // following year — payout falls due on the
                                // next Dec 31. Pay at most once per
                                // calendar year (last_loyalty_paid_year
                                // memo). Year of signing pays nothing —
                                // that's the signing bonus.
                                if let Some(started) = contract.started {
                                    if year <= started.year() {
                                        // Signing year — no loyalty payout.
                                    } else if contract.last_loyalty_paid_year == Some(year) {
                                        // Already paid this calendar year.
                                    } else if ContractAnniversary::reached(date, started) {
                                        total += bonus.value as i64;
                                    }
                                }
                            }
                            ContractBonusType::InternationalCapFee => {
                                let new_caps = current_caps.saturating_sub(baseline_caps) as i64;
                                if new_caps > 0 {
                                    total += bonus.value as i64 * new_caps;
                                }
                            }
                            _ => {}
                        }
                    }
                    // Memo updates AFTER the bonus value scan so a re-entrant
                    // call within the same month is a no-op.
                    if let Some(started) = contract.started
                        && year > started.year()
                        && contract.last_loyalty_paid_year != Some(year)
                        && ContractAnniversary::reached(date, started)
                        && contract
                            .bonuses
                            .iter()
                            .any(|b| matches!(b.bonus_type, ContractBonusType::LoyaltyBonus))
                    {
                        contract.last_loyalty_paid_year = Some(year);
                    }
                }
                // Update international-caps baseline on the player so the next
                // pass only counts further caps. Done outside the contract
                // borrow.
                if current_caps > baseline_caps {
                    player.last_intl_caps_paid = current_caps;
                }
            }
        }
        total
    }
}

/// The month/day a contract was signed, as the loyalty bonus reads it.
struct ContractAnniversary;

impl ContractAnniversary {
    /// True when `today` falls on or past `started`'s month/day in the
    /// current calendar year. Gates annual loyalty payouts so a Dec-31
    /// contract doesn't accidentally pay a Jan-1 loyalty in the following
    /// year — the contract hasn't reached its anniversary yet.
    fn reached(today: NaiveDate, started: NaiveDate) -> bool {
        if today.month() > started.month() {
            return true;
        }
        if today.month() < started.month() {
            return false;
        }
        today.day() >= started.day()
    }
}

#[cfg(test)]
mod tests {
    use super::ContractAnniversary;
    use chrono::NaiveDate;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn parent_pays_the_signing_bonus_on_an_ordinary_cross_country_loan_once() {
        use crate::competitions::global::GlobalCompetitions;
        use crate::continent::Continent;
        use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer};
        use crate::world::free_agents::LoanWageSettlement;
        use crate::{ContractBonus, ContractBonusType, PlayerClubContract, SimulatorData};
        let date = d(2027, 2, 1);
        let contract = |salary| {
            let mut primary = PlayerClubContract::new(salary, d(2030, 6, 30));
            primary
                .bonuses
                .push(ContractBonus::new(9_000, ContractBonusType::SigningBonus));
            primary
                .bonuses
                .push(ContractBonus::new(1_000, ContractBonusType::SigningBonus));
            primary
        };
        let mut home = TestPlayer::new(110).build();
        home.contract = Some(contract(12_000));
        let mut loanee = TestPlayer::new(210).build();
        loanee.contract = Some(contract(60_000));
        loanee.contract_loan = Some(PlayerClubContract::new_loan(
            48_000,
            d(2027, 6, 30),
            10,
            100,
            20,
        ));
        let mut paid = TestPlayer::new(211).build();
        let mut primary = contract(40_000);
        primary.signing_bonus_paid = true;
        paid.contract = Some(primary);
        paid.contract_loan = Some(PlayerClubContract::new_loan(
            40_000,
            d(2027, 6, 30),
            10,
            100,
            20,
        ));
        let countries = vec![
            TestCountry::new(1)
                .clubs(vec![TestClub::new(10).players(vec![home]).build()])
                .build(),
            TestCountry::new(2)
                .clubs(vec![TestClub::new(20).players(vec![loanee, paid]).build()])
                .build(),
        ];
        let mut data = SimulatorData::new(
            date.and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), countries, Vec::new())],
            GlobalCompetitions::new(Vec::new()),
        );
        assert_eq!(data.club_mut(20).unwrap().settle_lump_sum_bonuses(date), 0);
        assert_eq!(
            data.club_mut(10).unwrap().settle_lump_sum_bonuses(date),
            10_000
        );
        assert_eq!(data.club_mut(10).unwrap().settle_lump_sum_bonuses(date), 0);
        let start = data.club(10).unwrap().finance.balance.expense_player_wages;
        LoanWageSettlement::settle(&mut data);
        LoanWageSettlement::settle(&mut data);
        assert_eq!(
            data.club(10).unwrap().finance.balance.expense_player_wages - start,
            11_000
        );
        assert!(
            data.player(210)
                .unwrap()
                .contract
                .as_ref()
                .unwrap()
                .signing_bonus_paid
        );
        assert_eq!(
            data.club(20).unwrap().finance.balance.expense_player_wages,
            0
        );
        data.date = d(2027, 3, 1).and_hms_opt(12, 0, 0).unwrap();
        LoanWageSettlement::settle(&mut data);
        assert_eq!(
            data.club(10).unwrap().finance.balance.expense_player_wages - start,
            12_000
        );
    }

    #[test]
    fn domestic_loan_with_full_borrower_wages_keeps_the_parents_unpaid_bonus() {
        use crate::competitions::global::GlobalCompetitions;
        use crate::continent::Continent;
        use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer};
        use crate::world::free_agents::LoanWageSettlement;
        use crate::{ContractBonus, ContractBonusType, PlayerClubContract, SimulatorData};
        let date = d(2027, 2, 1);
        let mut player = TestPlayer::new(210).build();
        let mut primary = PlayerClubContract::new(60_000, d(2030, 6, 30));
        primary
            .bonuses
            .push(ContractBonus::new(7_500, ContractBonusType::SigningBonus));
        player.contract = Some(primary);
        player.contract_loan = Some(PlayerClubContract::new_loan(
            60_000,
            d(2027, 6, 30),
            10,
            100,
            20,
        ));
        let country = TestCountry::new(1)
            .clubs(vec![
                TestClub::new(10).build(),
                TestClub::new(20).players(vec![player]).build(),
            ])
            .build();
        let mut data = SimulatorData::new(
            date.and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
            GlobalCompetitions::new(vec![]),
        );
        LoanWageSettlement::settle(&mut data);
        assert_eq!(data.club_mut(20).unwrap().settle_lump_sum_bonuses(date), 0);
        LoanWageSettlement::settle(&mut data);
        assert_eq!(
            data.club(10).unwrap().finance.balance.expense_player_wages,
            7_500
        );
        assert_eq!(
            data.club(20).unwrap().finance.balance.expense_player_wages,
            0
        );
        assert!(
            data.player(210)
                .unwrap()
                .contract
                .as_ref()
                .unwrap()
                .signing_bonus_paid
        );
    }

    #[test]
    fn dec_31_signing_does_not_pay_jan_1_next_year() {
        // The classic edge case: a Dec-31 signing must NOT pay a
        // loyalty bonus on Jan 1 — that's not the anniversary.
        let signed = d(2026, 12, 31);
        assert!(!ContractAnniversary::reached(d(2027, 1, 1), signed));
        assert!(!ContractAnniversary::reached(d(2027, 6, 1), signed));
        assert!(!ContractAnniversary::reached(d(2027, 12, 30), signed));
        // Pays on the anniversary itself.
        assert!(ContractAnniversary::reached(d(2027, 12, 31), signed));
    }

    #[test]
    fn mid_year_signing_pays_after_anniversary_in_following_year() {
        let signed = d(2026, 7, 1);
        // Same month, before the day.
        assert!(!ContractAnniversary::reached(d(2027, 6, 30), signed));
        // Anniversary day.
        assert!(ContractAnniversary::reached(d(2027, 7, 1), signed));
        // Later in the year.
        assert!(ContractAnniversary::reached(d(2027, 11, 1), signed));
    }

    #[test]
    fn signing_year_does_not_pay_anniversary() {
        // Even though the date passes the month/day check WITHIN the
        // signing year, callers must additionally gate on year >
        // started.year() — the loyalty bonus pays from the FIRST
        // anniversary onward, not from "the day after signing".
        let signed = d(2026, 7, 1);
        // The helper itself just checks month/day — the year guard is
        // upstream in `Club::settle_lump_sum_bonuses`.
        assert!(ContractAnniversary::reached(d(2026, 12, 31), signed));
    }
}
