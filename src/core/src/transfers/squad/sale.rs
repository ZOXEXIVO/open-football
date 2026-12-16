//! A private invitation to bid and a public instruction to sell are separate.
use super::SellMotive;
use crate::club::board::promise::PromiseType;
use crate::club::player::contract::{AffordabilityInput, ContractStalemate};
use crate::transfers::deal::NegotiationStatus;
use crate::transfers::market::{TransferListingOrigin, TransferMarket};
use crate::transfers::pipeline::LoanOutStatus;
use crate::{Club, Player};
use chrono::{Duration, NaiveDate};
use rustc_hash::FxHashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaleGrounds {
    Insistence {
        requested: NaiveDate,
    },
    Board {
        issued: NaiveDate,
        minimum: u64,
        ffp: bool,
    },
    Expiry {
        rejected: u32,
        failed_bid: u32,
    },
    Wages {
        shortfall: u32,
        failed_bid: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PublicSale {
    pub owner: u32,
    pub since: NaiveDate,
    pub review: NaiveDate,
    pub evidence: SaleGrounds,
}

#[derive(Default, Clone, Copy)]
struct Alternatives {
    buyer: bool,
    loan: bool,
    failed_bid: Option<u32>,
}

impl PublicSale {
    pub fn origin(self) -> TransferListingOrigin {
        match self.evidence {
            SaleGrounds::Insistence { .. } => TransferListingOrigin::PlayerAsked,
            _ => TransferListingOrigin::SellerListed,
        }
    }

    pub fn reason(self) -> &'static str {
        match self.evidence {
            SaleGrounds::Insistence { .. } => "dec_reason_player_requested",
            SaleGrounds::Board { ffp: true, .. } => "dec_reason_ffp_pressure",
            SaleGrounds::Board { .. } => "dec_reason_wage_control",
            SaleGrounds::Expiry { .. } => "dec_reason_contract_expiring",
            SaleGrounds::Wages { .. } => "dec_reason_wage_relief",
        }
    }

    fn decide(club: &Club, p: &Player, date: NaiveDate, options: Alternatives) -> Option<Self> {
        let contract = p.contract.as_ref()?;
        if p.is_on_loan() || contract.expiration <= date || p.pending_pre_contract().is_some() {
            return None;
        }
        let board = &club.board;
        let (evidence, review) = if let Some(target) =
            board.sale_mandate.filter(|t| t.player_id == p.id)
            && let Some(order) = board.promises.active().find(|row| {
                row.promise_type == PromiseType::SaleMandate
                    && row.created_at <= date
                    && date <= row.due_date
            }) {
            (
                SaleGrounds::Board {
                    issued: order.created_at,
                    minimum: target.asking_price.round() as u64,
                    ffp: p.decision_history.items.iter().any(|d| {
                        d.date == order.created_at
                            && d.movement == "dec_board_forced_sale"
                            && d.decision == "dec_reason_ffp_pressure"
                    }),
                },
                order.due_date,
            )
        } else if p.insists_on_sale(club.id, date) {
            let aim = p.mind.career.objective?;
            (
                SaleGrounds::Insistence {
                    requested: aim.chosen,
                },
                aim.review,
            )
        } else {
            Self::last_resort(club, p, date, options)?
        };
        let since = club
            .transfer_plan
            .public_sales
            .get(&p.id)
            .filter(|s| s.owner == club.id && s.evidence == evidence)
            .map_or(date, |s| s.since);
        Some(Self {
            owner: club.id,
            since,
            review,
            evidence,
        })
    }

    fn last_resort(
        club: &Club,
        p: &Player,
        date: NaiveDate,
        options: Alternatives,
    ) -> Option<(SaleGrounds, NaiveDate)> {
        let failed_bid = options.failed_bid?;
        let contract = p.contract.as_ref()?;
        let plan = &club.transfer_plan;
        if options.buyer
            || options.loan
            || p.move_is_agreed()
            || p.held_for_campaign(date)
            || plan.keeps_in_the_side(p, date)
            || plan.manager_review_until.is_some_and(|d| d > date)
        {
            return None;
        }
        let wages: u32 = club.teams.iter().map(|t| t.get_annual_salary()).sum();
        let budget = club
            .finance
            .wage_budget
            .as_ref()
            .map(|b| b.amount as u32)
            .or_else(|| {
                club.board
                    .season_targets
                    .as_ref()
                    .map(|t| t.wage_budget as u32)
            });
        let status = ContractStalemate::assess(
            p,
            date,
            AffordabilityInput {
                wage_budget_headroom: budget.map(|b| b.saturating_sub(wages)),
                current_salary: contract.salary,
            },
        );
        if status.ask_affordable == Some(true)
            || status.rejections_12m == 0
            || !status.permits_listing()
        {
            return None;
        }
        let shortfall = wages.saturating_sub(budget.unwrap_or(wages));
        let next = date + Duration::days(7);
        if club.finance.debt.standing.blocks_transfer_spending()
            && shortfall > 0
            && contract.salary > 0
            && plan.sell_list.iter().any(|e| {
                e.player_id == p.id && e.is_marketed() && e.motive == SellMotive::WageRelief
            })
        {
            return Some((
                SaleGrounds::Wages {
                    shortfall,
                    failed_bid,
                },
                next,
            ));
        }
        if club.finance.balance.balance < 0 && contract.expiration <= date + Duration::days(90) {
            return Some((
                SaleGrounds::Expiry {
                    rejected: status.rejections_12m,
                    failed_bid,
                },
                next.min(contract.expiration),
            ));
        }
        None
    }
}

impl Club {
    pub(crate) fn review_public_sales(&mut self, market: &TransferMarket, date: NaiveDate) {
        let mut options = FxHashMap::<u32, Alternatives>::default();
        for n in market
            .negotiations
            .values()
            .filter(|n| n.selling_club_id == self.id)
        {
            let pending = n.status.is_active() || n.status == NegotiationStatus::Accepted;
            let alternatives = options.entry(n.player_id).or_default();
            if n.is_loan {
                alternatives.loan |= pending;
            } else if pending {
                alternatives.buyer = true;
            } else if n.is_unsolicited && n.created_date >= date - Duration::days(90) {
                alternatives.failed_bid = alternatives.failed_bid.max(Some(n.id));
            }
        }
        let mut sales = FxHashMap::default();
        for p in self.teams.iter().flat_map(|t| t.players.iter()) {
            let mut alternatives = options.get(&p.id).copied().unwrap_or_default();
            if alternatives.failed_bid.is_some() && p.open_to_placement(date) {
                alternatives.loan |= self.transfer_plan.loan_out_candidates.iter().any(|c| {
                    c.player_id == p.id
                        && c.status != LoanOutStatus::Completed
                        && p.contract
                            .as_ref()
                            .is_some_and(|contract| contract.expiration > date + Duration::days(90))
                });
            }
            if let Some(approval) = PublicSale::decide(self, p, date, alternatives) {
                sales.insert(p.id, approval);
            }
        }
        self.transfer_plan.public_sales = sales;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::board::sale::ForcedSaleTarget;
    use crate::club::player::contract::RENEWAL_REJECTED_LABEL;
    use crate::transfers::tests::kit::{TestClub, TestDate, TestPlayer};

    #[test]
    fn only_a_live_mandate_for_this_player_overrides_other_options() {
        let day = TestDate::today();
        let p = TestPlayer::new(72)
            .contract_until(30_000, day + Duration::days(730))
            .build();
        let mut club = TestClub::new(12).build();
        let options = Alternatives {
            buyer: true,
            loan: true,
            failed_bid: None,
        };
        club.board.open_sale_mandate(
            ForcedSaleTarget {
                player_id: 73,
                asking_price: 12_000.0,
            },
            0.0,
            day,
        );
        assert!(PublicSale::decide(&club, &p, day, options).is_none());
        club.board.sale_mandate.as_mut().unwrap().player_id = 72;
        let sale = PublicSale::decide(&club, &p, day, options).unwrap();
        assert_eq!(sale.owner, 12);
        assert_eq!(sale.origin(), TransferListingOrigin::SellerListed);
        assert_eq!(
            sale.evidence,
            SaleGrounds::Board {
                issued: day,
                minimum: 12_000,
                ffp: false,
            }
        );
        assert!(PublicSale::decide(&club, &p, sale.review.succ_opt().unwrap(), options).is_none());
    }

    #[test]
    fn imminent_loss_requires_failed_renewal_and_exhausted_alternatives() {
        let day = TestDate::today();
        let mut p = TestPlayer::new(72)
            .contract_until(30_000, day + Duration::days(60))
            .build();
        let club = TestClub::new(12).balance(-50_000).build();
        let failed = Alternatives {
            failed_bid: Some(11),
            ..Default::default()
        };
        assert!(PublicSale::decide(&club, &p, day, failed).is_none());
        for days in 1..=3 {
            p.decision_history.add(
                day - Duration::days(days),
                String::new(),
                RENEWAL_REJECTED_LABEL.to_owned(),
                String::new(),
            );
        }
        assert!(matches!(
            PublicSale::decide(&club, &p, day, failed).unwrap().evidence,
            SaleGrounds::Expiry {
                rejected: 3,
                failed_bid: 11
            }
        ));
        for options in [
            Alternatives::default(),
            Alternatives {
                buyer: true,
                ..failed
            },
            Alternatives {
                loan: true,
                ..failed
            },
        ] {
            assert!(PublicSale::decide(&club, &p, day, options).is_none());
        }
        p.contract.as_mut().unwrap().expiration = day + Duration::days(730);
        assert!(PublicSale::decide(&club, &p, day, failed).is_none());
    }
}
