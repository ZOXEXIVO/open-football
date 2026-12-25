use super::super::negotiations::PoolSigningTerms;
use super::*;
use crate::club::player::happiness::Arrival;
use crate::club::player::language::LanguageProfile;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::deal::offer::TransferOffer;
use crate::transfers::deal::{NegotiationPhase, NegotiationStatus, TransferNegotiation};
use crate::transfers::gate::stance::OfferViewBuilder;
use std::cmp::Ordering;

#[derive(Clone, Copy)]
pub(crate) struct FreeAgentQuote {
    pub(super) club: u32,
    pub(super) opened: NaiveDate,
    standing: f32,
    seeking_debut: bool,
    support: f32,
    pub(super) terms: EmergencySignedTerms,
    agreed: bool,
}

impl FreeAgentQuote {
    pub(super) fn in_world(data: &SimulatorData, day: NaiveDate) -> FxHashMap<u32, Vec<Self>> {
        Self::open_quotes(data, day, None)
    }

    fn open_quotes(
        data: &SimulatorData,
        day: NaiveDate,
        players: Option<&FxHashMap<u32, usize>>,
    ) -> FxHashMap<u32, Vec<Self>> {
        let viable: Vec<_> = data
            .continents
            .par_iter()
            .flat_map(|c| c.countries.par_iter())
            .flat_map_iter(|country| {
                country
                    .transfer_market
                    .negotiations
                    .values()
                    .filter_map(move |talk| {
                        if talk.selling_club_id != 0
                            || !Self::live(talk, day)
                            || players.is_some_and(|ids| !ids.contains_key(&talk.player_id))
                        {
                            return None;
                        }
                        let player = data.free_agents.find(talk.player_id)?;
                        let mut quote = Self::from_talk(
                            country,
                            talk,
                            LanguageProfile::from_languages(&player.languages),
                            &data.market_map,
                        )?;
                        if !quote.signing(country, talk).viable_in(country, player, day) {
                            return None;
                        }
                        quote.seeking_debut = player.wants_first_minutes(day);
                        Some((talk.player_id, quote))
                    })
            })
            .collect();
        let mut quotes: FxHashMap<u32, Vec<Self>> = FxHashMap::default();
        for (player, quote) in viable {
            quotes.entry(player).or_default().push(quote);
        }
        if CareerComparison::enabled() {
            for offers in quotes.values_mut() {
                Self::deduplicate(offers);
            }
        }
        quotes
    }

    fn live(talk: &TransferNegotiation, date: NaiveDate) -> bool {
        talk.status.is_active()
            && talk.created_date <= date
            && talk.expiry_date >= date
            && matches!(
                talk.phase,
                NegotiationPhase::PersonalTerms { .. }
                    | NegotiationPhase::MedicalAndFinalization { .. }
            )
    }

    fn signing(&self, country: &Country, talk: &TransferNegotiation) -> GlobalFreeAgentSigning {
        GlobalFreeAgentSigning {
            agreed_terms: talk.current_offer.personal_terms.clone(),
            negotiation_id: Some(talk.id),
            player_id: talk.player_id,
            player_name: String::new(),
            buying_country_id: country.id,
            buying_club_id: self.club,
            reason: talk.reason.clone(),
            terms: Some(self.terms),
        }
    }

    pub(super) fn domestic(
        country: &Country,
        player: &Player,
        date: NaiveDate,
        map: &MarketMap,
    ) -> Vec<Self> {
        if player.free_agent_state().is_none() || !CareerComparison::enabled() {
            return Vec::new();
        }
        let language = LanguageProfile::from_languages(&player.languages);
        let mut quotes = Vec::new();
        for talk in country.transfer_market.negotiations.values() {
            if talk.player_id == player.id
                && Self::live(talk, date)
                && let Some(q) = Self::from_talk(country, talk, language, map)
                && q.signing(country, talk).viable_in(country, player, date)
            {
                quotes.push(q);
            }
        }
        Self::deduplicate(&mut quotes);
        quotes
    }

    fn deduplicate(offers: &mut Vec<Self>) {
        offers.sort_by(|a, b| {
            a.club
                .cmp(&b.club)
                .then_with(|| b.agreed.cmp(&a.agreed))
                .then_with(|| b.opened.cmp(&a.opened))
                .then_with(|| b.terms.annual_wage.cmp(&a.terms.annual_wage))
                .then_with(|| b.terms.contract_years.cmp(&a.terms.contract_years))
                .then_with(|| {
                    FreeAgentMarketCalculator::role_score(b.terms.role)
                        .total_cmp(&FreeAgentMarketCalculator::role_score(a.terms.role))
                })
        });
        offers.dedup_by_key(|offer| offer.club);
    }

    fn from_talk(
        country: &Country,
        talk: &TransferNegotiation,
        language: LanguageProfile,
        map: &MarketMap,
    ) -> Option<Self> {
        let terms = PoolSigningTerms::from_personal(
            talk.current_offer.personal_terms.as_ref(),
            talk.offered_salary,
        )?;
        let team = country.club(talk.buying_club_id)?.first_team()?;
        let support = OfferViewBuilder::support_at(
            country,
            team,
            talk.player_id,
            language,
            talk.current_offer.personal_terms.as_ref(),
            map,
        );
        Some(Self {
            club: talk.buying_club_id,
            opened: talk.created_date,
            seeking_debut: false,
            terms,
            support,
            standing: talk.buying_club_reputation,
            agreed: matches!(talk.phase, NegotiationPhase::MedicalAndFinalization { .. })
                || talk.status == NegotiationStatus::Accepted,
        })
    }

