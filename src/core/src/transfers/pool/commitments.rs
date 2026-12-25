//! A country's free-agent pass runs before its agreed moves are handed to
//! the world. Keep those moves visible to later offers in the same pass.

use crate::club::player::transfer::FreeAgentBlockReason;
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::deal::offer::{ArrivalTerm, PersonalTermsOffer, TransferOffer};
use crate::transfers::market::PoolArrival;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::view::club::{ArrivalObstacle, ArrivalRoom, ClubView};
use crate::{Club, Country, PlayerFieldPositionGroup};
use chrono::NaiveDate;
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Default)]
struct Buyer {
    rooms: FxHashMap<(u8, Option<u32>), ArrivalRoom>,
    agreed: Vec<PoolArrival>,
}

#[derive(Default)]
pub(crate) struct Commitments {
    buyers: FxHashMap<u32, Buyer>,
    contacts: FxHashSet<(u32, u32)>,
    places: FxHashSet<(u32, PlayerFieldPositionGroup)>,
}

impl Commitments {
    pub(crate) fn read(country: &Country) -> Self {
        let mut current = Self::default();
        for n in country
            .transfer_market
            .negotiations
            .values()
            .filter(|n| n.reserves_arrival())
        {
            current.contact(n.buying_club_id, n.player_id);
            if let Some(arrival) = &n.free_agent_arrival {
                current.places.insert((n.buying_club_id, arrival.group));
            }
        }
        for (&(club, player), arrival) in &country.transfer_market.pool_arrivals {
            current.contact(club, player);
            if let Some(group) = arrival.fills_group {
                current.places.insert((club, group));
            }
        }
        current
    }

    pub(crate) fn contacted(&self, club: u32, player: u32) -> bool {
        self.contacts.contains(&(club, player))
    }

    pub(crate) fn contact(&mut self, club: u32, player: u32) {
        self.contacts.insert((club, player));
    }

    pub(crate) fn occupied(&self, club: u32, group: PlayerFieldPositionGroup) -> bool {
        self.places.contains(&(club, group))
    }

    /// Staged talks are already in the market. Charge only direct deals here.
    pub(crate) fn claim(
        &mut self,
        club: u32,
        group: PlayerFieldPositionGroup,
        direct: Option<PoolArrival>,
    ) {
        self.places.insert((club, group));
        let buyer = self.buyers.entry(club).or_default();
        buyer.rooms.clear();
        if let Some(arrival) = direct {
            buyer.agreed.push(arrival);
        }
    }

    /// The caller has excluded players already in talks with this buyer.
    /// The calendar therefore has no player-specific exception.
    fn room(
        &mut self,
        country: &Country,
        club: &Club,
        date: NaiveDate,
        years: u8,
        youth: Option<u32>,
    ) -> ArrivalRoom {
        let buyer = self.buyers.entry(club.id).or_default();
        *buyer.rooms.entry((years, youth)).or_insert_with(|| {
            ArrivalRoom::with_pending(
                country,
                club,
                0,
                ArrivalTerm::permanent(date, years),
                ClubView::loans(country, club.id),
                youth,
                &buyer.agreed,
            )
        })
    }

    pub(crate) fn wage_room(
        &mut self,
        country: &Country,
        club: &Club,
        date: NaiveDate,
        years: u8,
    ) -> Option<u32> {
        self.room(country, club, date, years, None).wage_limit()
    }

