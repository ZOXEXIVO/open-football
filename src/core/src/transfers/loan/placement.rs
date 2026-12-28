//! A coach's request for competitive football follows the existing listing.
use super::enquiry::Enquiries;
use super::foreign::{Invitation, InvitationRound};
use super::observation::{LoanLook, LoanRoute, Outreach};
use super::{
    LoanAssetGuard, LoanPipeline, LoanRefusal, SquadHomeContext, StartBonus, UnsettledAbroadScan,
};
use super::{LoanEnquiry, LoanSupport, LoanTerm};
use crate::club::board::mandate::ProspectDestination;
use crate::club::player::adaptation::AdaptationSquadContext;
use crate::club::player::mind::access::Obstacle;
use crate::club::player::mind::objective::Action;
use crate::club::player::mind::objective::loans::{LoanDuty, LoanPreference};
use crate::club::staff::CoachProfile;
use crate::club::staff::coach::projection::{ArrivalCandidate, ProjectionSquad};
use crate::club::staff::perception::{AbilityEstimator, FootballObserver, RoleAssessment};
use crate::league::LeagueLadder;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::trace::MarketSwitches;
use crate::transfers::pipeline::{
    ClubTransferPlan, LoanDestinationPreference, LoanOutCandidate, LoanOutReason, LoanOutStatus,
};
use crate::transfers::scouting::brief::LoanLead;
use crate::transfers::scouting::visit::LoanVisit;
use crate::transfers::squad::arrival::{ArrivalProjection, LoanFootballBoard};
use crate::transfers::squad::development::{DevelopmentMarket, PlacementNetwork};
use crate::transfers::value::scouting::ScoutingFees;
use crate::transfers::view::player::SummaryClubContext;
use crate::utils::SimulationProfiler;
use crate::{
    Club, ClubLevelAnchor, Country, Player, PlayerFieldPositionGroup, PlayerPositionType,
    PlayerStatusType, SimulatorData, Team,
};
use chrono::{Duration, NaiveDate};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::OnceCell;
use std::mem::take;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacementRequest {
    pub(crate) support: LoanSupport,
    pub preference: Option<LoanPreference>,
    pub owner_allows_alternatives: bool,
    pub coach: u32,
    pub position: PlayerPositionType,
    pub duty: TacticalDuty,
    pub level: u8,
    pub minimum: f32,
    pub review_on: NaiveDate,
}

impl Player {
    /// A search can start before he has asked for it. A current decision to
    /// stay, rule out a loan or try a shirt at home takes precedence.
    pub(crate) fn open_to_placement(&self, date: NaiveDate) -> bool {
        !self.statuses.has(PlayerStatusType::Trn) && self.placement_authorised(date)
    }

    /// A player already through personal terms wears Trn for this very move.
    pub(crate) fn placement_authorised(&self, date: NaiveDate) -> bool {
        !self.is_on_loan()
            && self.pending_pre_contract().is_none()
            && !self.held_for_loan(date)
            && !self.placement_held(date)
            && !self.mind.career.objective.is_some_and(|aim| {
                aim.chosen <= date
                    && aim.review >= date
                    && (matches!(
                        aim.action,
                        Action::Settle
                            | Action::Retire
                            | Action::FinishCampaign
                            | Action::TryRole(_)
                    ) || aim.action == Action::Move && !aim.accepts_placement())
            })
    }

    pub(crate) fn placement_held(&self, day: NaiveDate) -> bool {
        let home = self.mind.career.history.home;
        home.cover || home.trial.is_some_and(|trial| trial.holds(day))
    }

    fn can_resume_for(&self, owner: u32, day: NaiveDate) -> bool {
        let history = &self.mind.career.history;
        (history.owner == 0 || history.owner == owner)
            && !self.statuses.has(PlayerStatusType::Trn)
            && self.pending_pre_contract().is_none()
            && !self.is_on_loan()
            && self
                .contract
                .as_ref()
                .is_some_and(|c| c.expiration > day + Duration::days(90))
    }

    /// The owner needs enough control to offer a meaningful spell.
    /// The borrower checks the season and the length of the spell.
    pub(crate) fn placement_term_available(&self, date: NaiveDate) -> bool {
        self.open_to_placement(date)
            && self
                .contract
                .as_ref()
                .is_some_and(|c| c.expiration > date + Duration::days(90))
    }

    pub(crate) fn needs_loan_minutes(&self) -> bool {
        let h = &self.mind.career.history;
        h.home.available && h.home.settled && !h.home.internal && h.home.cause.is_some()
    }
}

impl ClubTransferPlan {
    pub(crate) fn withdraw_placement(&mut self, player: u32) {
        self.placement_searches.remove(&player);
        self.stop_advertising(player);
    }

    /// Only the authority to approach is suspended. Keep the parent's
    /// dated work separate from the public listing and the borrower's file.
    pub(crate) fn hold_placement(&mut self, player: u32) {
        if let Some(search) = self.placement_searches.get_mut(&player) {
            search.paused = true;
        }
        self.stop_advertising(player);
    }

    fn stop_advertising(&mut self, player: u32) {
        self.loan_out_candidates.retain(|c| c.player_id != player);
        self.loan_broadcasts.remove(&player);
        if !self.loan_withdrawals.contains(&player) {
            self.loan_withdrawals.push(player);
        }
    }
}

impl PlacementRequest {
    #[cfg(feature = "career-census")]
    fn trace_markets(
        &self,
        day: NaiveDate,
        p: &Player,
        club: &Club,
        places: &[ProspectDestination],
    ) {
        let mut markets: Vec<_> = places.iter().map(|d| d.country).collect();
        markets.sort_unstable();
        markets.dedup();
        LoanLook::detail(format_args!(
            "markets {day} {} {} {:?} {markets:?}",
            p.id, club.id, self.position
        ));
    }

    fn reachable(self, d: &ProspectDestination, day: NaiveDate) -> bool {
        let term = LoanTerm {
            start: day,
            end: d.through,
        };
        d.available_from <= day
            && d.through > day
            && (d.projected_share >= self.minimum
                || self.approved(LoanDuty::Deputy, term)
                || self.approved(LoanDuty::InjuryCover, term))
    }

    fn refresh(mut self, previous: Option<Self>, day: NaiveDate) -> (Self, bool) {
        let early = previous.filter(|p| {
            p.review_on > day
                && p.support == self.support
                && p.level == self.level
                && p.preference == self.preference
                && p.owner_allows_alternatives == self.owner_allows_alternatives
        });
        self.review_on = early.map_or_else(|| day + Duration::days(7), |p| p.review_on);
        (self, early.is_some())
    }

    pub fn approved(self, duty: LoanDuty, term: LoanTerm) -> bool {
        self.preference.is_some_and(|p| {
            p.considers(duty, term)
                && (duty == p.preferred
                    || self.owner_allows_alternatives
                    || duty == LoanDuty::Starter)
        })
    }

    /// The club and player can still authorise an agreed job while its search
    /// is paused. Only new approaches are blocked by this deal's transfer flag.
    pub(crate) fn continuing(mut self, owner: u32, p: &Player, day: NaiveDate) -> Option<Self> {
        let history = &p.mind.career.history;
        if !p.placement_authorised(day)
            || !p
                .mind
                .career
                .objective
                .is_some_and(|o| o.club == owner && o.chosen <= day && o.accepts_placement())
            || p.loan_purpose().is_some_and(|reason| {
                !reason.expects_guaranteed_minutes()
                    && !(reason == LoanOutReason::Surplus
                        && history.campaign.is_some_and(|c| c.needs_games()))
            })
        {
            return None;
        }
        self.preference = Some(history.preference?);
        self.support = p.loan_support(day);
        self.owner_allows_alternatives &= p.needs_loan_minutes()
            && history.last_loan.is_none_or(|l| !l.unused())
            && p.contract
                .as_ref()
                .is_some_and(|c| c.expiration > day + Duration::days(90));
        Some(self)
    }