    fn preference(&self, ambition: f32, max_wage: u32) -> f32 {
        let role = match (self.seeking_debut, self.terms.role) {
            (true, BuyerRoleFit::YouthProspect) => 0.1,
            (true, BuyerRoleFit::Backup | BuyerRoleFit::Rotation) => 0.65,
            _ => FreeAgentMarketCalculator::role_score(self.terms.role),
        };
        let coaching = self
            .terms
            .pitch
            .and_then(|p| p.coaching)
            .map_or(0.0, |_| 0.045 * ambition);
        (0.50 - 0.13 * ambition) * role
            + 0.4 * (self.terms.annual_wage as f32 / max_wage.max(1) as f32)
            + (0.10 + 0.13 * ambition) * self.standing
            + coaching
            + 0.4 * self.support
    }

    fn value(self, ambition: f32, max_wage: u32, search: Option<JobSearch>) -> f32 {
        self.preference(ambition, max_wage)
            + search.map_or(0.0, |s| s.terms_value(self.club, self.terms))
    }

    fn compare(
        self,
        other: Self,
        ambition: f32,
        max_wage: u32,
        search: Option<JobSearch>,
    ) -> Ordering {
        self.agreed
            .cmp(&other.agreed)
            .then_with(|| {
                self.value(ambition, max_wage, search)
                    .total_cmp(&other.value(ambition, max_wage, search))
            })
            .then_with(|| other.club.cmp(&self.club))
            .then_with(|| self.terms.contract_years.cmp(&other.terms.contract_years))
            .then_with(|| self.terms.annual_wage.cmp(&other.terms.annual_wage))
    }

    fn counter(&self, rival: &Self, opening: u32) -> u32 {
        let extra_role = (FreeAgentMarketCalculator::role_score(rival.terms.role)
            - FreeAgentMarketCalculator::role_score(self.terms.role))
        .max(0.0);
        let matching = (f64::from(rival.terms.annual_wage) * (1.0 + 0.12 * f64::from(extra_role)))
            .ceil() as u32;
        self.terms
            .annual_wage
            .max(matching.min(opening.saturating_add(opening / 8)))
    }

    pub(crate) fn consider_domestic(
        country: &mut Country,
        id: u32,
        day: NaiveDate,
        map: &MarketMap,
    ) {
        let Some(talk) = country.transfer_market.negotiations.get(&id) else {
            return;
        };
        if talk.selling_club_id == 0
            || talk.free_agent_arrival.is_none()
            || !matches!(talk.phase, NegotiationPhase::PersonalTerms { .. })
        {
            return;
        }
        let Some(player) = country.player(talk.player_id) else {
            return;
        };
        let live = Self::domestic(country, player, day, map);
        let choice = JobSearch::read(player, day, &live).and_then(|search| {
            let own = live.iter().find(|q| q.club == talk.buying_club_id)?;
            Some(Box::new(search.agreement(own.club, own.terms, &live, day)))
        });
        if let Some(talk) = country.transfer_market.negotiations.get_mut(&id) {
            talk.free_choice = choice;
        }
    }

    fn record_choice(
        self,
        talk: &mut TransferNegotiation,
        player: &GlobalFreeAgentSummary,
        date: NaiveDate,
    ) {
        talk.free_choice = player.search.map(|search| {
            Box::new(search.agreement(self.club, self.terms, &player.live_offers, date))
        });
    }

