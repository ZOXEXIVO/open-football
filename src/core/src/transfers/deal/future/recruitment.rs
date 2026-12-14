use crate::club::player::mind::observation::CareerComparison;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::MarketMap;
use crate::transfers::deal::{TransferOffer, TransferReason};
use crate::transfers::pipeline::{PlayerSummary, RecruitmentHorizon, TransferRequestStatus};
use crate::transfers::view::world::WorldPool;
use crate::{Club, Country};
use chrono::{Datelike, NaiveDate, Weekday};
use std::cmp::Reverse;

struct Interest {
    player: u32,
    buyer: u32,
    evidence: u32,
    limit: f64,
    reason: TransferReason,
}

impl Club {
    fn retention_cases(&self) -> impl Iterator<Item = Interest> + '_ {
        self.teams.loanees().filter_map(|(_, p)| {
            let usage = p.loan_usage();
            if usage.starts < 4
                || usage.starts < usage.eligible.div_ceil(2)
                || p.future_purchase.is_some()
            {
                return None;
            }
            Some(Interest {
                player: p.id,
                buyer: self.id,
                evidence: usage.minutes.min(900),
                limit: f64::INFINITY,
                reason: TransferReason::key("signing_reason_transfer"),
            })
        })
    }

    fn observed_loanees(&self, pool: WorldPool<'_>, date: NaiveDate, cases: &mut Vec<Interest>) {
        let plan = &self.transfer_plan;
        for job in &plan.scouting_assignments {
            if job.horizon != RecruitmentHorizon::Development {
                continue;
            }
            let Some(request) = plan
                .transfer_requests
                .iter()
                .find(|r| r.id == job.transfer_request_id)
            else {
                continue;
            };
            if matches!(
                request.status,
                TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
            ) || request.board_approved == Some(false)
                || request.horizon() != job.horizon
            {
                continue;
            }
            for report in &job.observations {
                if plan
                    .youth_lead(report.player_id)
                    .is_some_and(|lead| lead.loan)
                    || report.passed
                    || report.fixtures.len() < 2
                    || report.assessed_potential < request.min_ability
                    || request
                        .named_target
                        .is_some_and(|id| id != report.player_id)
                {
                    continue;
                }
                let Some(target) = pool.find(report.player_id) else {
                    continue;
                };
                let Some(loan) = target.loan.as_ref() else {
                    continue;
                };
                if !target.coverage.covers(request.position) || loan.spell.borrower == self.id {
                    continue;
                }
                let mut minutes = 0;
                let mut matches = 0;
                for view in &report.fixtures {
                    let display = &view.evidence.example;
                    let ctx = &display.context;
                    if display.is_loan
                        && ctx.club_id == Some(loan.spell.borrower)
                        && ctx.date.is_some_and(|day| {
                            (0..=90).contains(&(date - day).num_days())
                                && loan.spell.started.is_none_or(|start| start <= day)
                        })
                    {
                        minutes += display.minutes.unwrap_or_default();
                        matches += 1;
                    }
                }
                if matches >= 2 && minutes >= 120 {
                    cases.push(Interest {
                        player: report.player_id,
                        buyer: self.id,
                        evidence: minutes,
                        limit: request.budget_allocation,
                        reason: TransferReason::key(request.reason.as_signing_reason_key()),
                    });
                }
            }
        }
    }
}

impl Interest {
    fn offer(&self, target: &PlayerSummary, date: NaiveDate) -> Option<TransferOffer> {
        let owner = target.authority()?;
        if owner.protected || owner.club == self.buyer || owner.price <= 0.0 {
            return None;
        }
        let premium = if owner.listed { 1.0 } else { 1.12 };
        let price = (owner.price * premium).round().min(self.limit);
        if price < owner.price * 0.9 {
            return None;
        }
        let mut offer =
            TransferOffer::new(CurrencyValue::new(price, Currency::Usd), self.buyer, date);
        let full = f64::from(target.loan.as_ref()?.full_wage?);
        let wage = target.asking_wage.max(full * 1.12).ceil() as u32;
        offer
            .personal_terms
            .get_or_insert_with(Default::default)
            .annual_wage = Some(wage);
        Some(offer)
    }
}
impl Country {
    pub(crate) fn seek_post_loan_signings(
        &mut self,
        pool: WorldPool<'_>,
        map: &MarketMap,
        date: NaiveDate,
    ) {
        if !CareerComparison::enabled() || date.weekday() != Weekday::Mon {
            return;
        }
        let mut cases = Vec::new();
        for club in &self.clubs {
            cases.extend(club.retention_cases());
            club.observed_loanees(pool, date, &mut cases);
        }

        cases.sort_by_key(|i| (i.buyer, Reverse(i.evidence), i.player));
        let mut approached = None;
        for interest in cases {
            if approached == Some(interest.buyer)
                || self.transfer_market.negotiations.values().any(|n| {
                    n.player_id == interest.player
                        && n.buying_club_id == interest.buyer
                        && n.after_loan.is_some()
                        && (date - n.created_date).num_days() < 45
                })
            {
                continue;
            }
            let Some(target) = pool.find(interest.player) else {
                continue;
            };
            let Some(offer) = interest.offer(target, date) else {
                continue;
            };
            let result = self.bid_after_loan(target, offer, interest.reason, map, date);
            if result.is_ok() {
                approached = Some(interest.buyer);
            }
        }
    }
}