    pub(crate) fn recommend(
        team: &Team,
        p: &Player,
        purpose: LoanOutReason,
        date: NaiveDate,
    ) -> Option<Self> {
        // A surplus loan can address a player's request too. Keep the existing
        // cost mandate, and require a current choice and an unused campaign.
        let surplus = purpose == LoanOutReason::Surplus
            && p.loan_purpose() == Some(purpose)
            && p.mind.career.history.owner == team.club_id
            && p.mind
                .career
                .history
                .campaign
                .is_some_and(|c| c.needs_games())
            && p.mind.career.objective.is_some_and(|o| {
                o.club == team.club_id
                    && o.chosen <= date
                    && date <= o.review
                    && o.accepts_placement()
            });
        ((purpose.expects_guaranteed_minutes() || surplus) && p.open_to_placement(date)).then(
            || Self {
                support: p.loan_support(date),
                preference: p.mind.career.history.preference.filter(|v| {
                    v.offered <= date
                        && v.expires >= date
                        && p.mind
                            .career
                            .objective
                            .is_some_and(|o| o.accepts_placement() && o.review >= date)
                }),
                owner_allows_alternatives: p.needs_loan_minutes()
                    && p.mind.career.history.last_loan.is_none_or(|l| !l.unused())
                    && p.placement_term_available(date),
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
            },
        )
    }

    /// Staff can choose who to call on the strength of training. The
    /// estimate on the outward request remains strictly public.
    fn local_level(
        &self,
        team: &Team,
        p: &Player,
        date: NaiveDate,
        candidate: &ArrivalCandidate,
    ) -> u8 {
        if self.level != 0 && !candidate.needs_observation() {
            return self.level;
        }
        let coach = team.staffs.head_coach();
        let profile = CoachProfile::from_staff(coach);
        let observer = FootballObserver::Staff {
            profile: &profile,
            club: Some(team.club_id),
            team: Some(team.id),
        };
        RoleAssessment::placement(p, self.position, self.duty, observer, date)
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
    Question(u8, u32),
    Booked,
    Deferred,
    Declined,
    Alternative,
    Opened(u32),
}

impl Reply {
    fn obstacle(self, previous: Obstacle) -> Obstacle {
        match self {
            Self::Question(..) | Self::Booked | Self::Referred(_) | Self::Deferred => {
                Obstacle::Evidence
            }
            Self::Declined => Obstacle::Refusal,
            Self::Skipped("closed_route") => Obstacle::Window,
            Self::Skipped("refusal") => Obstacle::Refusal,
            Self::Skipped("wage" | "fee" | "budget" | "cost") => Obstacle::Cost,
            _ => previous,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PlacementSearch {
    purpose: LoanOutReason,
    listed: NaiveDate,
    reviewed: NaiveDate,
    paused: bool,
    unanswered: bool,
    next_club: Option<u32>,
    // A check that stops before contact still consumes one screen.
    screened: FxHashMap<u32, NaiveDate>,
    contacts: FxHashMap<u32, (NaiveDate, Reply)>,
}

impl PlacementSearch {
    const SCREENS: usize = 6;

    fn new(purpose: LoanOutReason, listed: NaiveDate, reviewed: NaiveDate) -> Self {
        Self {
            purpose,
            listed,
            reviewed,
            paused: false,
            unanswered: false,
            next_club: None,
            screened: FxHashMap::default(),
            contacts: FxHashMap::default(),
        }
    }

    fn keep(&self, day: NaiveDate, purpose: LoanOutReason, listed: NaiveDate) -> bool {
        self.compatible(purpose)
            && listed >= self.listed
            && (0..=365).contains(&(day - self.reviewed).num_days())
    }

    fn compatible(&self, purpose: LoanOutReason) -> bool {
        self.purpose == purpose
            || self.paused
                && self.purpose.expects_guaranteed_minutes()
                && purpose.expects_guaranteed_minutes()
    }

    /// Screening a club takes staff time even when no conversation follows.
    /// Continue down the list next week. A new opening gets its own look
    /// without disturbing the outstanding weekly search.
    fn rank(
        &self,
        places: &mut [ProspectDestination],
        fresh: bool,
        changed: &FxHashSet<u32>,
        interrupted: &[u32],
    ) {
        if !fresh
            && let Some(next) = self.next_club
            // Preserve a specific brief at the head of the new jobs.
            && places.iter().all(|d| self.screened.contains_key(&d.club) && !changed.contains(&d.club))
            && let Some(index) = places.iter().position(|p| p.club == next)
        {
            places.rotate_left(index);
        }
        places.sort_by_key(|d| {
            (
                !changed.contains(&d.club) && !interrupted.contains(&d.club),
                self.contacts.get(&d.club).map(|(date, _)| *date),
                self.screened.get(&d.club).copied(),
            )
        });
    }

    fn shortlist(
        &mut self,
        places: &mut Vec<ProspectDestination>,
        fresh: bool,
        changed: &FxHashSet<u32>,
        interrupted: &[u32],
    ) {
        self.rank(places, fresh, changed, interrupted);
        self.truncate(places, fresh);
    }

    fn truncate(&mut self, places: &mut Vec<ProspectDestination>, fresh: bool) {
        if !fresh {
            self.next_club = places.get(Self::SCREENS).map(|next| next.club);
        }
        places.truncate(Self::SCREENS);
    }

    #[cfg(test)]
    pub(super) fn last_contact(&self, borrower: u32) -> Option<NaiveDate> {
        self.contacts.get(&borrower).map(|p| p.0)
    }
}

type Openings = [FxHashSet<u32>; PlayerFieldPositionGroup::COUNT];

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Debug)]
enum Agenda {
    NewOpening,
    Ordinary,
    Repeat,
}

impl PlacementSearch {
    fn contacted_since(&self, after: Option<NaiveDate>) -> bool {
        self.contacts
            .values()
            .any(|(date, _)| after.is_none_or(|last| *date > last))
    }

    /// The club retains this evidence even when a junior has never asked
    /// for a move. A screen is a check on a job, not the player's demand.
    pub(crate) fn explored_without_contact(&self, after: NaiveDate) -> bool {
        !self.paused
            && !self.contacted_since(Some(after))
            && self
                .screened
                .values()
                .filter(|&&date| date > after)
                .take(3)
                .count()
                == 3
    }

