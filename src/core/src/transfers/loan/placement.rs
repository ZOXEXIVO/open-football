//! A coach's request for competitive football follows the existing listing.
use super::foreign::{Invitation, MarketLoad};
use super::observation::{LoanLook, LoanRoute, Outreach};
use super::{LoanAssetGuard, LoanPipeline, SquadHomeContext, StartBonus, UnsettledAbroadScan};
use crate::club::board::mandate::ProspectDestination;
use crate::club::player::adaptation::AdaptationSquadContext;
use crate::club::staff::CoachProfile;
use crate::club::staff::perception::{AbilityEstimator, FootballObserver, RoleAssessment};
use crate::league::LeagueLadder;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::trace::MarketSwitches;
use crate::transfers::pipeline::{
    LoanDestinationPreference, LoanOutCandidate, LoanOutReason, LoanOutStatus,
};
use crate::transfers::scouting::brief::LoanLead;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::squad::development::{DevelopmentCapacity, DevelopmentMarket};
use crate::{
    Club, Country, Person, Player, PlayerFieldPositionGroup, PlayerPositionType, PlayerStatusType,
    SimulatorData, Team,
};
use chrono::{Duration, NaiveDate};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacementRequest {
    pub coach: u32,
    pub position: PlayerPositionType,
    pub duty: TacticalDuty,
    pub level: u8,
    pub minimum: f32,
    pub review_on: NaiveDate,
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
            }
        })
    }

    /// Staff can choose who to call on the strength of training. The
    /// estimate on the outward request remains strictly public.
    fn local_level(&self, team: &Team, p: &Player, date: NaiveDate) -> u8 {
        if self.level != 0 {
            return self.level;
        }
        let coach = team.staffs.head_coach();
        let profile = CoachProfile::from_staff(coach);
        let observer = FootballObserver::Staff {
            profile: &profile,
            club: Some(team.club_id),
            team: Some(team.id),
        };
        RoleAssessment::read(p, self.position, self.duty, observer, date)
            .for_shirt()
            .map_or(0, |r| r.level.round() as u8)
    }

    pub(crate) fn of(club: &Club, id: u32) -> Option<Self> {
        club.transfer_plan
            .loan_out_candidates
            .iter()
            .find(|c| c.player_id == id && c.status != LoanOutStatus::Completed)
            .and_then(|c| c.placement)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reply {
    Skipped(&'static str),
    Referred(LoanLead),
    Deferred,
    Declined,
    Alternative,
    Opened(u32),
}

#[derive(Clone, Debug)]
pub(crate) struct PlacementSearch {
    purpose: LoanOutReason,
    listed: NaiveDate,
    reviewed: NaiveDate,
    unanswered: bool,
    contacts: FxHashMap<u32, (NaiveDate, Reply)>,
}

impl PlacementSearch {
    fn new(purpose: LoanOutReason, listed: NaiveDate, reviewed: NaiveDate) -> Self {
        Self {
            purpose,
            listed,
            reviewed,
            unanswered: false,
            contacts: FxHashMap::default(),
        }
    }

    fn keep(&self, day: NaiveDate, purpose: LoanOutReason, listed: NaiveDate) -> bool {
        self.purpose == purpose && self.listed == listed && (day - self.reviewed).num_days() <= 365
    }

    #[cfg(test)]
    pub(super) fn last_contact(&self, borrower: u32) -> Option<NaiveDate> {
        self.contacts.get(&borrower).map(|p| p.0)
    }
}

struct Invitations {
    country: u32,
    owner: u32,
    player: u32,
    request: PlacementRequest,
    listed: NaiveDate,
    places: Vec<ProspectDestination>,
    reason: &'static str,
}

impl Invitations {
    fn home_first(
        country: &Country,
        club: &Club,
        p: &Player,
        c: &LoanOutCandidate,
        day: NaiveDate,
    ) -> bool {
        let home = SquadHomeContext {
            country_id: country.id,
            country_code: &country.code,
            continent_id: country.continent_id,
            home_leagues: &country.home_leagues,
        };
        if !home.is_foreign(p)
            || home.home_league_reputation(p) < UnsettledAbroadScan::HOME_LEAGUE_BAR
        {
            return false;
        }
        if p.home_pull.wanted {
            return true;
        }
        let social = p.squad_social_view.as_ref();
        let support = AdaptationSquadContext {
            same_language_teammates: social.map_or(0, |s| s.same_language_teammates),
            same_nationality_teammates: social.map_or(0, |s| s.same_nationality_teammates),
            squad_chemistry: 50.0,
            ..Default::default()
        };
        let rep = club
            .teams
            .main()
            .map_or(0.0, |t| t.reputation.overall_score());
        let comfort = p.adaptation_score(day, &country.code, rep, None, &support);
        comfort < 60.0
            && (c.preferred_destination == LoanDestinationPreference::HomeCountry
                || UnsettledAbroadScan::read(p, &home, Some(comfort), day)
                    .is_some_and(|scan| scan.is_candidate()))
    }

    fn priority(
        home: bool,
        domestic: bool,
        same: bool,
        parent: Option<(u8, u8)>,
        destination: Option<(u8, u8)>,
    ) -> (u8, u8, u8) {
        if home {
            return (0, 0, 0);
        }
        if !domestic {
            return (5, 0, 0);
        }
        if same {
            return (1, 0, 0);
        }
        match (parent, destination) {
            (Some(p), Some(d)) if p == d => (2, 0, 0),
            (Some(p), Some(d)) if d > p => (3, d.0, d.1),
            _ => (4, 0, 0),
        }
    }

    fn prepare(
        country: &Country,
        club: &Club,
        c: &LoanOutCandidate,
        market: &DevelopmentMarket,
        fresh: &[FxHashSet<u32>; PlayerFieldPositionGroup::COUNT],
        day: NaiveDate,
    ) -> Option<Self> {
        let team = club.teams.find_team_with_player(c.player_id)?;
        let p = team.players.find(c.player_id)?;
        if p.move_is_agreed() || !p.statuses.has(PlayerStatusType::Loa) || p.contract.is_none() {
            return None;
        }
        let listed = country
            .transfer_market
            .get_listing_by_player(p.id)
            .filter(|l| l.available_loan_from(club.id))?
            .listed_date;
        let group = p.position().position_group();
        let fresh = &fresh[group.index()];
        let current = PlacementRequest::recommend(team, p, c.reason, day)?;
        let mut request = c.placement.unwrap_or(current);
        let early = request.review_on > day && request.level == current.level;
        if early && fresh.is_empty() {
            return None;
        }
        request.level = current.level;
        if !early {
            request.review_on = day + Duration::days(7);
        }
        let mut places = Vec::new();
        let level = request.local_level(team, p, day);
        let reason = if level == 0 {
            "no_owner_reading"
        } else if !LoanAssetGuard::willingness_for(club, p, day).entertains() {
            "parent_hold"
        } else if ArrivalProjection::home_share(country, club.id, p, day) >= request.minimum {
            "home_role"
        } else {
            "no_opening"
        };
        if reason == "no_opening" {
            let capacity = DevelopmentCapacity::read(club, Some(country), market, Some(p.id), day)
                .for_placement(p, day)
                .contactable(market, early.then_some(fresh));
            let value = LoanPipeline::listing_value(country, club, p, day);
            let original = p
                .mandate()
                .and_then(|m| m.prospect_appraisal)
                .map_or([None; 3], |a| a.destinations);
            places = capacity.ranked_destinations(
                group,
                level,
                p.country_id,
                p.owner_wage(),
                value.amount,
                &original,
            );
            places.retain(|d| {
                d.available_from <= day && d.through > day && d.projected_share >= request.minimum
            });
            let first = club.league_id();
            let step = country.club_league(club.id).map(LeagueLadder::step);
            let return_home = Self::home_first(country, club, p, c, day);
            places.sort_by_cached_key(|d| {
                let domestic = (d.country == country.id)
                    .then(|| country.club_league(d.club))
                    .flatten();
                Self::priority(
                    return_home && d.country == p.country_id,
                    d.country == country.id,
                    domestic.is_some_and(|l| Some(l.id) == first),
                    step,
                    domestic.map(LeagueLadder::step),
                )
            });
        }
        if early && places.is_empty() {
            return None;
        }
        Some(Self {
            country: country.id,
            owner: club.id,
            player: p.id,
            request,
            listed,
            reason: if places.is_empty() { reason } else { "search" },
            places,
        })
    }

    fn send(
        self,
        data: &mut SimulatorData,
        day: NaiveDate,
        loads: &mut FxHashMap<u32, MarketLoad>,
        allow_bonus: bool,
    ) {
        let Some(owner) = data
            .country_mut(self.country)
            .and_then(|c| c.club_mut(self.owner))
        else {
            return;
        };
        let plan = &mut owner.transfer_plan;
        let Some(row) = plan
            .loan_out_candidates
            .iter_mut()
            .find(|r| r.player_id == self.player && r.status == LoanOutStatus::Listed)
        else {
            return;
        };
        row.placement = Some(self.request);
        let mut search = plan
            .placement_searches
            .remove(&self.player)
            .filter(|s| s.keep(day, row.reason, self.listed))
            .unwrap_or_else(|| PlacementSearch::new(row.reason, self.listed, day));
        search.reviewed = day;
        let funds = if search.unanswered && allow_bonus {
            StartBonus::funds(owner)
        } else {
            0
        };
        LoanLook::new(day, LoanRoute::Invitation, self.player, self.owner, 0).outreach(
            Outreach::Review {
                keeper: self.request.position.is_goalkeeper(),
                jobs: self.places.len(),
                reason: self.reason,
            },
        );
        let mut places = self.places;
        // A stable sort retains the original sporting order on equal history.
        places.sort_by_key(|d| search.contacts.get(&d.club).map(|(date, _)| *date));
        let mut contacted = 0;
        let mut commitment = None;
        if !places.is_empty()
            && let Some(mut invitation) = Invitation::new(data, self.owner, self.player, day)
        {
            for place in places {
                let reply = invitation.send(
                    data,
                    place.country,
                    place.club,
                    Some(place.loan_fee),
                    funds,
                    loads,
                );
                if !matches!(reply, Reply::Skipped(_)) {
                    search.contacts.insert(place.club, (day, reply));
                    contacted += 1;
                }
                if let Reply::Opened(cap) = reply {
                    commitment = Some(cap);
                    break;
                }
                if contacted == 3 {
                    break;
                }
            }
        }
        if let Some(owner) = data
            .country_mut(self.country)
            .and_then(|c| c.club_mut(self.owner))
        {
            if let Some(cap) = commitment {
                owner.transfer_plan.loan_commitments += u64::from(cap);
            } else if contacted > 0 {
                search.unanswered = true;
            }
            owner
                .transfer_plan
                .placement_searches
                .insert(self.player, search);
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
        Self::review_offers(data, market, day, MarketSwitches::start_bonus_enabled());
    }

    pub(super) fn review_offers(
        data: &mut SimulatorData,
        market: &DevelopmentMarket,
        day: NaiveDate,
        allow_bonus: bool,
    ) {
        let mut fresh: [FxHashSet<u32>; PlayerFieldPositionGroup::COUNT] = Default::default();
        for country in data.continents.iter_mut().flat_map(|c| &mut c.countries) {
            for (group, openings) in fresh.iter_mut().zip(market.new_openings(country, day)) {
                group.extend(openings);
            }
            for club in &mut country.clubs {
                let plan = &mut club.transfer_plan;
                plan.prune_loan_leads(day);
                plan.placement_searches.retain(|id, search| {
                    let renewed = plan.loan_out_candidates.iter().find(|c| c.player_id == *id);
                    !plan.loan_withdrawals.contains(id)
                        && renewed.is_none_or(|c| {
                            c.reason == search.purpose && c.status != LoanOutStatus::Completed
                        })
                        && (day - search.reviewed).num_days() <= 365
                        && club
                            .teams
                            .find_team_with_player(*id)
                            .and_then(|t| t.players.find(*id))
                            .is_some_and(|p| {
                                !p.is_on_loan()
                                    && !p.move_is_agreed()
                                    && !p.statuses.has(PlayerStatusType::Lst)
                            })
                });
            }
        }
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
                        && let Some(invites) =
                            Invitations::prepare(country, club, c, market, &fresh, day)
                    {
                        batch.push(invites);
                    }
                }
            }
        }
        batch.sort_unstable_by_key(|i| (i.country, i.owner, i.player));
        let mut loads = FxHashMap::default();
        for invites in batch {
            invites.send(data, day, &mut loads, allow_bonus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_league_parallel_group_and_lower_divisions_precede_other_markets() {
        let rank = |same, tier| Invitations::priority(false, true, same, Some((1, 0)), Some(tier));
        let ordered = [
            Invitations::priority(true, false, false, None, None),
            rank(true, (1, 0)),
            rank(false, (1, 0)),
            rank(false, (2, 0)),
            rank(false, (2, 1)),
            rank(false, (3, 0)),
            Invitations::priority(false, false, false, None, None),
        ];
        assert!(ordered.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
