//! Read the individual registration, including the decision as it stood
//! when the loan ended. A spell can close without the player going home.
use crate::I18n;
use chrono::NaiveDate;
use core::club::player::happiness::{CompletedLoanSpell, LoanReturnReason};
use core::transfers::{CompletedTransfer, TransferType};
use core::{Player, PlayerDecision, SimulatorData};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::mem::discriminant;

pub(super) struct LoanReturns<'a> {
    player: &'a Player,
    tr: &'a I18n,
    pub receipts: Vec<&'a CompletedTransfer>,
}

impl<'a> LoanReturns<'a> {
    pub fn new(data: &'a SimulatorData, player: &'a Player, tr: &'a I18n) -> Self {
        let mut receipts: Vec<_> = data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.transfer_market.transfer_history)
            .filter(|t| t.player_id == player.id)
            .collect();
        // Keep the registered receipt ahead of a market copy without the id.
        receipts.sort_by_key(|t| (Reverse(t.transfer_date), Reverse(t.loan_registration)));
        let mut seen = HashSet::new();
        let mut linked = HashSet::new();
        receipts.retain(|t| {
            let parties = (t.transfer_date, t.from_club_id, t.to_club_id);
            let mut term = None;
            if let TransferType::Loan(end) = t.transfer_type {
                if t.loan_registration.is_some() {
                    linked.insert((parties, end));
                } else if linked.contains(&(parties, end)) {
                    return false;
                } else {
                    term = Some(end);
                }
            }
            seen.insert((
                parties,
                discriminant(&t.transfer_type),
                t.loan_registration,
                term,
            ))
        });
        Self {
            player,
            tr,
            receipts,
        }
    }

    fn unique<T>(mut rows: impl Iterator<Item = T>) -> Option<T> {
        let one = rows.next()?;
        rows.next().is_none().then_some(one)
    }

    fn spell(&self, receipt: &CompletedTransfer, end: NaiveDate) -> Option<&'a CompletedLoanSpell> {
        Self::unique(
            self.player
                .statistics_history
                .completed_loans
                .iter()
                .filter(|s| {
                    s.parent_club_id == receipt.from_club_id
                        && s.borrower_club_id == receipt.to_club_id
                        && match receipt.loan_registration {
                            Some(key) => s.registration == key,
                            None => {
                                s.started == Some(receipt.transfer_date)
                                    && s.scheduled_end.is_none_or(|date| date == end)
                            }
                        }
                }),
        )
    }

    fn receipt(&self, spell: &CompletedLoanSpell) -> Option<&'a CompletedTransfer> {
        Self::unique(self.receipts.iter().copied().filter(|t| {
            matches!(t.transfer_type, TransferType::Loan(end)
                if self.spell(t,end).is_some_and(|s| s.registration == spell.registration))
        }))
    }

    fn decision(&self, row: &PlayerDecision) -> Option<&'a CompletedLoanSpell> {
        if !matches!(
            row.decision.as_str(),
            "dec_loan_returned" | "dec_loan_recalled"
        ) {
            return None;
        }
        Self::unique(
            self.player
                .statistics_history
                .completed_loans
                .iter()
                .filter(|s| {
                    s.ended == row.date
                        && row
                            .loan_registration
                            .is_none_or(|key| key == s.registration)
                }),
        )
    }

    fn returned(&self, spell: &CompletedLoanSpell) -> bool {
        spell.returned.is_some()
            || self.player.decision_history.items.iter().any(|row| {
                self.decision(row)
                    .is_some_and(|s| s.registration == spell.registration)
            })
    }

    pub fn transfer(&self, receipt: &CompletedTransfer) -> Option<String> {
        let TransferType::Loan(end) = receipt.transfer_type else {
            return None;
        };
        let spell = self.spell(receipt, end);
        let active = self.player.loan_spell_id(receipt.to_club_id).filter(|id| {
            id.owner == Some(receipt.from_club_id)
                && id.started == Some(receipt.transfer_date)
                && receipt.loan_registration == Some(id.registration)
        });
        let until = spell
            .and_then(|s| s.scheduled_end)
            .or_else(|| active.map(|id| id.expires))
            .unwrap_or(end);
        Some(self.describe(
            Some(receipt),
            spell.filter(|s| self.returned(s)),
            Some(until),
        ))
    }

    pub fn event(&self, row: &PlayerDecision) -> Option<String> {
        let spell = self.decision(row)?;
        let receipt = self.receipt(spell);
        let until = spell
            .scheduled_end
            .or_else(|| match receipt?.transfer_type {
                TransferType::Loan(end) => Some(end),
                _ => None,
            });
        let text = self.describe(receipt, Some(spell), until);
        (!text.is_empty()).then_some(text)
    }

    fn describe(
        &self,
        receipt: Option<&CompletedTransfer>,
        spell: Option<&CompletedLoanSpell>,
        end: Option<NaiveDate>,
    ) -> String {
        let tr = self.tr;
        let mut parts = Vec::new();
        if let Some(end) = end {
            parts.push(
                tr.t("loan_term_end")
                    .replace("{date}", &tr.format_date(end)),
            );
        }
        let Some(s) = spell else {
            return parts.join(" · ");
        };
        let early = end.is_some_and(|d| s.ended < d);
        let key = if early {
            "loan_back_early"
        } else {
            "loan_back_on"
        };
        parts.push(tr.t(key).replace("{date}", &tr.format_date(s.ended)));
        let Some(reason) = s.returned else {
            if early {
                parts.push(tr.t("loan_back_unknown").to_owned());
            }
            return parts.join(" · ");
        };
        use LoanReturnReason::*;
        let owner = receipt
            .map(|r| r.from_team_name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| tr.t("loan_owner_side"));
        let borrower = receipt
            .map(|r| r.to_team_name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| tr.t("loan_borrowing_side"));
        match reason {
            EndOfSpell => parts.push(tr.t("loan_back_expired").to_owned()),
            Cancellation => parts.push(tr.t("loan_back_cancelled").to_owned()),
            Emergency { role, .. } => parts.push(
                tr.t("loan_back_cover")
                    .replace("{fixture}", &tr.format_date(role.fixture))
                    .replace("{position}", tr.t(role.position.as_i18n_key()))
                    .replace("{club}", owner),
            ),
            Release(review) | Recall(review) => {
                let (key, club) = if matches!(reason, Release(_)) {
                    ("loan_back_agreed", borrower)
                } else {
                    ("loan_back_minutes", owner)
                };
                parts.push(tr.t(key).replace("{club}", club));
                parts.push(
                    tr.t("loan_back_role")
                        .replace("{position}", tr.t(review.role.position.as_i18n_key())),
                );
                parts.push(
                    tr.t("loan_back_usage")
                        .replace("{minutes}", &review.total.minutes.to_string())
                        .replace("{games}", &review.total.eligible.to_string()),
                );
                if let Some(share) = s.promised_share {
                    parts.push(
                        tr.t("loan_back_share")
                            .replace("{share}", &format!("{:.0}", 100.0 * share)),
                    );
                }
                parts.push(
                    tr.t("loan_back_review")
                        .replace("{discussion}", &tr.format_date(review.discussed))
                        .replace("{review}", &tr.format_date(review.reviewed)),
                );
            }
        }
        parts.join(" · ")
    }
}
