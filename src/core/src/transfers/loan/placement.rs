//! A coach's request for competitive football follows the existing listing.
use super::{LoanAssetGuard, LoanPipeline};
use crate::club::board::mandate::ProspectDestination;
use crate::club::staff::perception::AbilityEstimator;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::{LoanOutCandidate, LoanOutReason, LoanOutStatus};
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::squad::development::{DevelopmentCapacity, DevelopmentMarket};
use crate::{
    Club, Country, Person, Player, PlayerPositionType, PlayerStatusType, SimulatorData, Team,
};
use chrono::{Duration, NaiveDate};
use rustc_hash::FxHashSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacementRequest {
    pub coach: u32,
    pub position: PlayerPositionType,
    pub duty: TacticalDuty,
    pub level: u8,
    pub minimum: f32,
    pub review_on: NaiveDate,
    demand: Option<u64>,
}

impl PlacementRequest {
    pub(crate) fn recommend(
        team: &Team,
        p: &Player,
        purpose: LoanOutReason,
        date: NaiveDate,
    ) -> Option<Self> {
        (p.age(date) <= 23 && purpose.expects_guaranteed_minutes() && !p.is_on_loan()).then(|| {
            Self {
                coach: team.staffs.head_coach().id,
                position: p.position(),
                duty: TacticalDuty::for_shirt(p.position(), Some(&team.tactics())),
                level: AbilityEstimator::level_on(p, date),
                minimum: if p.positions.is_goalkeeper() {
                    0.50
                } else {
                    0.25
                },
                review_on: date,
                demand: None,
            }
        })
    }

    pub(crate) fn of(club: &Club, id: u32) -> Option<Self> {
        club.transfer_plan
            .loan_out_candidates
            .iter()
            .find(|c| c.player_id == id && c.status != LoanOutStatus::Completed)
            .and_then(|c| c.placement)
    }
}

struct Invitations {
    country: u32,
    owner: u32,
    player: u32,
    request: PlacementRequest,
    places: [Option<ProspectDestination>; 3],
}

impl Invitations {
    fn prepare(
        country: &Country,
        club: &Club,
        c: &LoanOutCandidate,
        market: &DevelopmentMarket,
        day: NaiveDate,
    ) -> Option<Self> {
        let team = club.teams.find_team_with_player(c.player_id)?;
        let p = team.players.find(c.player_id)?;
        if p.move_is_agreed() || !p.statuses.has(PlayerStatusType::Loa) || p.contract.is_none() {
            return None;
        }
        let group = p.position().position_group();
        let demand = market.demand(country.id, group);
        if c.placement
            .is_some_and(|r| r.review_on > day && r.demand == Some(demand))
        {
            return None;
        }
        let mut request = PlacementRequest::recommend(team, p, c.reason, day)?;
        request.review_on = day + Duration::days(7);
        request.demand = Some(demand);
        let mut places = [None; 3];
        if request.level > 0
            && LoanAssetGuard::willingness_for(club, p, day).entertains()
            && ArrivalProjection::home_share(country, club.id, p, day) < request.minimum
        {
            let capacity = DevelopmentCapacity::read(club, Some(country), market, Some(p.id), day)
                .for_placement(p, day);
            let value = LoanPipeline::listing_value(country, club, p, day);
            let original = p
                .mandate()
                .and_then(|m| m.prospect_appraisal)
                .map_or([None; 3], |a| a.destinations);
            places = capacity.likely_destinations(
                group,
                request.level,
                p.country_id,
                p.owner_wage(),
                value.amount,
                &original,
            );
        }
        Some(Self {
            country: country.id,
            owner: club.id,
            player: p.id,
            request,
            places,
        })
    }

    fn send(self, data: &mut SimulatorData, day: NaiveDate) {
        let Some(row) = data
            .country_mut(self.country)
            .and_then(|c| c.club_mut(self.owner))
            .and_then(|c| {
                c.transfer_plan
                    .loan_out_candidates
                    .iter_mut()
                    .find(|r| r.player_id == self.player && r.status == LoanOutStatus::Listed)
            })
        else {
            return;
        };
        row.placement = Some(self.request);
        for place in self.places.into_iter().flatten() {
            if place.available_from <= day
                && place.through > day
                && place.projected_share >= self.request.minimum
                && LoanPipeline::contact_borrower(
                    data,
                    self.owner,
                    self.player,
                    place.country,
                    place.club,
                    Some(place.loan_fee),
                    day,
                )
            {
                break;
            }
        }
    }
}

impl LoanPipeline {
    /// Resolve both parties while the world is on one thread. Never contact
    /// clubs from inside a country's parallel market review.
    pub(crate) fn review_placements(
        data: &mut SimulatorData,
        market: &DevelopmentMarket,
        day: NaiveDate,
    ) {
        let countries = data.continents.iter().flat_map(|c| &c.countries);
        let talking: FxHashSet<_> = countries
            .clone()
            .flat_map(|c| c.transfer_market.active_negotiation_pairs())
            .map(|(player, _)| player)
            .collect();
        let mut batch = Vec::new();
        for country in countries {
            for club in &country.clubs {
                for c in &club.transfer_plan.loan_out_candidates {
                    if c.status == LoanOutStatus::Listed
                        && c.reason.expects_guaranteed_minutes()
                        && !talking.contains(&c.player_id)
                        && let Some(invites) = Invitations::prepare(country, club, c, market, day)
                    {
                        batch.push(invites);
                    }
                }
            }
        }
        batch.sort_unstable_by_key(|i| (i.country, i.owner, i.player));
        for invites in batch {
            invites.send(data, day);
        }
    }
}