    /// A reply in the unused season is evidence about that job. It is not
    /// a contact for the next season. Keep both dates and any refusal.
    fn agenda(
        &self,
        places: &[ProspectDestination],
        changed: &FxHashSet<u32>,
        after: Option<NaiveDate>,
    ) -> Agenda {
        let current = |date: &NaiveDate| after.is_none_or(|last| *date > last);
        if places.is_empty() || self.contacted_since(after) {
            return Agenda::Ordinary;
        }
        if places
            .iter()
            .any(|d| changed.contains(&d.club) || !self.screened.get(&d.club).is_some_and(current))
        {
            Agenda::NewOpening
        } else {
            Agenda::Repeat
        }
    }
}

/// Shared by the candidates of one owner during the read-only search.
struct PlacementClub {
    summary: SummaryClubContext,
    squad: ProjectionSquad,
    network: OnceCell<PlacementNetwork>,
}

struct Invitations {
    agenda: Agenda,
    familiar: [u32; 2],
    preferred_home: Option<u32>,
    prepared: Option<u32>,
    fresh: bool,
    country: u32,
    owner: u32,
    player: u32,
    invitation: Option<Box<Invitation>>,
    request: PlacementRequest,
    listed: NaiveDate,
    places: Vec<ProspectDestination>,
    ranked: bool,
    enquiries: FxHashMap<u32, u8>,
    interrupted: Vec<u32>,
    reason: &'static str,
}

impl Invitations {
    /// Let a smaller club put one player on its agenda for a specific duty,
    /// even when the parent's first round would only reach peers. Reuse the
    /// normal contacts, budget and scout capacity checks.
    fn match_requests(batch: &mut [Self], data: &SimulatorData, day: NaiveDate) {
        // The original batch index breaks ties, so a borrower's best
        // candidate is independent of the order in which workers finish.
        let picks = batch
            .par_iter()
            .enumerate()
            .fold(FxHashMap::default, |mut picks, (index, row)| {
                let Some(invitation) = row.invitation.as_ref() else {
                    return picks;
                };
                if row.agenda != Agenda::NewOpening
                    && (!invitation.blocked()
                        || data
                            .country(row.country)
                            .and_then(|c| c.club_league(row.owner))
                            .is_none_or(|l| l.settings.tier != 1))
                {
                    return picks;
                }
                for d in &row.places {
                    let Some(priority) = data.club(d.club).and_then(|b| invitation.sought_by(b))
                    else {
                        continue;
                    };
                    let price = u64::from(d.borrower_wage) + u64::from(d.loan_fee);
                    let choice = (
                        priority == 0,
                        row.agenda,
                        u8::MAX - priority,
                        price,
                        LoanEnquiry::preference(d.club, row.player, day),
                        index,
                    );
                    let pick = picks.entry(d.club).or_insert(choice);
                    *pick = choice.min(*pick);
                }
                picks
            })
            .reduce(FxHashMap::default, |mut picks, other| {
                for (id, choice) in other {
                    let pick = picks.entry(id).or_insert(choice);
                    *pick = choice.min(*pick);
                }
                picks
            });
        batch.par_iter_mut().enumerate().for_each(|(index, row)| {
            Self::prioritise(
                &mut row.places,
                row.country,
                row.familiar,
                row.preferred_home,
                row.prepared,
                &row.enquiries,
                |id| picks.get(&id).is_some_and(|p| p.5 == index),
            );
        });
    }

    /// Answer a live question before cold calling a whole league. A
    /// borrower can volunteer a role without opening a recruitment request.
    /// Preserve the player's preference and an agreed follow-up, and let
    /// the normal shortlist rotate previous contacts and cap calls.
    fn prioritise(
        places: &mut [ProspectDestination],
        country: u32,
        familiar: [u32; 2],
        home: Option<u32>,
        prepared: Option<u32>,
        enquiries: &FxHashMap<u32, u8>,
        selected: impl Fn(u32) -> bool,
    ) {
        let abroad = places
            .iter()
            .any(|d| d.country != country && familiar.contains(&d.country));
        places.sort_by_key(|d| {
            let offered = enquiries.get(&d.club).copied().unwrap_or_default();
            let local = d.country == country || familiar.contains(&d.country);
            // A better opportunity in a familiar league can outrank a cold
            // domestic call. Keep the existing league order for equal offers.
            let minutes = if abroad && local {
                (d.projected_share * 100.).round() as u8
            } else {
                0
            };
            (
                home.is_some_and(|id| d.country != id),
                prepared != Some(d.club),
                u8::MAX - offered,
                !local,
                !selected(d.club),
                u8::MAX - minutes,
            )
        });
    }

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

    fn order_destinations(
        country: &Country,
        club: &Club,
        p: &Player,
        c: &LoanOutCandidate,
        day: NaiveDate,
        level: u8,
        places: &mut Vec<ProspectDestination>,
    ) -> (Option<u32>, Option<u32>) {
        let reliable =
            |d: &ProspectDestination| !club.loan_placements.repeated_shortfall(d.club, day);
        if places.iter().any(reliable) {
            places.retain(reliable);
        }
        let first = club.league_id();
        let step = country.club_league(club.id).map(LeagueLadder::step);
        let return_home = Self::home_first(country, club, p, c, day);
        let preferred_home = return_home.then_some(p.country_id);
        let prepared = p
            .mind
            .career
            .history
            .next_placement
            .filter(|(_, when)| (0..=365).contains(&(day - *when).num_days()))
            .map(|(id, _)| id);
        places.sort_by_cached_key(|d| {
            let domestic = (d.country == country.id)
                .then(|| country.club_league(d.club))
                .flatten();
            let rank = Self::priority(
                return_home && d.country == p.country_id,
                d.country == country.id,
                domestic.is_some_and(|l| Some(l.id) == first),
                step,
                domestic.map(LeagueLadder::step),
            );
            // In August even an elite first team can have no public
            // readings yet. An empty file is not an empty midfield. Use
            // the owner's local grade to prioritise an attainable step,
            // without sending that grade to a prospective borrower.
            let stretch = domestic.is_some()
                && country
                    .club(d.club)
                    .and_then(|b| b.teams.main())
                    .is_some_and(|team| {
                        let anchor =
                            ClubLevelAnchor::for_reputation(team.reputation.overall_score());
                        i16::from(level) < anchor.regular_floor(d.group)
                    });
            (
                rank.0 != 0,
                prepared != Some(d.club),
                rank.0 == 5,
                stretch,
                rank,
            )
        });
        (preferred_home, prepared)
    }

    fn authorise(
        country: &Country,
        club: &Club,
        context: &PlacementClub,
        team: &Team,
        p: &Player,
        day: NaiveDate,
        request: PlacementRequest,
    ) -> (Option<Box<Invitation>>, &'static str, u8) {
        let candidate = ArrivalCandidate::observed(p, day);
        let level = request.local_level(team, p, day, &candidate);
        let mut invitation = None;
        let reason = if level == 0 {
            "no_owner_reading"
        } else if !LoanAssetGuard::for_approach(club, p, day, &country.code).entertains() {
            #[cfg(feature = "career-census")]
            LoanLook::detail(format_args!(
                "authority {day} {} {} hold {:?} committed={}",
                p.id,
                club.id,
                p.release_decision(club.id, day),
                LoanAssetGuard::committed(club, p, day, &country.code)
            ));
            "parent_hold"
        } else {
            let share = ArrivalProjection::home_minutes(
                country,
                club.id,
                candidate,
                day,
                Some(&context.squad),
            );
            if share >= request.minimum {
                "home_role"
            } else {
                invitation = Some(Box::new(Invitation::prepare(
                    country,
                    club,
                    &context.summary,
                    team,
                    p,
                    day,
                    share,
                    Some(request),
                )));
                "no_opening"
            }
        };
        (invitation, reason, level)
    }
    fn offered_minutes(questions: &[LoanEnquiry]) -> FxHashMap<u32, u8> {
        let mut by_club = FxHashMap::default();
        for q in questions.iter().filter(|q| !q.interrupted()) {
            let share = by_club.entry(q.borrower).or_insert(0_u8);
            *share = (*share).max(q.priority);
        }
        by_club
    }