    pub(crate) fn consider_rival(
        country: &mut Country,
        id: u32,
        pool: &[GlobalFreeAgentSummary],
        date: NaiveDate,
    ) -> bool {
        let Some(talk) = country.transfer_market.negotiations.get_mut(&id) else {
            return true;
        };
        if talk.selling_club_id != 0
            || !talk.status.is_active()
            || !matches!(talk.phase, NegotiationPhase::PersonalTerms { .. })
        {
            return true;
        }
        talk.free_choice = None;
        let Some(player) = pool
            .iter()
            .find(|p| p.player_id == talk.player_id && !p.live_offers.is_empty())
        else {
            return true;
        };
        let Some(mut own) = player
            .live_offers
            .iter()
            .find(|q| q.club == talk.buying_club_id)
            .copied()
        else {
            return true;
        };
        let Some(current) = PoolSigningTerms::from_personal(
            talk.current_offer.personal_terms.as_ref(),
            talk.offered_salary,
        ) else {
            return true;
        };
        own.terms = current;
        let opening = talk.opening_salary.unwrap_or(own.terms.annual_wage);
        let costs = talk.current_offer.personal_terms.as_ref().map_or(0.0, |t| {
            f64::from(t.agent_fee.unwrap_or(0)) + f64::from(t.signing_bonus.unwrap_or(0))
        });
        let youth = talk.current_offer.youth_team();
        own.record_choice(talk, player, date);
        let max_wage = player
            .live_offers
            .iter()
            .map(|q| q.terms.annual_wage)
            .max()
            .unwrap_or(1)
            .max(own.terms.annual_wage);
        let Some(rival) = player
            .live_offers
            .iter()
            .filter(|q| q.club != own.club)
            .max_by(|a, b| a.compare(**b, player.ambition_drive, max_wage, player.search))
        else {
            return true;
        };
        let wage = own.counter(rival, opening);
        if !rival.agreed
            && wage > own.terms.annual_wage
            && ClubView::can_reserve_offer_during(
                country,
                own.club,
                player.player_id,
                Some(player.nationality_country_id),
                costs,
                wage,
                ArrivalTerm::permanent(date, own.terms.contract_years),
                youth,
            )
        {
            own.terms.annual_wage = wage;
        }
        let Some(talk) = country.transfer_market.negotiations.get_mut(&id) else {
            return true;
        };
        talk.disclosed_offer = Some((
            date,
            rival.club,
            rival.terms.annual_wage,
            rival.terms.to_personal_terms().squad_status_promise,
        ));
        if own.terms.annual_wage > talk.offered_salary.unwrap_or(0) {
            talk.raise_offered_salary(own.terms.annual_wage);
            own.record_choice(talk, player, date);
        }
        !own.compare(
            *rival,
            player.ambition_drive,
            own.terms.annual_wage.max(max_wage),
            player.search,
        )
        .is_lt()
    }
}

impl GlobalFreeAgentSigning {
    pub(super) fn personal_terms(&self) -> Option<PersonalTermsOffer> {
        self.agreed_terms
            .clone()
            .or_else(|| self.terms.map(EmergencySignedTerms::to_personal_terms))
    }

    fn viable(&self, data: &SimulatorData, date: NaiveDate) -> bool {
        let Some(slot) = data.free_agents.slot_of(self.player_id) else {
            return false;
        };
        let player = &data.free_agents[slot];
        let Some(country) = data.country(self.buying_country_id) else {
            return false;
        };
        self.viable_in(country, player, date)
    }

    fn viable_in(&self, country: &Country, player: &Player, date: NaiveDate) -> bool {
        if self
            .terms
            .is_some_and(|t| t.annual_wage == 0 || t.contract_years == 0)
        {
            return false;
        }
        let Some(club) = country.club(self.buying_club_id) else {
            return false;
        };
        let group = player.position().position_group();
        let fit = SquadFitSnapshot::build(
            club,
            group,
            date,
            SquadRegistrationLimits::new(country.id, &country.regulations),
        );
        if self
            .agreed_terms
            .as_ref()
            .and_then(PersonalTermsOffer::agreed_youth_team)
            .is_none()
            && !fit.is_emergency()
            && fit.would_be_surplus(
                AbilityEstimator::level_on(player, date),
                PotentialEstimator::observable_ceiling(player, date),
                player.age(date),
            )
        {
            return false;
        }
        let Some(agreed) = self.terms else {
            return true;
        };
        let mut offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), club.id, date);
        offer.personal_terms = self.personal_terms();
        let costs = offer.personal_terms.as_ref().map_or(0.0, |t| {
            f64::from(t.agent_fee.unwrap_or(0)) + f64::from(t.signing_bonus.unwrap_or(0))
        });
        if !ClubView::can_reserve_offer_during(
            country,
            club.id,
            self.player_id,
            Some(player.country_id),
            costs,
            agreed.annual_wage,
            ArrivalTerm::permanent(date, agreed.contract_years),
            offer.youth_team(),
        ) {
            return false;
        }
        let promised = offer
            .personal_terms
            .as_ref()
            .and_then(|t| t.squad_status_promise);
        ArrivalProjection::prepare(
            country,
            ArrivalCandidate::observed(player, date),
            &mut offer,
            false,
            false,
            date,
        ) && offer
            .personal_terms
            .as_ref()
            .and_then(|t| t.squad_status_promise)
            == promised
    }

    fn set_wage(&mut self, wage: u32) {
        if let Some(terms) = &mut self.terms {
            terms.annual_wage = wage;
        }
        if let Some(terms) = &mut self.agreed_terms {
            terms.annual_wage = Some(wage);
        }
    }

    pub(super) fn accepted_job(
        &self,
        data: &SimulatorData,
        day: NaiveDate,
        offers: &[FreeAgentQuote],
    ) -> Option<Arrival> {
        let player = data.free_agents.find(self.player_id)?;
        if let Some(id) = self.negotiation_id {
            let talk = data
                .country(self.buying_country_id)?
                .transfer_market
                .negotiations
                .get(&id)?;
            let choice = &talk.free_choice.as_deref()?.arrival;
            return (choice.club == self.buying_club_id
                && choice.accepted <= day
                && player.free_agent_state()?.free_since == choice.observed_since)
                .then_some(*choice);
        }
        let search = JobSearch::read(player, day, offers)?;
        Some(search.decide(self.buying_club_id, self.terms?, offers, day))
    }

    fn quote(&self, data: &SimulatorData) -> Option<FreeAgentQuote> {
        let country = data.country(self.buying_country_id)?;
        let club = country.clubs.iter().find(|c| c.id == self.buying_club_id)?;
        let player = data.free_agents.find(self.player_id)?;
        let support = OfferViewBuilder::support_at(
            country,
            club.teams.main()?,
            player.id,
            LanguageProfile::from_languages(&player.languages),
            self.agreed_terms.as_ref(),
            &data.market_map,
        );
        Some(FreeAgentQuote {
            club: club.id,
            opened: data.date.date(),
            seeking_debut: player.wants_first_minutes(data.date.date()),
            terms: self.terms?,
            support,
            standing: club
                .teams
                .main()
                .map_or(0.0, |t| t.reputation.overall_score()),
            agreed: self.negotiation_id.is_some(),
        })
    }
}

