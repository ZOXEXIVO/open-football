use super::{Report, SimulatorData};
use chrono::{Datelike, NaiveDate, Weekday};
use simulator_core::Club;
use simulator_core::transfers::TransferType;
use simulator_core::transfers::deal::TransferNegotiation;
use simulator_core::transfers::deal::future::{LoanPurchase, PurchaseId, PurchaseState};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem::take;

#[derive(Default)]
pub(super) struct Markets {
    states: BTreeMap<PurchaseId, PurchaseState>,
    progress: HashMap<PurchaseId, String>,
    signed: HashSet<PurchaseId>,
    sales: HashMap<u32, usize>,
    observations: HashMap<(u32, u32, u32), NaiveDate>,
    leads: HashMap<(u32, u32), (NaiveDate, usize)>,
    pub conditional: u32,
    pub total: f64,
    pub settled: f64,
    pub cancelled: f64,
    pub reserved: f64,
}
impl Markets {
    pub fn pending(&self) -> usize {
        self.states.values().filter(|s| s.pending()).count()
    }
    pub fn balance(&self) -> String {
        let complete = self
            .states
            .values()
            .filter(|s| matches!(s, PurchaseState::Completed(_)))
            .count();
        let cancelled = self
            .states
            .values()
            .filter(|s| matches!(s, PurchaseState::Cancelled(..)))
            .count();
        let route = if self.conditional == 0 {
            "unobserved, see purchase_d10 and settlement_r03"
        } else {
            "observed"
        };
        format!(
            "signed={} completed={complete} cancelled={cancelled} pending={} agreed_fees={} completed_fees={} cancelled_fees={} pending_fees={} conditional={route}",
            self.signed.len(),
            self.pending(),
            self.total,
            self.settled,
            self.cancelled,
            self.reserved
        )
    }
    pub fn state(&mut self, deal: &LoanPurchase, price: f64) -> bool {
        if deal.signed.is_none() {
            return false;
        }
        if self.signed.insert(deal.id) {
            self.total += price;
            self.reserved += price;
            self.conditional += u32::from(deal.prior_option.is_some());
        }
        let last = self.states.insert(deal.id, deal.state);
        if last == Some(deal.state) {
            return false;
        }
        if last.is_some_and(PurchaseState::terminal) {
            return true;
        }
        if deal.state.terminal() {
            self.reserved -= price;
            if matches!(deal.state, PurchaseState::Completed(_)) {
                self.settled += price;
            } else {
                self.cancelled += price;
            }
        }
        false
    }
    pub fn pending_ids(&self) -> impl Iterator<Item = PurchaseId> + '_ {
        self.states
            .iter()
            .filter(|(_, s)| s.pending())
            .map(|(&id, _)| id)
    }
}
impl Report {
    pub fn market(&mut self, world: &SimulatorData, day: NaiveDate) {
        if day.weekday() == Weekday::Mon {
            self.lead_outcomes(world, day);
        }
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            for league in &country.leagues.leagues {
                self.survey.settled_league(league, day);
            }
            let market = &country.transfer_market;
            for n in market.negotiations.values() {
                if let Some(deal) = n.after_loan.as_deref() {
                    self.deal(world, n, deal, day);
                }
            }
            let history = &market.transfer_history;
            let stored =
                self.market.sales.entry(country.id).or_insert_with(|| {
                    history.iter().take_while(|m| m.transfer_date < day).count()
                });
            let start = if *stored <= history.len() { *stored } else { 0 };
            *stored = history.len();
            for record in &history[start..] {
                let route = match record.transfer_type {
                    TransferType::Loan(_) => "loan",
                    TransferType::Free if record.to_club_id == 0 => "released",
                    TransferType::Free => "free",
                    TransferType::Permanent => "permanent",
                };
                self.survey
                    .sample("transfer_fee", route, record.fee.amount.round() as i64);
                if record.origin_country_id != 0 && record.to_club_id != 0 {
                    self.survey.rate(
                        "cross_border_transfers",
                        route,
                        record.origin_country_id != country.id,
                    );
                }
                self.paths.transfer(record);
                self.event(
                    record.transfer_date,
                    record.player_id,
                    "transfer",
                    format!(
                        "from={} to={} type={:?} fee={} origin={} destination={} reason={:?}",
                        record.from_club_id,
                        record.to_club_id,
                        record.transfer_type,
                        record.fee.amount,
                        record.origin_country_id,
                        country.id,
                        record.reason
                    ),
                );
            }
            for club in &country.clubs {
                self.survey.club(club, day.weekday() == Weekday::Mon);
                if day.weekday() == Weekday::Mon {
                    self.leads(club, day);
                }
                if day.day() == 1 {
                    self.coverage(world, club, day);
                }
                for file in &club.transfer_plan.scout_monitoring {
                    if file.last_observed != day {
                        continue;
                    }
                    let id = file.player_id;
                    let stamp = (club.id, id, file.scout_staff_id);
                    if self.market.observations.insert(stamp, day) == Some(day) {
                        continue;
                    }
                    let Some(basis) = file.basis.as_ref() else {
                        continue;
                    };
                    let Some(read) = basis.evidence.as_ref() else {
                        continue;
                    };
                    let row = &read.example;
                    if basis.attended && !Self::firsthand(row.appearances, row.minutes) {
                        self.failure(
                            day,
                            id,
                            "nonparticipant",
                            format!(
                                "club={} scout={} fixture={:?}",
                                club.id, file.scout_staff_id, row.context.fixture_id
                            ),
                        );
                    }
                    if basis.attended
                        && let Some(&(_, support)) = self.market.leads.get(&(club.id, id))
                    {
                        self.event(
                            day,
                            id,
                            "tip_visit",
                            format!(
                                "club={} scout={} accounts={support} fixture={:?}",
                                club.id, file.scout_staff_id, row.context.fixture_id
                            ),
                        );
                    }
                    if row.is_loan || self.focused(id) {
                        self.event(day,id,"scout",format!("observer={} scout={} file={:?} fixture={:?} played={:?} club={:?} team={:?} opponent={:?} duty={:?} role={:?} minutes={:?} attended={} confidence={} watches={} value={}",club.id,file.scout_staff_id,file.status,row.context.fixture_id,row.context.date,row.context.club_id,row.context.team_id,row.context.opponent_team_id,basis.duty,row.position,row.minutes,basis.attended,file.confidence,file.times_watched,file.estimated_value));
                    }
                    self.rate(
                        "scout_follow_up",
                        if row.is_loan { "loan" } else { "owned" },
                        file.times_watched >= 2,
                    );
                }
            }
        }
    }
    fn deal(
        &mut self,
        world: &SimulatorData,
        n: &TransferNegotiation,
        p: &LoanPurchase,
        day: NaiveDate,
    ) {
        let player = n.player_id;
        let price = n.current_offer.base_fee.amount;
        let state = format!(
            "{:?} {:?} {:?} {} {:?}",
            n.phase, n.status, p.state, price, n.rejection_reason
        );
        if self.market.progress.get(&p.id) == Some(&state) {
            return;
        }
        self.event(
            day,
            player,
            "future_purchase",
            format!(
                "owner={} borrower={} buyer={} timing={p:?} consent={:?} wage={:?} {state}",
                n.selling_club_id,
                p.id.spell.borrower,
                n.buying_club_id,
                n.seller_agreement,
                n.current_offer.resolved_annual_wage()
            ),
        );
        self.market.progress.insert(p.id, state);
        if self.market.state(p, price) {
            self.failure(day, player, "second_terminal_state", format!("{:?}", p.id));
        }
        if !Self::approved(
            p.signed.is_some(),
            n.seller_agreement.is_some(),
            p.preference.is_some(),
        ) {
            self.failure(day, player, "missing_approval", format!("{:?}", p.id));
        }
        if let PurchaseState::Completed(at) = p.state {
            let count = world
                .country(p.id.country)
                .unwrap()
                .transfer_market
                .transfer_history
                .iter()
                .filter(|m| {
                    m.transfer_date == at
                        && m.player_id == player
                        && m.from_club_id == n.selling_club_id
                        && m.to_club_id == n.buying_club_id
                        && (m.fee.amount - price).abs() < 0.01
                })
                .count();
            if count != 1 || at < p.earliest || at > p.deadline {
                self.failure(
                    day,
                    player,
                    "wrong_delivery",
                    format!("rows={count} deal={p:?}"),
                );
            }
        }
    }
    pub fn reconcile(&mut self, world: &SimulatorData) {
        let day = world.date.date();
        let pending: Vec<_> = self.market.pending_ids().collect();
        for id in pending {
            if world
                .player(id.spell.player)
                .and_then(|p| p.future_purchase)
                .is_none_or(|c| c.id != id)
            {
                self.failure(day, id.spell.player, "lost_commitment", format!("{id:?}"));
            }
        }
        let m = &self.market;
        if (m.total - m.reserved - m.cancelled - m.settled).abs() > 0.01 {
            self.failure(day, 0, "fee_mismatch", m.balance());
        }
    }
}