    fn proposed_jobs(
        enquiries: &Enquiries,
        team: &Team,
        p: &Player,
        club: &Club,
        request: PlacementRequest,
        day: NaiveDate,
    ) -> Vec<LoanEnquiry> {
        let search = club.transfer_plan.placement_searches.get(&p.id);
        enquiries
            .get(&(club.id, p.id))
            .into_iter()
            .flatten()
            .copied()
            .filter(|q| {
                let new = q.fits(request)
                    && q.same_squad(p.registration, team.id)
                    && search
                        .and_then(|s| s.screened.get(&q.borrower))
                        .is_none_or(|last| {
                            day - *last >= Duration::days(7) || q.interrupted() && *last < q.day
                        });
                if !new {
                    q.trace(day, "unchanged");
                }
                new
            })
            .collect()
    }

    fn prepare(
        country: &Country,
        club: &Club,
        context: &PlacementClub,
        c: &LoanOutCandidate,
        market: &DevelopmentMarket,
        fresh: &Openings,
        enquiries: &Enquiries,
        day: NaiveDate,
    ) -> Option<Self> {
        let _stage = SimulationProfiler::stage_scope("Prepare loan invitations", 2);
        let team = club.teams.find_team_with_player(c.player_id)?;
        let p = team.players.find(c.player_id)?;
        if !p.statuses.has(PlayerStatusType::Loa) || !p.placement_term_available(day) {
            return None;
        }
        let listed = context.summary.listed_for_loan(p.id)?;
        let group = p.position().position_group();
        let fresh = &fresh[group.index()];
        let current = PlacementRequest::recommend(team, p, c.reason, day)?;
        let (request, early) = current.refresh(c.placement, day);
        let questions = Self::proposed_jobs(enquiries, team, p, club, request, day);
        if early && fresh.is_empty() && questions.is_empty() {
            return None;
        }
        let mut places = Vec::new();
        let mut preferred_home = None;
        let mut prepared = None;
        let familiar = market.player_markets(p);
        let (invitation, reason, level) =
            Self::authorise(country, club, context, team, p, day, request);
        if reason == "no_opening" {
            let network = context
                .network
                .get_or_init(|| PlacementNetwork::read(club, country, market, day));
            let capacity = network
                .contactable(country, market, p, day, familiar, early.then_some(fresh))
                .with_enquiries(market, &questions)
                .for_duty(p, request);
            let original = p
                .mandate()
                .and_then(|m| m.prospect_appraisal)
                .map_or([None; 3], |a| a.destinations);
            places = capacity.placement_destinations(
                group,
                level,
                p.country_id,
                p.owner_wage(),
                &original,
            );
            places.retain(|d| request.reachable(d, day));
            #[cfg(feature = "career-census")]
            request.trace_markets(day, p, club, &places);
            (preferred_home, prepared) =
                Self::order_destinations(country, club, p, c, day, level, &mut places);
            for q in &questions {
                q.trace(
                    day,
                    if places.iter().any(|p| p.club == q.borrower) {
                        "screen"
                    } else {
                        "unsuitable"
                    },
                );
            }
        }
        if early && places.is_empty() {
            return None;
        }
        let after = p
            .mind
            .career
            .history
            .campaign
            .filter(|c| c.needs_games() && c.last < day && p.mind.career.history.owner == club.id)
            .map(|c| c.last);
        let agenda = club
            .transfer_plan
            .placement_searches
            .get(&p.id)
            .filter(|s| s.keep(day, c.reason, listed))
            .map_or(Agenda::Ordinary, |s| s.agenda(&places, fresh, after));
        Some(Self {
            agenda,
            familiar,
            country: country.id,
            preferred_home,
            prepared,
            enquiries: Self::offered_minutes(&questions),
            interrupted: questions
                .iter()
                .filter(|q| q.interrupted())
                .map(|q| q.borrower)
                .collect(),
            fresh: early,
            owner: club.id,
            player: p.id,
            invitation,
            request,
            listed,
            reason: if places.is_empty() { reason } else { "search" },
            places,
            ranked: false,
        })
    }

    /// Capacity can only shrink while contacts are made. Rank the available
    /// jobs now, retaining the original order when a later withdrawal could
    /// change the rotation point of a continuing search.
    fn project(
        &mut self,
        data: &SimulatorData,
        round: &InvitationRound,
        changed: &Openings,
        day: NaiveDate,
        refresh_owner: bool,
        allow_bonus: bool,
    ) {
        if self.places.is_empty() {
            return;
        }
        let Some(owner) = data.club(self.owner) else {
            return;
        };
        let plan = &owner.transfer_plan;
        let Some(row) = plan
            .loan_out_candidates
            .iter()
            .find(|r| r.player_id == self.player && r.status == LoanOutStatus::Listed)
        else {
            return;
        };
        let empty = PlacementSearch::new(row.reason, self.listed, day);
        let search = plan
            .placement_searches
            .get(&self.player)
            .filter(|s| s.keep(day, row.reason, self.listed))
            .unwrap_or(&empty);
        let check_room = self.agenda != Agenda::Ordinary || search.contacts.is_empty();
        if check_room {
            self.places
                .retain(|d| round.has_room(data, d.country, d.club));
            if self.places.is_empty() {
                self.reason = "capacity";
                return;
            }
        }
        let group = &changed[self.request.position.position_group().index()];
        self.ranked = !check_room || self.fresh || search.next_club.is_none();
        let mut preview;
        let places = if self.ranked {
            &mut self.places
        } else {
            preview = self.places.clone();
            &mut preview
        };
        search.rank(places, self.fresh, group, &self.interrupted);
        if refresh_owner {
            // The live turn writes this request in begin(). Pass it explicitly
            // while reading the new home minutes ahead of that write.
            self.invitation =
                Invitation::refresh(data, self.owner, self.player, day, Some(self.request))
                    .map(Box::new);
        }
        let Some(offer) = self.invitation.as_mut() else {
            return;
        };
        if LoanLook::observing(self.player) {
            return;
        }
        let funds = if search.unanswered && allow_bonus {
            StartBonus::funds(owner)
        } else {
            0
        };
        for place in places.iter().take(PlacementSearch::SCREENS) {
            offer.project(
                data,
                round,
                place.country,
                place.club,
                place.loan_fee,
                None,
                funds,
            );
        }
    }

    fn begin(&self, plan: &mut ClubTransferPlan, day: NaiveDate) -> Option<PlacementSearch> {
        let row = plan
            .loan_out_candidates
            .iter_mut()
            .find(|r| r.player_id == self.player && r.status == LoanOutStatus::Listed)?;
        row.placement = Some(self.request);
        let mut search = plan
            .placement_searches
            .remove(&self.player)
            .filter(|s| s.keep(day, row.reason, self.listed))
            .unwrap_or_else(|| PlacementSearch::new(row.reason, self.listed, day));
        search.paused = false;
        search.purpose = row.reason;
        search.reviewed = day;
        search.listed = self.listed;
        Some(search)
    }