impl GlobalFreeAgentPool {
    pub(crate) fn settle_offers(
        data: &mut SimulatorData,
        offers: impl Iterator<Item = GlobalFreeAgentSigning>,
        date: NaiveDate,
    ) -> Vec<u32> {
        let mut by_player: FxHashMap<u32, usize> = FxHashMap::default();
        let mut groups: Vec<Vec<GlobalFreeAgentSigning>> = Vec::new();
        for offer in offers {
            let at = *by_player.entry(offer.player_id).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[at].push(offer);
        }
        let mut signed = Vec::new();
        if CareerComparison::enabled() {
            groups.sort_unstable_by_key(|group| group[0].player_id);
        }
        if groups.is_empty() {
            return signed;
        }
        let outstanding = FreeAgentQuote::open_quotes(data, date, Some(&by_player));
        for mut offers in groups {
            let rivals = outstanding
                .get(&offers[0].player_id)
                .map_or(&[][..], Vec::as_slice);
            let (waits_for, mut choices) = Self::compare_offers(data, date, &mut offers, rivals);
            for offer in offers {
                if !waits_for.contains(&offer.buying_club_id)
                    && offer.viable(data, date)
                    && Self::execute_signing(data, &offer, date, &choices)
                {
                    signed.push(offer.player_id);
                } else {
                    choices.retain(|q| q.club != offer.buying_club_id);
                    Self::close_offer(data, &offer);
                }
            }
        }
        signed
    }

    fn compare_offers(
        data: &SimulatorData,
        date: NaiveDate,
        offers: &mut [GlobalFreeAgentSigning],
        rivals: &[FreeAgentQuote],
    ) -> (Vec<u32>, Vec<FreeAgentQuote>) {
        if offers.len() == 1 && rivals.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let mut quotes: Vec<_> = offers
            .iter()
            .filter(|o| o.viable(data, date))
            .filter_map(|o| o.quote(data))
            .chain(rivals.iter().copied())
            .collect();
        if CareerComparison::enabled() {
            FreeAgentQuote::deduplicate(&mut quotes);
        }
        let search = data
            .free_agents
            .find(offers[0].player_id)
            .and_then(|p| JobSearch::read(p, date, &quotes));
        let ambition = offers
            .first()
            .and_then(|o| data.free_agents.slot_of(o.player_id))
            .map_or(0.5, |i| {
                (data.free_agents[i].attributes.ambition / 20.0).clamp(0.0, 1.0)
            });
        let max_wage = quotes
            .iter()
            .map(|q| q.terms.annual_wage)
            .max()
            .unwrap_or(1);
        for offer in offers.iter_mut().filter(|o| o.negotiation_id.is_none()) {
            let Some(own) = offer.quote(data) else {
                continue;
            };
            let Some(rival) = quotes
                .iter()
                .filter(|q| q.club != own.club && !q.agreed)
                .max_by(|a, b| a.compare(**b, ambition, max_wage, search))
            else {
                continue;
            };
            let wage = own.counter(rival, own.terms.annual_wage);
            if wage > own.terms.annual_wage {
                offer.set_wage(wage);
                if !offer.viable(data, date) {
                    offer.set_wage(own.terms.annual_wage);
                }
            }
        }
        quotes.clear();
        quotes.extend(
            offers
                .iter()
                .filter(|o| o.viable(data, date))
                .filter_map(|o| o.quote(data)),
        );
        quotes.extend_from_slice(rivals);
        if CareerComparison::enabled() {
            FreeAgentQuote::deduplicate(&mut quotes);
        }
        let max_wage = quotes
            .iter()
            .map(|q| q.terms.annual_wage)
            .max()
            .unwrap_or(1);
        offers.sort_by(|a, b| match (a.quote(data), b.quote(data)) {
            (Some(a), Some(b)) => b.compare(a, ambition, max_wage, search),
            (a, b) => b.is_some().cmp(&a.is_some()),
        });
        let waits_for = offers
            .iter()
            .filter_map(|offer| {
                let own = offer.quote(data)?;
                rivals
                    .iter()
                    .any(|r| {
                        r.club != own.club && r.compare(own, ambition, max_wage, search).is_gt()
                    })
                    .then_some(own.club)
            })
            .collect();
        (waits_for, quotes)
    }