    pub(crate) fn check(
        &mut self,
        country: &Country,
        club: &Club,
        date: NaiveDate,
        candidate: ArrivalCandidate,
        terms: PersonalTermsOffer,
        reason: &str,
        request: Option<u32>,
    ) -> Result<PoolArrival, FreeAgentBlockReason> {
        let years = terms.contract_years.unwrap_or(0);
        let wage = terms.annual_wage.unwrap_or(0);
        let upfront = terms.signing_costs();
        let promised = terms.squad_status_promise;
        let mut offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), club.id, date)
            .with_personal_terms(terms);
        ArrivalProjection::offer_requested_team(country, &mut offer, request);
        let youth = offer.youth_team();
        let room = self.room(country, club, date, years, youth);
        if let Some(block) = room.obstacle(candidate.nationality, upfront, wage) {
            return Err(match block {
                ArrivalObstacle::Foreign => FreeAgentBlockReason::NoRegistrationSlot,
                ArrivalObstacle::Squad => FreeAgentBlockReason::ClubAtSquadCapacity,
                ArrivalObstacle::Wage | ArrivalObstacle::Fee => {
                    FreeAgentBlockReason::WageReservationMismatch
                }
            });
        }
        if let Some(mandate) =
            ArrivalProjection::free_mandate(country, club.id, candidate, reason, request, date)
            && !ArrivalProjection::supports_prospect(country, candidate, &offer, &mandate, date)
        {
            return Err(FreeAgentBlockReason::NoDevelopmentRole);
        }
        let term = ArrivalTerm::permanent(date, years);
        if !ArrivalProjection::project_admitted(
            country, club, candidate, &mut offer, false, date, term,
        ) {
            return Err(FreeAgentBlockReason::SurplusOnArrival);
        }
        let projected = offer
            .personal_terms
            .ok_or(FreeAgentBlockReason::SurplusOnArrival)?;
        if projected.squad_status_promise != promised {
            return Err(FreeAgentBlockReason::SurplusOnArrival);
        }
        Ok(PoolArrival {
            youth_team: youth,
            upfront,
            nationality: candidate.nationality,
            annual_wage: wage,
            term,
            playing_time: projected.playing_time,
            fills_group: None,
            request_id: request,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::transfers::deal::negotiation::{FreeAgentArrival, TransferNegotiation};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

    #[test]
    fn costs_and_contacts_are_charged_only_when_a_place_is_taken() {
        let date = TestDate::today();
        let mut club = TestClub::new(1).build();
        club.finance.wage_budget = Some(CurrencyValue::new(50000., Currency::Usd));
        club.finance.transfer_budget = Some(CurrencyValue::new(5000., Currency::Usd));
        let mut country = TestCountry::new(1).clubs(vec![club]).build();
        let player = TestPlayer::new(15)
            .proven()
            .position(PlayerPositionType::Goalkeeper)
            .build();
        let candidate = ArrivalCandidate::observed(&player, date);
        let mut commitments = Commitments::read(&country);
        let proposal = |checks: &mut Commitments, cost| {
            let terms = PersonalTermsOffer {
                signing_bonus: Some(3000),
                agent_fee: Some(cost),
                annual_wage: Some(26000),
                contract_years: Some(1),
                ..Default::default()
            };
            checks.check(
                &country,
                &country.clubs[0],
                date,
                candidate,
                terms,
                "free_agent_market_clearing",
                None,
            )
        };
        assert!(proposal(&mut commitments, 2001).is_err());
        assert!(!commitments.contacted(1, 15));
        let group = candidate.position.position_group();
        assert!(!commitments.occupied(1, group));
        let place = proposal(&mut commitments, 2000).unwrap();
        commitments.contact(1, 15);
        commitments.claim(1, group, Some(place));
        assert!(commitments.contacted(1, 15));
        assert!(commitments.occupied(1, group));
        assert_eq!(
            commitments.wage_room(&country, &country.clubs[0], date, 2),
            Some(24000)
        );

        let offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), 1, date)
            .with_personal_terms(PersonalTermsOffer {
                annual_wage: Some(11000),
                contract_years: Some(1),
                ..Default::default()
            });
        let mut talk = TransferNegotiation::new(1, 30, 0, 0, 1, offer, date, 0.5, 0.5, 25, 0.5);
        talk.free_agent_arrival = Some(FreeAgentArrival {
            group,
            ability: 75,
            potential: 77,
            age: 25,
        });
        country.transfer_market.negotiations.insert(1, talk);
        let mut checks = Commitments::read(&country);
        assert!(checks.contacted(1, 30) && checks.occupied(1, group));
        assert_eq!(
            checks.wage_room(&country, &country.clubs[0], date, 1),
            Some(39000)
        );
        assert!(!checks.contacted(2, 30));
    }
}