    fn shortlist(
        &mut self,
        data: &SimulatorData,
        day: NaiveDate,
        round: &mut InvitationRound,
        search: &mut PlacementSearch,
        changed: &Openings,
    ) -> Vec<ProspectDestination> {
        let look = LoanLook::new(day, LoanRoute::Invitation, self.player, self.owner, 0);
        look.preference(self.request);
        let mut places = take(&mut self.places);
        let mut reason = self.reason;
        if !places.is_empty() && (self.agenda != Agenda::Ordinary || search.contacts.is_empty()) {
            places.retain(|d| round.still_has_room(data, d.country, d.club, day));
            if places.is_empty() {
                reason = "capacity";
            }
        }
        look.outreach(Outreach::Review {
            keeper: self.request.position.is_goalkeeper(),
            jobs: places.len(),
            reason,
        });
        if self.ranked {
            search.truncate(&mut places, self.fresh);
        } else {
            search.shortlist(
                &mut places,
                self.fresh,
                &changed[self.request.position.position_group().index()],
                &self.interrupted,
            );
        }
        places
    }

    fn send(
        &mut self,
        data: &mut SimulatorData,
        day: NaiveDate,
        round: &mut InvitationRound,
        allow_bonus: bool,
        changed: &Openings,
    ) {
        let _stage = SimulationProfiler::stage_scope("Send loan invitations", 2);
        let Some(owner) = data
            .country_mut(self.country)
            .and_then(|c| c.club_mut(self.owner))
        else {
            return;
        };
        let Some(mut search) = self.begin(&mut owner.transfer_plan, day) else {
            return;
        };
        let funds = if search.unanswered && allow_bonus {
            StartBonus::funds(owner)
        } else {
            0
        };
        let places = self.shortlist(data, day, round, &mut search, changed);
        let mut contacted = 0;
        let mut commitment = None;
        let mut obstacle = match self.reason {
            "parent_hold" | "home_role" => Obstacle::Owner,
            "no_owner_reading" => Obstacle::Evidence,
            _ => Obstacle::Vacancy,
        };
        if !places.is_empty() && round.needs_refresh(self.owner) {
            self.invitation = Invitation::new(data, self.owner, self.player, day).map(Box::new);
        }
        if let Some(invitation) = &mut self.invitation {
            for place in places {
                let reply = invitation.send(
                    data,
                    place.country,
                    place.club,
                    Some(place.loan_fee),
                    funds,
                    round,
                );
                search.screened.insert(place.club, day);
                obstacle = reply.obstacle(obstacle);
                // A scout with no appointment has made no assessment. Keep
                // the screen for rotation but don't spend one of three calls.
                if !matches!(reply, Reply::Skipped(_) | Reply::Deferred) {
                    search.contacts.insert(place.club, (day, reply));
                    contacted += 1;
                }
                if let Reply::Opened(cap) = reply {
                    commitment = Some(cap);
                    break;
                }
                if contacted == 3 {
                    if !self.fresh {
                        search.next_club = None;
                    }
                    break;
                }
            }
        }
        if contacted > 0
            && let Some(p) = data.player_mut(self.player)
        {
            use crate::club::player::model::duties::Duty;
            p.duty_action(self.owner, day, Duty::SeekLoan, true);
        }
        if let Some(owner) = data
            .country_mut(self.country)
            .and_then(|c| c.club_mut(self.owner))
        {
            if let Some(cap) = commitment {
                owner.transfer_plan.loan_commitments += u64::from(cap);
            } else if !self.fresh || contacted > 0 {
                search.unanswered |= contacted > 0;
                if let Some(p) = owner
                    .teams
                    .teams
                    .iter_mut()
                    .find_map(|team| team.players.find_mut(self.player))
                {
                    p.mind.career.history.stalled(obstacle, day);
                }
            }
            owner
                .transfer_plan
                .placement_searches
                .insert(self.player, search);
        }
    }
}

impl LoanPipeline {
    /// Resolve both parties before the world is split into country markets.
    pub(crate) fn review_placements(
        data: &mut SimulatorData,
        market: &DevelopmentMarket,
        day: NaiveDate,
    ) {
        Self::review_offers(data, market, day, MarketSwitches::start_bonus_enabled());
    }

    fn collect_visits(
        country: &mut Country,
        market: &DevelopmentMarket,
        day: NaiveDate,
    ) -> (Openings, Vec<(u32, LoanVisit)>) {
        let fresh = market.new_openings(country, day);
        let mut visits = Vec::new();
        for club in &mut country.clubs {
            let plan = &mut club.transfer_plan;
            visits.extend(plan.loan_visits.drain(..).map(|v| (country.id, v)));
            plan.prune_loan_leads(day);
            plan.placement_searches.retain(|id, search| {
                let renewed = plan.loan_out_candidates.iter().find(|c| c.player_id == *id);
                (search.paused || !plan.loan_withdrawals.contains(id))
                    && renewed.is_none_or(|c| {
                        search.compatible(c.reason) && c.status != LoanOutStatus::Completed
                    })
                    && (day - search.reviewed).num_days() <= 365
                    && club
                        .teams
                        .iter()
                        .find_map(|team| team.players.find(*id))
                        .is_some_and(|p| {
                            !p.is_on_loan()
                                && !p.statuses.has(PlayerStatusType::Trn)
                                && (!search.paused || p.can_resume_for(club.id, day))
                        })
            });
        }
        (fresh, visits)
    }

    fn review_visits(
        data: &mut SimulatorData,
        market: &DevelopmentMarket,
        day: NaiveDate,
        round: &mut InvitationRound,
    ) -> Openings {
        let reviews: Vec<_> = data
            .continents
            .par_iter_mut()
            .flat_map(|c| c.countries.par_iter_mut())
            .map(|country| Self::collect_visits(country, market, day))
            .collect();
        let mut visits = Vec::new();
        let mut fresh = Openings::default();
        for (openings, jobs) in reviews {
            visits.extend(jobs);
            for (group, clubs) in fresh.iter_mut().zip(openings) {
                group.extend(clubs);
            }
        }
        let preparation = SimulationProfiler::phase_scope("Prepare loan visits", 3);
        round.prepare_contacts(data, day);
        round.prepare(
            data,
            day,
            visits.iter().map(|(market, v)| (*market, v.borrower)),
        );
        // Restore future appointments before rescheduling today's reports.
        // A follow-up cannot take another player's reserved session.
        visits.par_sort_unstable_by_key(|(market, v)| {
            (
                *market,
                v.borrower,
                v.scheduled < day,
                v.scheduled,
                v.observer,
                v.player,
            )
        });
        // A report, vacancy and funding check can all use the same morning
        // squad. Keep the unreviewed visit for a retry if talks reserve a
        // shirt before this report's turn. Observers see only actual checks.
        let assessment_phase = SimulationProfiler::phase_scope("Assess loan visits", 4);
        let reviews: Vec<_> = visits
            .par_iter()
            .map(|(market, visit)| {
                (!LoanLook::observing(visit.player)).then(|| {
                    let mut staged = visit.clone();
                    let assessment = staged.assess_visit(data, *market, day, round);
                    (staged, assessment)
                })
            })
            .collect();
        drop(assessment_phase);
        let mut offers = Self::visit_offers(data, &visits, &reviews, day, round);
        drop(preparation);
        let _phase = SimulationProfiler::phase_scope("Apply loan visit decisions", 3);
        for ((market_id, original), review) in visits.into_iter().zip(reviews) {
            let (mut visit, assessment) = match review {
                Some(result) if !round.needs_refresh(original.borrower) => result,
                _ => {
                    let mut visit = original;
                    let assessment = visit.assess_visit(data, market_id, day, round);
                    (visit, assessment)
                }
            };
            let Some(decision) = assessment else {
                visit.close(data, market_id, day);
                continue;
            };
            let ready = visit.apply_review(decision, data, market_id, day, round);
            if let Some(club) = data.club_mut(visit.borrower) {
                let (owner, player, borrower, fee) =
                    (visit.owner, visit.player, visit.borrower, visit.fee);
                club.transfer_plan.loan_visits.push(visit);
                if !ready {
                    continue;
                }
                Self::contact_after_visit(
                    data,
                    round,
                    &mut offers,
                    day,
                    market_id,
                    owner,
                    player,
                    borrower,
                    fee,
                );
            }
        }
        fresh
    }