    fn close_offer(data: &mut SimulatorData, offer: &GlobalFreeAgentSigning) {
        let (country, buyer, player) = (
            offer.buying_country_id,
            offer.buying_club_id,
            offer.player_id,
        );
        if let Some(id) = offer.negotiation_id
            && !TransferExecutor::claim_registration(data, country, buyer, player, id)
        {
            return;
        }
        let Some(destination) = data.country_mut(country) else {
            return;
        };
        destination
            .transfer_market
            .pool_arrivals
            .remove(&(buyer, player));
        if let Some(id) = offer.negotiation_id
            && let Some(n) = destination.transfer_market.negotiations.get_mut(&id)
            && n.status == NegotiationStatus::Accepted
        {
            n.reject();
            if let Some(club) = destination.club_mut(buyer) {
                club.transfer_plan.forget_player(player);
            }
            ApproachPass::on_negotiation_resolved(destination, buyer, player, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::competitions::global::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
    use std::iter::once;

    struct Offers;

    impl Offers {
        fn world() -> SimulatorData {
            let date = TestDate::today();
            let countries = [(1, 100, 8_000), (2, 200, 3_900)]
                .into_iter()
                .map(|(id, club, standing)| {
                    TestCountry::new(id)
                        .clubs(vec![
                            TestClub::new(club)
                                .location_country_id(id)
                                .reputation(standing)
                                .balance(8_000_000)
                                .build(),
                        ])
                        .build()
                })
                .collect();
            let mut world = SimulatorData::new(
                date.and_hms_opt(12, 0, 0).unwrap(),
                vec![Continent::new(1, "Europe".into(), countries, vec![])],
                GlobalCompetitions::new(vec![]),
            );
            let mut player = TestPlayer::new(12)
                .position(PlayerPositionType::Goalkeeper)
                .age(19)
                .ability(145)
                .skills_match_ability()
                .proven()
                .build();
            player.contract = None;
            player.attributes.ambition = 6.0;
            world.free_agents.push(player);
            world
        }

        fn offer(club: u32, wage: u32, role: BuyerRoleFit) -> GlobalFreeAgentSigning {
            let terms = EmergencySignedTerms {
                annual_wage: wage,
                contract_years: 2,
                role,
                pitch: None,
                pitch_eligible: None,
            };
            GlobalFreeAgentSigning {
                agreed_terms: Some(terms.to_personal_terms()),
                player_id: 12,
                player_name: "Keeper".into(),
                buying_country_id: club / 100,
                buying_club_id: club,
                reason: TransferReason::key("signing_reason_depth_cover"),
                negotiation_id: None,
                terms: Some(terms),
            }
        }

        fn pending(
            world: &mut SimulatorData,
            club: u32,
            wage: u32,
            role: BuyerRoleFit,
            medical: bool,
        ) {
            let date = world.date.date();
            let signing = Self::offer(club, wage, role);
            let mut offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), club, date);
            offer.personal_terms = signing.agreed_terms;
            let mut talk = TransferNegotiation::new(
                1,
                12,
                0,
                0,
                club,
                offer,
                date,
                0.4,
                if club == 200 { 0.39 } else { 0.8 },
                19,
                0.3,
            );
            talk.advance_to_personal_terms(date);
            talk.open_salary_at(wage);
            if medical {
                talk.advance_to_medical(date);
            }
            world
                .country_mut(club / 100)
                .unwrap()
                .transfer_market
                .negotiations
                .insert(1, talk);
        }
    }

    #[test]
    fn football_objective_m01_a_released_prospect_prefers_a_supported_senior_route() {
        use crate::PlayerSquadStatus;
        let mut world = Offers::world();
        let today = world.date.date();
        let player = &mut world.free_agents[0];
        player.ensure_free_agent_state(today, 5000);
        player.free_agent_state.as_mut().unwrap().last_squad_status =
            PlayerSquadStatus::DecentYoungster;
        let academy = Offers::offer(100, 30000, BuyerRoleFit::YouthProspect)
            .quote(&world)
            .unwrap();
        let senior = Offers::offer(100, 30000, BuyerRoleFit::Rotation)
            .quote(&world)
            .unwrap();
        assert!(senior.seeking_debut);
        assert!(senior.preference(0.7, 30000) > academy.preference(0.7, 30000));
    }

    #[test]
    fn smaller_club_wins_with_an_affordable_first_team_role_and_only_one_registration() {
        let date = TestDate::today();
        let mut world = Offers::world();
        let offers = [
            Offers::offer(100, 21_000, BuyerRoleFit::Backup),
            Offers::offer(200, 20_000, BuyerRoleFit::Starter),
        ];
        assert!(offers.iter().all(|o| o.viable(&world, date)));
        assert_eq!(
            GlobalFreeAgentPool::settle_offers(&mut world, offers.into_iter(), date),
            vec![12]
        );
        let signed = world
            .club(200)
            .unwrap()
            .teams
            .main()
            .unwrap()
            .players
            .find(12)
            .unwrap();
        assert_eq!(signed.contract.as_ref().unwrap().salary, 21_000);
        assert!(
            world
                .club(100)
                .unwrap()
                .teams
                .main()
                .unwrap()
                .players
                .find(12)
                .is_none()
        );
        assert_eq!(
            world
                .country(2)
                .unwrap()
                .transfer_market
                .transfer_history
                .len(),
            1
        );
        assert_eq!(
            world.country(2).unwrap().transfer_market.transfer_history[0]
                .fee
                .amount,
            0.0
        );
    }

    #[test]
    fn zero_fee_development_registration_settles_only_its_agreed_costs() {
        use crate::context::{GlobalContext, SimulationContext};
        use crate::transfers::pipeline::TransferNeedReason;
        use chrono::Datelike;
        let date = TestDate::today();
        let mut world = Offers::world();
        let mut offer = Offers::offer(200, 24_000, BuyerRoleFit::Starter);
        offer.reason =
            TransferReason::key(TransferNeedReason::DevelopmentSigning.as_signing_reason_key());
        offer.agreed_terms = Some(offer.terms.unwrap().for_request(&offer.reason));
        let club = world.club_mut(200).unwrap();
        club.finance.wage_budget = Some(CurrencyValue::new(200_000.0, Currency::Usd));
        club.finance.transfer_budget = Some(CurrencyValue::new(0.0, Currency::Usd));
        assert!(!GlobalFreeAgentPool::register(
            &mut world, &offer, date, false, None
        ));
        assert!(world.free_agents.find(12).is_some());
        world.club_mut(200).unwrap().finance.transfer_budget =
            Some(CurrencyValue::new(2_000_000.0, Currency::Usd));
        let balance = world.club(200).unwrap().finance.balance.balance;
        assert!(GlobalFreeAgentPool::register(
            &mut world, &offer, date, false, None
        ));
        assert!(!GlobalFreeAgentPool::register(
            &mut world, &offer, date, false, None
        ));
        let club = world.club_mut(200).unwrap();
        assert_eq!(balance - club.finance.balance.balance, 1_000);
        let payday = date
            .checked_add_months(chrono::Months::new(1))
            .unwrap()
            .with_day(1)
            .unwrap();
        let ctx = GlobalContext::new(SimulationContext::new(payday.and_hms_opt(0, 0, 0).unwrap()))
            .with_country(2)
            .with_club(200, "Buyer");
        club.simulate(ctx);
        let h = &club.finance.development.players[&12][0];
        assert_eq!(
            (h.acquisition, h.agent, h.signing_bonus, h.wages),
            (Some(0), 1000, 2000, 2000)
        );
        assert_eq!(h.realised_net(), None);
        assert!(h.original.prospect_appraisal.is_some());
    }

    #[test]
    fn a_quick_offer_waits_for_the_medical_the_player_already_agreed_to() {
        let date = TestDate::today();
        let mut world = Offers::world();
        Offers::pending(&mut world, 100, 20_000, BuyerRoleFit::Backup, true);
        let quick = Offers::offer(200, 25_000, BuyerRoleFit::Starter);
        assert!(quick.viable(&world, date));
        assert!(GlobalFreeAgentPool::settle_offers(&mut world, once(quick), date).is_empty());
        assert!(world.free_agents.find(12).is_some());
        assert!(
            world.country(1).unwrap().transfer_market.negotiations[&1]
                .status
                .is_active()
        );
    }

    #[test]
    fn a_real_rival_is_disclosed_and_a_counter_is_limited_by_wage_room() {
        let date = TestDate::today();
        let mut world = Offers::world();
        Offers::pending(&mut world, 100, 20_000, BuyerRoleFit::Starter, false);
        Offers::pending(&mut world, 200, 22_000, BuyerRoleFit::Starter, false);
        let pool = GlobalFreeAgentPool::snapshot(&mut world, date);
        let country = world.country_mut(1).unwrap();
        assert!(FreeAgentQuote::consider_rival(country, 1, &pool, date));
        let own = &country.transfer_market.negotiations[&1];
        assert_eq!(own.offered_salary, Some(22_000));
        assert_eq!(own.disclosed_offer.as_ref().unwrap().1, 200);
        let mut world = Offers::world();
        Offers::pending(&mut world, 100, 20_000, BuyerRoleFit::Backup, false);
        Offers::pending(&mut world, 200, 25_000, BuyerRoleFit::Starter, false);
        world.club_mut(100).unwrap().finance.wage_budget =
            Some(CurrencyValue::new(20_000.0, Currency::Usd));
        let pool = GlobalFreeAgentPool::snapshot(&mut world, date);
        let country = world.country_mut(1).unwrap();
        assert!(!FreeAgentQuote::consider_rival(country, 1, &pool, date));
        assert_eq!(
            country.transfer_market.negotiations[&1].offered_salary,
            Some(20_000)
        );
    }

    impl Offers {
        fn applicant(days: i64, age: u8) -> SimulatorData {
            use crate::club::player::transfer::ReleaseContext;
            use chrono::Duration;
            let mut world = Self::world();
            let date = world.date.date() - Duration::days(days);
            let player = &mut world.free_agents[0];
            player.birth_date = TestPlayer::new(12).age(age).build().birth_date;
            player.enter_free_agent_market(ReleaseContext {
                date,
                last_club_id: Some(100),
                last_country_id: Some(1),
                last_country_reputation: 6000,
                last_league_reputation: 7000,
                last_club_reputation_score: 0.6,
                last_salary: 25000,
                last_squad_status: PlayerSquadStatus::FirstTeamRegular,
            });
            world
        }

        fn sign(mut world: SimulatorData, bids: Vec<GlobalFreeAgentSigning>) -> Arrival {
            let date = world.date.date();
            assert_eq!(
                GlobalFreeAgentPool::settle_offers(&mut world, bids.into_iter(), date),
                vec![12]
            );
            assert!(world.free_agents.find(12).is_none());
            let player = world.continents[0]
                .countries
                .iter()
                .find_map(|c| c.player(12))
                .unwrap();
            assert!(player.free_agent_state().is_none());
            **player.happiness.arrival.as_ref().unwrap()
        }
    }

    #[test]
    fn a_free_player_can_wait_for_a_live_starting_job_and_has_no_owner_to_petition() {
        let world = Offers::applicant(4, 25);
        let date = world.date.date();
        let player = &world.free_agents[0];
        let mut bids = [Offers::offer(100, 16000, BuyerRoleFit::Backup)];
        let regular = Offers::offer(200, 30000, BuyerRoleFit::Starter)
            .quote(&world)
            .unwrap();
        let (wait, _) = GlobalFreeAgentPool::compare_offers(&world, date, &mut bids, &[regular]);
        assert_eq!(wait, [100]);
        let (wait, _) = GlobalFreeAgentPool::compare_offers(&world, date, &mut bids, &[]);
        assert!(wait.is_empty());
        assert!(player.contract.is_none() && player.placement().is_none());
        assert!(player.objective_request(date).is_none());
    }

    #[test]
    fn free_choice_f02() {
        let world = Offers::applicant(4, 25);
        let date = world.date.date();
        let cover = Offers::offer(100, 16000, BuyerRoleFit::Backup)
            .quote(&world)
            .unwrap();
        let regular = Offers::offer(200, 30000, BuyerRoleFit::Starter)
            .quote(&world)
            .unwrap();
        let another = FreeAgentQuote {
            club: 300,
            ..regular
        };
        let queue = [regular, another, regular, cover];
        let search = JobSearch::read(&world.free_agents[0], date, &queue).unwrap();
        assert!(cover.compare(regular, 0.4, 30000, Some(search)).is_lt());
        let job = search.decide(100, cover.terms, &queue, date);
        assert_eq!((job.alternatives, job.best_alternative), (2, Some(200)));
    }

    #[test]
    fn free_choice_f03() {
        use chrono::Duration;
        let mut world = Offers::applicant(450, 35);
        let day = world.date.date();
        Offers::pending(&mut world, 100, 22000, BuyerRoleFit::Starter, false);
        let decide = |world: &SimulatorData| {
            let active = FreeAgentQuote::in_world(world, day);
            let live = active.get(&12).map_or(&[][..], Vec::as_slice);
            Offers::offer(200, 21000, BuyerRoleFit::Backup)
                .accepted_job(world, day, live)
                .unwrap()
        };
        let live = decide(&world);
        world
            .country_mut(1)
            .unwrap()
            .transfer_market
            .negotiations
            .get_mut(&1)
            .unwrap()
            .expiry_date = day - Duration::days(1);
        let expired = decide(&world);
        assert_eq!((live.alternatives, expired.alternatives), (1, 0));
        assert!(expired.initial_relief > live.initial_relief);
    }

    #[test]
    fn free_choice_f04() {
        let mut world = Offers::applicant(4, 25);
        let day = world.date.date();
        Offers::pending(&mut world, 100, 25000, BuyerRoleFit::Starter, false);
        Offers::pending(&mut world, 200, 35000, BuyerRoleFit::Starter, false);
        world
            .country_mut(1)
            .unwrap()
            .transfer_market
            .negotiations
            .get_mut(&1)
            .unwrap()
            .reject();
        world.club_mut(200).unwrap().finance.wage_budget =
            Some(CurrencyValue::new(1.0, Currency::Usd));
        assert!(FreeAgentQuote::in_world(&world, day).is_empty());
        let man = &mut world.free_agents[0];
        let terms = Offers::offer(200, 21000, BuyerRoleFit::Backup)
            .terms
            .unwrap();
        let before = JobSearch::read(man, day, &[]).unwrap();
        man.free_agent_state
            .as_mut()
            .unwrap()
            .failed_approach_streak = 4;
        man.on_offer_rejected(day);
        let after = JobSearch::read(man, day, &[]).unwrap();
        assert!(after.terms_value(200, terms) > before.terms_value(200, terms));
        assert_eq!(after.decide(200, terms, &[], day).alternatives, 0);
    }

    #[test]
    fn free_choice_f05() {
        let world = Offers::applicant(430, 35);
        let young = Offers::applicant(1, 24);
        let day = world.date.date();
        let long = Offers::offer(200, 20000, BuyerRoleFit::Backup)
            .quote(&world)
            .unwrap();
        let mut short = long;
        short.terms.contract_years = 1;
        short.terms.annual_wage = 21000;
        let older = JobSearch::read(&world.free_agents[0], day, &[]);
        let ambitious = JobSearch::read(&young.free_agents[0], day, &[]);
        assert!(long.compare(short, 0.3, 21000, older).is_gt());
        assert!(long.compare(short, 0.3, 21000, ambitious).is_lt());
    }

    #[test]
    fn free_choice_f06() {
        let world = Offers::applicant(395, 32);
        let mut old = Offers::offer(100, 24000, BuyerRoleFit::Backup)
            .quote(&world)
            .unwrap();
        old.terms.contract_years = 1;
        let fresh = FreeAgentQuote { club: 200, ..old };
        let search = JobSearch::read(&world.free_agents[0], world.date.date(), &[]);
        assert!(fresh.compare(old, 0.5, 24000, search).is_gt());
        assert!(fresh.compare(old, 0.5, 24000, None).is_lt());
    }

    #[test]
    fn free_choice_f07() {
        let mut world = Offers::applicant(400, 35);
        let date = world.date.date();
        let mut offer = Offers::offer(200, 21000, BuyerRoleFit::Backup);
        let projected = offer.agreed_terms.as_mut().unwrap();
        projected.contract_years = Some(0);
        offer.terms.as_mut().unwrap().contract_years = 0;
        assert!(!offer.viable(&world, date));
        assert!(GlobalFreeAgentPool::settle_offers(&mut world, once(offer), date).is_empty());
        let player = &world.free_agents[0];
        assert!(player.happiness.arrival.is_none() && player.free_agent_state().is_some());
    }

    #[test]
    fn free_choice_f08() {
        let sole = Offers::sign(
            Offers::applicant(460, 36),
            vec![Offers::offer(200, 21000, BuyerRoleFit::Starter)],
        );
        let queue = Offers::sign(
            Offers::applicant(460, 36),
            vec![
                Offers::offer(200, 21000, BuyerRoleFit::Starter),
                Offers::offer(100, 20000, BuyerRoleFit::Rotation),
            ],
        );
        assert_eq!(
            (sole.club, sole.alternatives, sole.initial_relief),
            (200, 0, 1.0)
        );
        assert_eq!(sole.unemployed_since, Some(sole.observed_since));
        assert_eq!(queue.alternatives, 1);
        assert!(queue.initial_relief < sole.initial_relief);
    }

    #[test]
    fn free_choice_f09() {
        let offers = |reverse: bool| {
            let mut bids = vec![
                Offers::offer(200, 21000, BuyerRoleFit::Starter),
                Offers::offer(100, 20000, BuyerRoleFit::Backup),
                Offers::offer(100, 20000, BuyerRoleFit::Backup),
            ];
            if reverse {
                bids.reverse();
            }
            Offers::sign(Offers::applicant(430, 32), bids)
        };
        let arrival = offers(false);
        assert_eq!(arrival, offers(true));
        assert_eq!(
            (arrival.club, arrival.alternatives, arrival.best_alternative),
            (200, 1, Some(100))
        );
    }

    #[test]
    fn free_choice_f10() {
        let mut world = Offers::applicant(430, 33);
        let day = world.date.date();
        let man = &mut world.free_agents[0];
        man.contract = TestPlayer::new(12)
            .contract_until(25000, day.succ_opt().unwrap())
            .build()
            .contract;
        assert!(man.contract.is_some());
        assert!(JobSearch::read(man, day, &[]).is_none());
        man.stage_pre_contract(
            PreContractAgreement {
                agreed_on: day,
                annual_wage: 22000,
                contract_years: 2,
                to_club_id: 200,
                to_country_id: 2,
                mandate: None,
                signing_reason: None,
                request_id: None,
                pitch: None,
                pitch_eligible: None,
                playing_time: None,
                promised_status: None,
            },
            day,
        );
        man.contract = None;
        assert!(JobSearch::read(man, day, &[]).is_none());
    }

    #[test]
    fn free_choice_f11() {
        let mut world = Offers::world();
        let day = world.date.date();
        world.free_agents[0].ensure_free_agent_state(day, 5000);
        let job = Offers::sign(
            world,
            vec![Offers::offer(200, 21000, BuyerRoleFit::Starter)],
        );
        assert_eq!(job.unemployed_since, None);
        assert_eq!(job.observed_since, day);
        assert!(job.initial_relief < 0.2);
    }

    #[test]
    fn agreed_choice_is_frozen_before_a_late_bid() {
        use chrono::Duration;
        let mut world = Offers::applicant(445, 35);
        let day = world.date.date();
        Offers::pending(&mut world, 100, 24000, BuyerRoleFit::Starter, false);
        let pool = GlobalFreeAgentPool::snapshot(&mut world, day);
        let country = world.country_mut(1).unwrap();
        assert!(FreeAgentQuote::consider_rival(country, 1, &pool, day));
        let talk = country.transfer_market.negotiations.get_mut(&1).unwrap();
        talk.advance_to_medical(day);
        let mut signing = Offers::offer(100, 24000, BuyerRoleFit::Starter);
        signing.negotiation_id = Some(1);
        let late = Offers::offer(200, 28000, BuyerRoleFit::Starter)
            .quote(&world)
            .unwrap();
        let choice = signing
            .accepted_job(&world, day + Duration::days(4), &[late])
            .unwrap();
        assert_eq!((choice.accepted, choice.alternatives), (day, 0));
    }
}
