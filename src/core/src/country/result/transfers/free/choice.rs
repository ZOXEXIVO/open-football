use super::competition::FreeAgentQuote;
use super::{
    EmergencySignedTerms, FreeAgentCandidate, FreeAgentMarketCalculator, FreeAgentOfferPricing,
};
use crate::club::player::happiness::Arrival;
use crate::club::player::mind::objective::Priorities;
use crate::club::player::mind::observation::CareerComparison;
use crate::transfers::deal::negotiation::FreeChoice;
use crate::transfers::gate::appraisal::Appraisal;
use crate::{Country, Person, Player};
use chrono::NaiveDate;

/// A private assessment of the search up to the day he compares jobs.
#[derive(Clone, Copy, Debug)]
pub(super) struct JobSearch {
    observed: NaiveDate,
    confirmed: bool,
    released_by: Option<u32>,
    pub(super) pressure: f32,
    security: f32,
    priorities: Priorities,
}

impl JobSearch {
    pub(super) fn read(player: &Player, date: NaiveDate, live: &[FreeAgentQuote]) -> Option<Self> {
        if !CareerComparison::enabled()
            || player.pending_pre_contract().is_some()
            || player
                .contract
                .as_ref()
                .is_some_and(|c| c.expiration >= date)
        {
            return None;
        }
        let state = player.free_agent_state()?;
        if state.free_since > date {
            return None;
        }
        let openings: Vec<_> = live.iter().map(|offer| offer.opened).collect();
        let pressure = player.pressure_before_choice(date, &openings);
        let failures = f32::from(state.failed_approach_streak.min(5)) / 5.0;
        let runway = ((f32::from(player.age(date)) - 28.0) / 7.0).clamp(0.0, 1.0);
        let ambition = (player.attributes.ambition / 20.0).clamp(0.0, 1.0);
        let security = (0.50 * pressure + 0.50 * runway + 0.22 * failures
            - 0.36 * ambition * (1.0 - runway))
            .clamp(-0.4, 1.0);
        Some(Self {
            priorities: Priorities::read(player, &player.mind_situation(date, 0, "")),
            observed: state.free_since,
            confirmed: state.known_release,
            released_by: state.last_club_id,
            pressure,
            security,
        })
    }

    pub(super) fn days_on_market(self, day: NaiveDate) -> i64 {
        (day - self.observed).num_days().max(0)
    }

    pub(super) fn terms_value(self, club: u32, terms: EmergencySignedTerms) -> f32 {
        let security = if terms.contract_years > 1 {
            self.security * 0.15
        } else {
            0.0
        };
        let reluctant = self.released_by == Some(club) && terms.contract_years <= 1;
        let job = self.priorities.job(
            FreeAgentMarketCalculator::role_score(terms.role),
            terms.contract_years > 1,
        );
        security + job - if reluctant { 0.085 } else { 0.0 }
    }

    pub(super) fn agreement(
        self,
        club: u32,
        terms: EmergencySignedTerms,
        offers: &[FreeAgentQuote],
        day: NaiveDate,
    ) -> FreeChoice {
        FreeChoice {
            arrival: self.decide(club, terms, offers, day),
            terms_value: self.terms_value(club, terms),
        }
    }

    pub(super) fn decide(
        self,
        club: u32,
        terms: EmergencySignedTerms,
        offers: &[FreeAgentQuote],
        date: NaiveDate,
    ) -> Arrival {
        let (alternatives, best_alternative, quality) = Self::alternatives(club, terms, offers);
        Arrival::after_search(
            club,
            date,
            self.observed,
            self.confirmed,
            alternatives,
            best_alternative,
            self.pressure * (1.0 - quality),
        )
    }

    /// The best competing route matters more than the length of the queue.
    /// Each club has at most one vote, including when a counter replaces its bid.
    fn alternatives(
        club: u32,
        terms: EmergencySignedTerms,
        offers: &[FreeAgentQuote],
    ) -> (u16, Option<u32>, f32) {
        let mut count = 0u16;
        let mut best = None;
        let mut quality = 0.0;
        for (i, q) in offers.iter().enumerate() {
            if q.club == club {
                continue;
            }
            if !offers[..i].iter().any(|old| old.club == q.club) {
                count = count.saturating_add(1);
            }
            let wage = (q.terms.annual_wage as f32 / terms.annual_wage.max(1) as f32).min(1.0);
            let role = FreeAgentMarketCalculator::role_score(q.terms.role);
            let security = if q.terms.contract_years > 1 { 1.0 } else { 0.5 };
            let value = 0.40 * wage + 0.40 * role + 0.20 * security;
            if value > quality || (value == quality && Some(q.club) < best) {
                quality = value;
                best = Some(q.club);
            }
        }
        let weight = match count {
            0 => 0.0,
            1 => 0.68,
            _ => 1.0,
        };
        (count, best, quality * weight)
    }
}

impl FreeAgentCandidate<'_> {
    pub(super) fn arrival_at(
        &self,
        club: u32,
        terms: EmergencySignedTerms,
        date: NaiveDate,
    ) -> Option<Arrival> {
        Some(self.search?.decide(club, terms, &self.live_offers, date))
    }

    pub(super) fn willingness(
        &self,
        buyer: u32,
        pricing: &FreeAgentOfferPricing,
        prestige: f32,
        quality: f32,
    ) -> f32 {
        let terms = pricing.signed_terms(self);
        let (pressure, adjustment) = self.search.map_or((self.career_pressure, 0.0), |search| {
            let (_, _, competition) = JobSearch::alternatives(buyer, terms, &self.live_offers);
            (
                search.pressure * (1.0 - competition),
                search.terms_value(buyer, terms),
            )
        });
        let wage =
            FreeAgentMarketCalculator::wage_score(pricing.offer_wage, pricing.reservation_wage);
        if self.search.is_some() && pressure >= 1.0 && wage > 0.0 && quality > 0.0 {
            return 1.0;
        }
        let score = FreeAgentMarketCalculator::acceptance_score(
            wage,
            FreeAgentMarketCalculator::role_score(pricing.role),
            prestige,
            quality,
            pressure,
        );
        let threshold = FreeAgentMarketCalculator::acceptance_threshold(pressure);
        FreeAgentMarketCalculator::acceptance_probability(score + adjustment, threshold)
    }
}

impl FreeChoice {
    pub(crate) fn appraise(&self, appraisal: &mut Appraisal, wage: u32, date: NaiveDate) {
        if self.arrival.accepted != date || wage == 0 {
            return;
        }
        let pressure = self.arrival.initial_relief;
        let threshold = FreeAgentMarketCalculator::acceptance_threshold;
        let concession = threshold(0.0) - threshold(pressure);
        appraisal.utility += concession + self.terms_value;
        if pressure >= 1.0
            && appraisal.floor >= 0.0
            && appraisal.place >= -0.10
            && FreeAgentMarketCalculator::wage_score(wage, appraisal.reservation_wage) > 0.0
        {
            appraisal.utility = appraisal.utility.max(0.01 - appraisal.disposition);
        }
    }
}

impl Arrival {
    pub(crate) fn register(mut self, country: &mut Country, id: u32, day: NaiveDate) {
        if let Some(club) = country.club_mut(self.club)
            && let Some(player) = club.teams.players_mut().find(|p| p.id == id)
            && player.happiness.arrival.is_none()
        {
            self.registered = day;
            player.happiness.arrival = Some(Box::new(self));
        }
    }
}