    fn visit_offers(
        data: &SimulatorData,
        visits: &[(u32, LoanVisit)],
        reviews: &[Option<(LoanVisit, Option<VisitDecision>)>],
        day: NaiveDate,
        round: &InvitationRound,
    ) -> FxHashMap<(u32, u32), Box<Invitation>> {
        // Two reports for the same player may compete for priority in a
        // borrower's diary. Consult the live order for those pairs.
        let mut unique = FxHashMap::default();
        for (_, v) in visits {
            unique
                .entry((v.borrower, v.player))
                .and_modify(|one| *one = false)
                .or_insert(true);
        }
        let ready = visits
            .iter()
            .zip(reviews)
            .filter_map(|((market, _), review)| {
                let (visit, decision) = review.as_ref()?;
                if !unique[&(visit.borrower, visit.player)] {
                    return None;
                }
                match decision.as_ref()? {
                    VisitDecision::Contact => Some((*market, visit)),
                    VisitDecision::FollowUp { .. } if visit.assessed() => Some((*market, visit)),
                    _ => None,
                }
            });
        Invitation::for_visits(data, ready, day, round)
    }

    fn contact_after_visit(
        data: &mut SimulatorData,
        round: &mut InvitationRound,
        offers: &mut FxHashMap<(u32, u32), Box<Invitation>>,
        day: NaiveDate,
        market_id: u32,
        owner: u32,
        player: u32,
        borrower: u32,
        fee: u32,
    ) {
        // A club that has just taken another player has different
        // home minutes. An offer for this player can change his listing.
        let key = (owner, player);
        let mut fresh_offer;
        let contact = match offers.get_mut(&key) {
            Some(offer) if !round.needs_refresh(owner) => offer,
            _ => {
                let Some(offer) = Invitation::new(data, owner, player, day) else {
                    return;
                };
                fresh_offer = offer;
                &mut fresh_offer
            }
        };
        let reply = contact.send(data, market_id, borrower, Some(fee), 0, round);
        if matches!(reply, Reply::Opened(_)) {
            offers.remove(&key);
        }
        if !matches!(reply, Reply::Skipped("closed_route" | "capacity"))
            && let Some(v) = data
                .club_mut(borrower)
                .and_then(|c| c.transfer_plan.loan_visits.last_mut())
        {
            v.answered = true;
        }
    }

    pub(super) fn review_offers(
        data: &mut SimulatorData,
        market: &DevelopmentMarket,
        day: NaiveDate,
        allow_bonus: bool,
    ) {
        let _phase = SimulationProfiler::phase_scope("Review loan candidates", 1);
        let mut round = InvitationRound::default();
        let fresh = SimulationProfiler::phase("Review loan visits", 2, || {
            Self::review_visits(data, market, day, &mut round)
        });
        let preparation = SimulationProfiler::phase_scope("Search for loan placements", 2);
        let enquiries = LoanEnquiry::collect(data, day);
        // All owners prepare against the same snapshot. Only the ordered
        // conversations below can commit money, book a scout or open talks.
        let mut batch: Vec<_> = data
            .continents
            .par_iter()
            .flat_map(|area| area.countries.par_iter())
            .flat_map(|country| {
                ScoutingFees::by_club(country).map(move |(club, fees)| (country, club, fees))
            })
            .filter(|(_, club, _)| !club.transfer_plan.loan_out_candidates.is_empty())
            .flat_map_iter(|(country, club, fees)| {
                let context = PlacementClub {
                    summary: SummaryClubContext::with_fees(country, club, day, true, fees),
                    squad: ProjectionSquad::default(),
                    network: OnceCell::new(),
                };
                let (openings, questions) = (&fresh, &enquiries);
                club.transfer_plan
                    .loan_out_candidates
                    .iter()
                    .filter(|c| {
                        c.status == LoanOutStatus::Listed
                            && (c.reason.expects_guaranteed_minutes() || c.placement.is_some())
                    })
                    .filter_map(move |c| {
                        Invitations::prepare(
                            country, club, &context, c, market, openings, questions, day,
                        )
                    })
            })
            .collect();
        Invitations::match_requests(&mut batch, data, day);
        round.prepare(
            data,
            day,
            batch
                .iter()
                .flat_map(|i| i.places.iter().take(PlacementSearch::SCREENS))
                .map(|p| (p.country, p.club)),
        );
        batch.par_sort_unstable_by_key(|i| (i.agenda, i.country, i.owner, i.player));
        drop(preparation);
        // Refresh in groups. An early bid used to force every subsequent
        // check involving either club back onto the thread making the calls.
        // Only changes within this group now need a live recheck.
        let mut arrivals = FxHashSet::default();
        for group in batch.chunks_mut(2048) {
            SimulationProfiler::phase("Project loan offers", 2, || {
                round.prepare_contacts(data, day);
                group.par_iter_mut().for_each(|i| {
                    i.project(
                        data,
                        &round,
                        &fresh,
                        day,
                        arrivals.contains(&i.owner),
                        allow_bonus,
                    );
                });
            });
            let _contacts = SimulationProfiler::phase_scope("Contact loan candidates", 2);
            for invites in group {
                invites.send(data, day, &mut round, allow_bonus, &fresh);
            }
            arrivals.extend(round.arrivals());
        }
        batch.into_par_iter().for_each(drop);
    }
}

enum VisitDecision {
    Wait,
    Contact,
    FollowUp { confirm: bool, until: NaiveDate },
}

impl LoanVisit {
    fn close(&self, data: &mut SimulatorData, market_id: u32, day: NaiveDate) {
        let reason = if !self.live(day) {
            "expired"
        } else if LoanEnquiry::after_move(data, self, market_id, day).is_some() {
            "relocated"
        } else {
            "closed"
        };
        LoanLook::new(
            day,
            LoanRoute::Invitation,
            self.player,
            self.owner,
            self.borrower,
        )
        .outreach(Outreach::LeadEnded(reason));
    }

    fn record_match(
        &mut self,
        club: &Club,
        p: &Player,
        team: &Team,
        day: NaiveDate,
        look: LoanLook,
    ) {
        if !self.reviewed
            && self.match_visit()
            && day > self.scheduled
            && AbilityEstimator::on(p, day).latest_match == Some(self.scheduled)
            && self.attend(club, p, team, day)
        {
            look.outreach(Outreach::Visit {
                observer: self.observer,
                assessed: true,
            });
        }
        self.reviewed = true;
    }

