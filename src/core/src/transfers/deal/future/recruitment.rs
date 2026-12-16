use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::statistics::AppearanceCompetition;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::deal::{TransferOffer, TransferReason};
use crate::transfers::pipeline::{
    PlayerObservation, PlayerSummary, RecruitmentHorizon, TransferNeedPriority, TransferNeedReason,
    TransferRequest, TransferRequestStatus,
};
use crate::transfers::view::player::LoanMarket;
use crate::transfers::view::world::WorldPool;
use crate::transfers::{MarketMap, TransferWindowManager};
use crate::{Club, Country, TeamType};
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rustc_hash::FxHashSet;
use std::cmp::Reverse;

struct Interest {
    player: u32,
    buyer: u32,
    request: Option<u32>,
    evidence: u32,
    limit: f64,
    reason: TransferReason,
}

impl Club {
    fn retention_cases(&self) -> impl Iterator<Item = Interest> + '_ {
        self.teams.loanees().filter_map(|(_, p)| {
            let usage = p.loan_usage();
            if usage.starts < 4
                || usage.minutes < 120
                || usage.starts < usage.eligible.div_ceil(2)
                || p.future_purchase.is_some()
            {
                return None;
            }
            Some(Interest {
                player: p.id,
                buyer: self.id,
                request: None,
                evidence: usage.minutes.min(900),
                limit: f64::INFINITY,
                reason: TransferReason::key("signing_reason_transfer"),
            })
        })
    }

    fn observed_loanees(
        &self,
        country: &Country,
        pool: WorldPool<'_>,
        date: NaiveDate,
        cases: &mut Vec<Interest>,
    ) {
        let plan = &self.transfer_plan;
        for job in &plan.scouting_assignments {
            let Some(request) = plan
                .transfer_requests
                .iter()
                .find(|r| r.id == job.transfer_request_id)
            else {
                continue;
            };
            if !request.accepts_purchase()
                || request.horizon() != job.horizon
                || request.position != job.target_position
            {
                continue;
            }
            for report in &job.observations {
                if plan
                    .youth_lead(report.player_id)
                    .is_some_and(|lead| lead.loan)
                    || report.passed
                    || report.fixtures.len() < 2
                    || report.level_for_purchase(request.horizon()) < request.min_ability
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
                if let Some(minutes) = report.minutes_in_spell(loan, request, date)
                    && request.can_wait_for(loan, country, date)
                {
                    cases.push(Interest {
                        player: report.player_id,
                        buyer: self.id,
                        request: Some(request.id),
                        evidence: minutes,
                        limit: request.budget_allocation,
                        reason: TransferReason::key(request.reason.as_signing_reason_key()),
                    });
                }
            }
        }
    }
}

impl TransferRequest {
    fn accepts_purchase(&self) -> bool {
        matches!(
            self.status,
            TransferRequestStatus::Pending
                | TransferRequestStatus::ScoutingActive
                | TransferRequestStatus::Shortlisted
        ) && self.board_approved != Some(false)
            && !self.is_emergency_free_agent_depth()
            && !matches!(
                self.reason,
                TransferNeedReason::LoanToFillSquad
                    | TransferNeedReason::InjuryCoverLoan
                    | TransferNeedReason::OpportunisticLoanUpgrade
            )
    }

    pub(crate) fn can_wait_for(
        &self,
        loan: &LoanMarket,
        country: &Country,
        day: NaiveDate,
    ) -> bool {
        if !self.accepts_purchase() {
            return false;
        }
        let Ok((arrival, _)) = loan.delivery(country, day) else {
            return false;
        };
        if let Some(change) = &self.handover {
            return change.shirt == self.position && arrival <= change.due;
        }
        if self.horizon() == RecruitmentHorizon::Development {
            return true;
        }
        // An uncovered emergency needs someone in the first week. An
        // ordinary first-team search can wait until this window closes.
        let calendar = TransferWindowManager::for_country(country.id, &country.code, day);
        let Some(first) = calendar.next_registration_open_date(country.id, day) else {
            return false;
        };
        if self.priority == TransferNeedPriority::Critical
            && self.internal_cover.is_none()
            && arrival > first + Duration::days(7)
        {
            return false;
        }
        calendar
            .current_window_dates(country.id, first)
            .is_some_and(|(_, close)| arrival <= close)
    }
}

impl PlayerObservation {
    fn level_for_purchase(&self, horizon: RecruitmentHorizon) -> u8 {
        match horizon {
            RecruitmentHorizon::Development => self.assessed_potential,
            RecruitmentHorizon::Immediate => self.assessed_ability,
        }
    }

    fn minutes_in_spell(
        &self,
        loan: &LoanMarket,
        request: &TransferRequest,
        date: NaiveDate,
    ) -> Option<u32> {
        let mut seen = FxHashSet::default();
        let mut minutes = 0;
        for view in &self.fixtures {
            let display = &view.evidence.example;
            let ctx = &display.context;
            let Some(day) = ctx.date else { continue };
            if display.is_loan
                && ctx.club_id == Some(loan.spell.borrower)
                && ctx.national_side.is_none()
                && (0..=90).contains(&(date - day).num_days())
                && loan.spell.started.is_none_or(|start| start <= day)
                && day <= loan.spell.expires
                && (request.horizon() == RecruitmentHorizon::Development
                    || (ctx.team_type == Some(TeamType::Main)
                        && display.position == Some(request.position)
                        && ctx
                            .competition
                            .is_some_and(|c| c != AppearanceCompetition::Friendly)))
                && display.minutes.is_some_and(|n| n > 0)
                && seen.insert(day)
            {
                minutes += display.minutes.unwrap_or_default();
            }
        }
        (seen.len() >= 2 && minutes >= 120).then_some(minutes)
    }
}

impl Interest {
    fn offer(&self, target: &PlayerSummary, date: NaiveDate) -> Option<TransferOffer> {
        let owner = target.authority()?;
        let spell = target.loan.as_ref()?.spell;
        if owner.club == self.buyer {
            return None;
        }
        let price = if let Some(value) = owner
            .valuation
            .filter(|v| v.appreciated(spell) && self.limit >= v.current)
        {
            value.current
        } else {
            if owner.protected || owner.price <= 0.0 {
                return None;
            }
            let premium = if owner.listed { 1.0 } else { 1.12 };
            let price = (owner.price * premium).round().min(self.limit);
            if price < owner.price * 0.9 {
                return None;
            }
            price
        };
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
            club.observed_loanees(self, pool, date, &mut cases);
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
            if let Ok(id) = result {
                if let Some(talk) = self.transfer_market.negotiations.get_mut(&id) {
                    talk.shortlist_request_id = interest.request;
                }
                approached = Some(interest.buyer);
            }
        }
    }
}
