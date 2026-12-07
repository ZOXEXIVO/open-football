use super::super::negotiations::PoolSigningTerms;
use super::*;
use crate::club::player::language::LanguageProfile;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::deal::offer::TransferOffer;
use crate::transfers::deal::{NegotiationPhase, NegotiationStatus, TransferNegotiation};
use crate::transfers::gate::stance::OfferViewBuilder;
use std::cmp::Ordering;

#[derive(Clone, Copy)]
pub(crate) struct FreeAgentQuote {
    club: u32,
    standing: f32,
    support: f32,
    terms: EmergencySignedTerms,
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
        let mut quotes: FxHashMap<u32, Vec<Self>> = FxHashMap::default();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for talk in country.transfer_market.negotiations.values() {
                if talk.selling_club_id != 0
                    || !talk.status.is_active()
                    || talk.expiry_date < day
                    || players.is_some_and(|ids| !ids.contains_key(&talk.player_id))
                    || data.free_agents.slot_of(talk.player_id).is_none()
                    || !matches!(
                        talk.phase,
                        NegotiationPhase::PersonalTerms { .. }
                            | NegotiationPhase::MedicalAndFinalization { .. }
                    )
                {
                    continue;
                }
                let Some(quote) = Self::from_talk(
                    country,
                    talk,
                    data.free_agents
                        .find(talk.player_id)
                        .map(|p| LanguageProfile::from_languages(&p.languages))
                        .unwrap_or_default(),
                    &data.market_map,
                ) else {
                    continue;
                };
                let signing = GlobalFreeAgentSigning {
                    agreed_terms: talk.current_offer.personal_terms.clone(),
                    negotiation_id: Some(talk.id),
                    player_id: talk.player_id,
                    player_name: String::new(),
                    buying_country_id: country.id,
                    buying_club_id: talk.buying_club_id,
                    reason: talk.reason.clone(),
                    terms: Some(quote.terms),
                };
                if signing.viable(data, day) {
                    quotes.entry(talk.player_id).or_default().push(quote);
                }
            }
        }
        quotes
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
        let team = country
            .clubs
            .iter()
            .find(|c| c.id == talk.buying_club_id)?
            .teams
            .main()?;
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
            terms,
            support,
            standing: talk.buying_club_reputation,
            agreed: matches!(talk.phase, NegotiationPhase::MedicalAndFinalization { .. })
                || talk.status == NegotiationStatus::Accepted,
        })
    }

    fn preference(&self, ambition: f32, max_wage: u32) -> f32 {
        let role = FreeAgentMarketCalculator::role_score(self.terms.role);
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

    fn compare(self, other: Self, ambition: f32, max_wage: u32) -> Ordering {
        self.agreed
            .cmp(&other.agreed)
            .then_with(|| {
                self.preference(ambition, max_wage)
                    .total_cmp(&other.preference(ambition, max_wage))
            })
            .then_with(|| other.club.cmp(&self.club))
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

    pub(crate) fn consider_rival(
        country: &mut Country,
        id: u32,
        pool: &[GlobalFreeAgentSummary],
        date: NaiveDate,
    ) -> bool {
        let Some(talk) = country.transfer_market.negotiations.get(&id) else {
            return true;
        };
        if talk.selling_club_id != 0
            || !talk.status.is_active()
            || !matches!(talk.phase, NegotiationPhase::PersonalTerms { .. })
        {
            return true;
        }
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
            .max_by(|a, b| a.compare(**b, player.ambition_drive, max_wage))
        else {
            return true;
        };
        let wage = own.counter(rival, talk.opening_salary.unwrap_or(own.terms.annual_wage));
        let costs = talk.current_offer.personal_terms.as_ref().map_or(0.0, |t| {
            f64::from(t.agent_fee.unwrap_or(0)) + f64::from(t.signing_bonus.unwrap_or(0))
        });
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
                talk.current_offer.youth_team(),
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
        }
        !own.compare(
            *rival,
            player.ambition_drive,
            own.terms.annual_wage.max(max_wage),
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
        let Some(club) = country.clubs.iter().find(|c| c.id == self.buying_club_id) else {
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
        let config = TransferConfig::default();
        if groups.is_empty() {
            return signed;
        }
        let outstanding = FreeAgentQuote::open_quotes(data, date, Some(&by_player));
        for mut offers in groups {
            let rivals = outstanding
                .get(&offers[0].player_id)
                .map_or(&[][..], Vec::as_slice);
            let waits_for = Self::compare_offers(data, date, &mut offers, rivals);
            for offer in offers {
                if !waits_for.contains(&offer.buying_club_id)
                    && offer.viable(data, date)
                    && Self::execute_signing(data, &offer, date, &config)
                {
                    signed.push(offer.player_id);
                } else {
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
    ) -> Vec<u32> {
        if offers.len() == 1 && rivals.is_empty() {
            return Vec::new();
        }
        let quotes: Vec<_> = offers
            .iter()
            .filter(|o| o.viable(data, date))
            .filter_map(|o| o.quote(data))
            .chain(rivals.iter().copied())
            .collect();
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
                .max_by(|a, b| a.compare(**b, ambition, max_wage))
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
        let max_wage = offers
            .iter()
            .filter_map(|o| o.terms.map(|t| t.annual_wage))
            .chain(rivals.iter().map(|q| q.terms.annual_wage))
            .max()
            .unwrap_or(1);
        offers.sort_by(|a, b| match (a.quote(data), b.quote(data)) {
            (Some(a), Some(b)) => b.compare(a, ambition, max_wage),
            (a, b) => b.is_some().cmp(&a.is_some()),
        });
        offers
            .iter()
            .filter_map(|offer| {
                let own = offer.quote(data)?;
                rivals
                    .iter()
                    .any(|r| r.club != own.club && r.compare(own, ambition, max_wage).is_gt())
                    .then_some(own.club)
            })
            .collect()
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
}