    /// Validate the invitation before using the observer's time. The day's
    /// training is delivered after this pass, so a report can be read tomorrow.
    fn assess_visit(
        &mut self,
        data: &SimulatorData,
        market: u32,
        day: NaiveDate,
        round: &InvitationRound,
    ) -> Option<VisitDecision> {
        if !self.live(day) {
            return None;
        }
        let parent = data.club(self.owner)?;
        let team = parent.teams.find(self.team)?;
        let p = team.players.find(self.player)?;
        let country = data.country(market)?;
        if p.placement_held(day)
            && self.same_registration(p, team)
            && p.can_resume_for(parent.id, day)
            && parent
                .transfer_plan
                .placement_searches
                .get(&p.id)
                .is_some_and(|s| s.paused)
        {
            // No new observation or approach during the hold. A missed appointment
            // cannot be reconstructed later from training the scout did not see.
            return (self.reviewed || self.scheduled > day).then_some(VisitDecision::Wait);
        }
        let mut job = PlacementRequest::of(parent, p.id)?;
        job.support = p.loan_support(day);
        let club = country.club(self.borrower)?;
        if !self.same_registration(p, team)
            || !p.statuses.has(PlayerStatusType::Loa)
            || !p.placement_term_available(day)
            || p.release_decision(parent.id, day)
                .is_some_and(|r| !r.approved())
            || parent.transfer_plan.loan_withdrawals.contains(&p.id)
            || parent.transfer_plan.keeps_in_the_side(p, day)
            || (job.position, job.duty) != (self.position, self.duty)
            || LoanRefusal::stands(club, p.id, self.owner, day, Some(country))
            || round.already_talking(country, p.id, self.borrower)
        {
            return None;
        }
        let main = club.teams.main()?;
        let end = LoanPipeline::season_end(country, club.id, day);
        let mut board = LoanFootballBoard::new(country, club, main, day, end);
        if let Some(outlook) = round.outlook(self.borrower) {
            board.share_outlook(outlook);
        }
        let home = LoanFootballBoard::home(parent.teams.main(), p);
        let candidate = ArrivalCandidate::observed(p, day);
        let look = LoanLook::new(day, LoanRoute::Invitation, p.id, self.owner, self.borrower);
        // A new lineup blocks an offer or a first trip. Finish a booked
        // assessment and keep its evidence through the original deadline.
        let report_due = !self.reviewed && day > self.scheduled && candidate.needs_observation();
        if report_due {
            if !self.attend(club, p, team, day) {
                return None;
            }
            look.outreach(Outreach::Visit {
                observer: self.observer,
                assessed: self.assessed(),
            });
        }
        let Some(share) = board.vacancy(candidate, job, home, Some(self)) else {
            return self.keep_without_vacancy().then_some(VisitDecision::Wait);
        };
        let pay = board.funding(
            look,
            p.country_id,
            f64::from(self.fee),
            p.owner_wage(),
            p.loan_subsidy(),
            p.loan_support(day),
        )?;
        pay.check(f32::from(share) / 100.0, home, look)?;
        if self.answered {
            return Some(VisitDecision::Wait);
        }
        if !candidate.needs_observation() {
            self.record_match(club, p, team, day, look);
        } else if report_due || self.initial_level().is_some() {
            let until = job.preference.map_or(end, |v| v.expires.min(end));
            let confirm = self
                .initial_level()
                .is_some_and(|level| board.needs_confirmation(candidate, level, job, home));
            if confirm || !self.assessed() {
                return Some(VisitDecision::FollowUp { confirm, until });
            }
        }
        if candidate.needs_observation() && !self.assessed() {
            return Some(VisitDecision::Wait);
        }
        // A full club replies "capacity" and leaves the visit unanswered.
        // The diary can be restored without pricing or making that call.
        if !LoanLook::observing(p.id)
            && club.id != parent.id
            && !club.is_rival(parent.id)
            && !round.needs_refresh(club.id)
            && !round.has_room(data, market, club.id)
        {
            return Some(VisitDecision::Wait);
        }
        Some(VisitDecision::Contact)
    }

    /// Only the ordered pass can reserve the next free session on a scout's diary.
    fn apply_review(
        &mut self,
        decision: VisitDecision,
        data: &SimulatorData,
        market: u32,
        day: NaiveDate,
        round: &mut InvitationRound,
    ) -> bool {
        let VisitDecision::FollowUp { confirm, until } = decision else {
            return matches!(decision, VisitDecision::Contact);
        };
        let Some(country) = data.country(market) else {
            return false;
        };
        let Some(club) = country.club(self.borrower) else {
            return false;
        };
        let Some(team) = data.club(self.owner).and_then(|c| c.teams.find(self.team)) else {
            return false;
        };
        let Some(p) = team.players.find(self.player) else {
            return false;
        };
        let look = LoanLook::new(day, LoanRoute::Invitation, p.id, self.owner, self.borrower);
        let fixtures = round.fixtures(country, self.borrower, day);
        if confirm && self.confirm(fixtures, club, p, team, day, until) {
            look.outreach(Outreach::LeadEnded("confirmation_booked"));
            return false;
        }
        if !self.assessed() {
            if self.replace_miss(fixtures, club, p, team, day, until) {
                look.outreach(Outreach::LeadEnded("replacement_booked"));
            } else {
                self.answered = true;
                look.outreach(Outreach::LeadEnded("missed_observation"));
            }
        }
        self.assessed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::mind::access::{Blockage, CareerAccess};
    use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};

    #[test]
    fn the_parent_can_target_a_division_from_practice_after_one_youth_match() {
        use crate::club::player::statistics::TestDisplay;
        use crate::club::player::training::SessionReport;
        use crate::club::player::training::observation::TrainingPlace;
        use crate::r#match::PlayerMatchEndStats;
        use crate::{TeamType, TrainingType};
        let day = TestDate::today();
        let team = TestTeam::new(11).club_id(1).build();
        let position = PlayerPositionType::Goalkeeper;
        let mut player = TestPlayer::new(44)
            .age(19)
            .position(position)
            .fit()
            .contract_until(30_000, day + Duration::days(730))
            .build();
        let line = PlayerMatchEndStats::neutral(position.position_group(), 90, 4.0);
        TestDisplay::record_for_team(&mut player, day, position, &line, TeamType::U18);
        let request =
            PlacementRequest::recommend(&team, &player, LoanOutReason::BlockedByDepth, day)
                .unwrap();
        assert!(request.level > 0 && request.level < 70);
        let read = |player: &Player| {
            request.local_level(&team, player, day, &ArrivalCandidate::observed(player, day))
        };
        let mut report = SessionReport {
            date: day,
            registration: player.registration,
            position,
            ordinal: 0,
            drill: None,
            coach: 12,
            grade: 15.0,
            place: TrainingPlace {
                club: Some(2),
                team: Some(team.id),
            },
            session: TrainingType::GoalkeeperTraining,
        };
        let untrained = read(&player);
        for club in [2, team.club_id] {
            report.place.club = Some(club);
            for i in 1..=25 {
                report.date = day - Duration::days(i);
                player.training_history.record_session(&report);
            }
            if club != team.club_id {
                assert_eq!(read(&player), untrained);
            }
        }
        assert!(read(&player) > 70);
        assert_eq!(AbilityEstimator::level_on(&player, day), request.level);
        TestDisplay::at_level(&mut player, day, 95);
        let established =
            PlacementRequest::recommend(&team, &player, LoanOutReason::BlockedByDepth, day)
                .unwrap();
        assert_eq!(
            established.local_level(
                &team,
                &player,
                day,
                &ArrivalCandidate::observed(&player, day)
            ),
            established.level
        );
    }

    #[test]
    fn an_unknown_reserve_can_earn_a_visit_but_a_poor_reading_stands() {
        let unknown = Invitation::scouting_priority(None, 115);
        assert_eq!(unknown, Some(0));
        assert_eq!(Invitation::scouting_priority(Some(95), 115), None);
        assert!(Invitation::scouting_priority(Some(116), 115) > unknown);
        assert!(
            Invitation::scouting_priority(Some(125), 115)
                > Invitation::scouting_priority(Some(116), 115)
        );
    }