impl Report {
    fn leads(&mut self, club: &Club, day: NaiveDate) {
        let plan = &club.transfer_plan;
        // Report incoming recommendations separately from the next observer's
        // own assessment. Measure follow-up only after a full week of exposure.
        for lead in plan.scout_leads(day) {
            let key = (club.id, lead.player);
            if self.market.leads.contains_key(&key) {
                continue;
            }
            self.market.leads.insert(key, (day, lead.independent));
            self.event(
                day,
                lead.player,
                "scout_tip",
                format!("listener_club={} {lead:?}", club.id),
            );
            self.rate("new_to_scouts", &lead.independent.to_string(), !lead.known);
        }
    }

    fn lead_outcomes(&mut self, world: &SimulatorData, day: NaiveDate) {
        let leads = take(&mut self.market.leads);
        for ((club, id), (heard, accounts)) in leads {
            let Some(c) = world.club(club) else {
                continue;
            };
            let plan = &c.transfer_plan;
            let response = plan.scout_monitoring.iter().any(|file| {
                file.player_id == id && file.last_observed >= heard && file.last_observed < day
            });
            self.rate("file_after_tip", &accounts.to_string(), response);
            self.event(
                day,
                id,
                "scout_response",
                format!("club={club} heard={heard} accounts={accounts} file={response}"),
            );
        }
    }
    fn coverage(&mut self, world: &SimulatorData, club: &Club, day: NaiveDate) {
        let plan = &club.transfer_plan;
        for job in &plan.scouting_assignments {
            for record in &job.observations {
                if (day - record.last_observed).num_days() > 35 {
                    continue;
                }
                let Some(player) = world.player(record.player_id) else {
                    continue;
                };
                let watched = record.first_hand_minutes() > 0;
                let follow_up = record.fixtures.len() >= 2;
                let relevant = record.assessed_potential >= job.min_ability
                    && player.position() == job.target_position;
                let current = player
                    .public_appearances(day)
                    .filter(|e| {
                        e.context
                            .date
                            .is_some_and(|d| (0..=56).contains(&(day - d).num_days()))
                    })
                    .filter(|e| {
                        e.minutes.is_some_and(|m| m >= 45)
                            && e.performance
                                .and_then(|m| m.rating)
                                .is_some_and(|r| r >= 7.3)
                    })
                    .take(3)
                    .count();
                if current >= 3 {
                    self.scout_coverage(
                        day,
                        player.id,
                        player.is_on_loan(),
                        job.scout_staff_id.is_some() && !job.completed,
                        relevant,
                        watched,
                        follow_up,
                    );
                }
            }
        }
    }
}