    #[test]
    fn a_real_enquiry_can_reach_the_shortlist_ahead_of_speculative_domestic_calls() {
        let day = TestDate::today();
        let mut places: Vec<_> = (1..=12)
            .map(|id| ProspectDestination {
                country: if id < 9 { 1 } else { 2 },
                club: id,
                group: PlayerFieldPositionGroup::Midfielder,
                projected_share: 0.6,
                borrower_wage: 0,
                loan_fee: 0,
                available_from: day,
                through: day + Duration::days(30),
            })
            .collect();
        let enquiries = [(9, 25), (11, 50)].into_iter().collect();
        Invitations::prioritise(&mut places, 1, [1, 1], None, Some(12), &enquiries, |id| {
            id == 8
        });
        let mut search = PlacementSearch::new(LoanOutReason::LackOfPlayingTime, day, day);
        search.shortlist(&mut places, false, &Default::default(), &[]);
        assert_eq!(
            places.iter().map(|d| d.club).collect::<Vec<_>>(),
            [12, 11, 9, 8, 1, 2]
        );
        Invitations::prioritise(
            &mut places,
            1,
            [1, 1],
            Some(1),
            Some(12),
            &enquiries,
            |_| false,
        );
        assert_eq!(places[0].country, 1);
    }

    #[test]
    fn a_fresh_opening_does_not_restart_the_weekly_search() {
        let day = TestDate::today();
        let mut search = PlacementSearch::new(LoanOutReason::LackOfPlayingTime, day, day);
        let job = |club| ProspectDestination {
            country: 1,
            club,
            group: PlayerFieldPositionGroup::Defender,
            projected_share: 0.6,
            borrower_wage: 0,
            loan_fee: 0,
            available_from: day,
            through: day + Duration::days(30),
        };
        let openings: Vec<_> = (1..=12).map(job).collect();
        let mut first = openings.clone();
        search.shortlist(&mut first, false, &Default::default(), &[]);
        assert_eq!(first.len(), 6);
        assert_eq!(first[0].club, 1);
        search.screened.extend(first.iter().map(|d| (d.club, day)));
        let mut fresh = vec![job(20)];
        search.shortlist(&mut fresh, true, &Default::default(), &[]);
        assert_eq!(fresh[0].club, 20);
        let mut second = openings.clone();
        let next = day + Duration::days(7);
        assert!(search.keep(next, search.purpose, next));
        assert!(!search.keep(next, LoanOutReason::FinancialRelief, next));
        search.shortlist(&mut second, false, &Default::default(), &[]);
        assert_eq!(second.len(), 6);
        assert_eq!(second[0].club, 7);
        assert!(second.iter().all(|d| d.club > 6));
        search
            .screened
            .extend(second.iter().map(|d| (d.club, next)));
        search.contacts.insert(1, (day, Reply::Declined));
        let mut third = openings;
        search.shortlist(&mut third, false, &Default::default(), &[]);
        assert_eq!(third[0].club, 2);
    }

    #[test]
    fn recurring_checks_yield_to_an_untried_duty_and_a_changed_opening() {
        let day = TestDate::today();
        let mut repeated = PlacementSearch::new(LoanOutReason::NeedsFirstTeamMinutes, day, day);
        let mut waiting = repeated.clone();
        let mut jobs: Vec<_> = (1..=12)
            .map(|club| ProspectDestination {
                country: 1,
                club,
                group: PlayerFieldPositionGroup::Defender,
                projected_share: 0.6,
                borrower_wage: 0,
                loan_fee: 0,
                available_from: day,
                through: day + Duration::days(120),
            })
            .collect();
        for d in &jobs {
            repeated.screened.insert(d.club, day);
            if d.club != 11 {
                waiting.screened.insert(d.club, day);
            }
        }
        let open = FxHashSet::default();
        assert_eq!(repeated.agenda(&jobs, &open, None), Agenda::Repeat);
        assert!(waiting.agenda(&jobs, &open, None) < repeated.agenda(&jobs, &open, None));
        assert_eq!(repeated.last_contact(2), None);
        let changed = [10].into_iter().collect();
        assert_eq!(repeated.agenda(&jobs, &changed, None), Agenda::NewOpening);
        let earlier = day - Duration::days(1);
        assert!(repeated.explored_without_contact(earlier));
        assert!(!repeated.explored_without_contact(day));
        repeated.contacts.insert(2, (day, Reply::Declined));
        assert!(!repeated.explored_without_contact(earlier));
        assert_eq!(repeated.agenda(&jobs, &changed, None), Agenda::Ordinary);
        assert_eq!(repeated.agenda(&jobs, &open, Some(day)), Agenda::NewOpening);
        assert_eq!(repeated.last_contact(2), Some(day));
        repeated
            .contacts
            .insert(3, (day + Duration::days(1), Reply::Deferred));
        assert_eq!(
            repeated.agenda(&jobs, &changed, Some(day)),
            Agenda::Ordinary
        );
        waiting.next_club = Some(12);
        waiting.screened.remove(&12);
        waiting.shortlist(&mut jobs, false, &changed, &[]);
        assert_eq!(jobs.len(), 6);
        assert_eq!((jobs[0].club, jobs[1].club), (10, 11));
        assert!(waiting.contacts.is_empty());
    }

    #[test]
    fn a_search_needs_football_and_two_willing_parties_at_any_age() {
        let day = TestDate::today();
        let t = TestTeam::new(1).club_id(1).build();
        for (age, position) in [
            (17, PlayerPositionType::Goalkeeper),
            (30, PlayerPositionType::DefenderLeft),
        ] {
            let mut p = TestPlayer::new(42)
                .age(age)
                .position(position)
                .contract_until(30_000, day + Duration::days(730))
                .build();
            let search = |p: &Player| {
                PlacementRequest::recommend(&t, p, LoanOutReason::LackOfPlayingTime, day)
            };
            let access = CareerAccess {
                club: 1,
                available: true,
                settled: true,
                cause: Some(Blockage::NoProgramme),
                fixtures: Some(0),
                ..Default::default()
            };
            p.mind.career.history.observe(1, day, access);
            let request = search(&p).unwrap();
            assert_eq!(request.position, position);
            assert_eq!(request.minimum, if age == 17 { 0.50 } else { 0.25 });
            p.mind.career.history.home.cover = true;
            assert!(search(&p).is_none());
            p.mind.career.history.home.cover = false;
            let s = p.mind_situation(day, 1, "");
            p.review_objective(&s, day, 1);
            p.mind.career.objective.as_mut().unwrap().action = Action::Settle;
            assert!(search(&p).is_none());
        }
    }

    #[test]
    fn a_familiar_market_can_offer_more_minutes_without_overriding_a_live_enquiry() {
        let day = TestDate::today();
        let mut places: Vec<_> = [(1, 0.6), (2, 0.8), (3, 0.75), (4, 0.85), (5, 0.55)]
            .into_iter()
            .map(|(id, projected_share)| ProspectDestination {
                country: id,
                club: id,
                group: PlayerFieldPositionGroup::Goalkeeper,
                projected_share,
                borrower_wage: 0,
                loan_fee: 0,
                available_from: day,
                through: day + Duration::days(180),
            })
            .collect();
        let enquiries = [(5, 55)].into_iter().collect();
        Invitations::prioritise(&mut places, 1, [2, 3], None, None, &enquiries, |_| false);
        assert_eq!(
            places.iter().map(|d| d.club).collect::<Vec<_>>(),
            [5, 2, 3, 1, 4]
        );
    }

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
