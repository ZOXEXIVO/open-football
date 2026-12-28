//! The football a club can offer incoming players after its existing commitments.

use super::development::DevelopmentCapacity;
use super::youth::YouthRecruitment;
use crate::PlayerPositionType;
use crate::club::board::mandate::{
    MandatePurpose, PlannedShirt, ProspectAppraisal, ProspectDestination, ProspectObjective,
    SigningMandate,
};
use crate::club::player::mind::MindSituation;
use crate::club::staff::CoachProfile;
use crate::club::staff::coach::projection::{
    ArrivalCandidate, BorrowerPlayingTime, BorrowerShirts, LoanProgramme, ProjectionSquad,
    ShirtReservation,
};
use crate::club::staff::coach::{ShareClimate, SquadDepthChart};
use crate::club::staff::perception::FootballObserver;
use crate::club::staff::perception::ability::PublicRoles;
use crate::club::staff::perception::{
    AbilityEstimator, EstimationContext, PotentialEstimate, PotentialEstimator,
};
use crate::r#match::squad::selection::TacticalDuty;
use crate::r#match::squad::selection::scoring::SelectionRecord;
use crate::transfers::TransferListingType;
use crate::transfers::deal::offer::{
    ArrivalTerm, PersonalTermsOffer, PromisedSquadStatus, TransferClause, TransferOffer,
};
use crate::transfers::loan::PlacementMinutes;
use crate::transfers::loan::observation::{LoanCheck, LoanCondition, LoanLook};
use crate::transfers::loan::{Contribution, LoanSupport, LoanTerm, PlacementRequest};
use crate::transfers::pipeline::TransferNeedReason;
use crate::transfers::pipeline::processor::PlayerSummary;
use crate::transfers::pipeline::{TransferRequest, TransferRequestStatus};
use crate::transfers::scouting::judgement::ScoutView;
use crate::transfers::scouting::visit::LoanVisit;
use crate::transfers::squad::vacancies::Vacancies;
use crate::transfers::value::UpgradeMath;
use crate::transfers::view::club::{ArrivalObstacle, ArrivalRoom, ClubView};
use crate::transfers::view::player::PlayerView;
use crate::{Club, ClubLevelAnchor, Country, Player, PlayerSquadStatus, Team};
use chrono::{Days, NaiveDate};
use rustc_hash::FxHashSet;
use std::ops::Range;
use std::sync::OnceLock;

/// Football the borrowing coach can commit to over the offered term.
pub struct LoanPromise;
mod depth;
use depth::InternalOptions;
mod jobs;
pub use jobs::LoanJob;

impl PlacementRequest {
    pub(crate) fn fits(&self, position: PlayerPositionType) -> bool {
        // A central striker can be one of the two forwards in a 4-4-2.
        // The player's own role levels still have to cover that slot.
        self.duty.fits_shirt(self.position, position)
            || (self.position == PlayerPositionType::Striker && position.is_forward())
    }

    fn accepts(&self, position: PlayerPositionType, share: f32, home: f32) -> bool {
        self.fits(position) && share >= self.minimum && share > home
    }

    fn check(request: Option<Self>, terms: &PersonalTermsOffer) -> Option<()> {
        if let Some(request) = request {
            let role = terms.playing_time.as_ref()?;
            if let Some(job) = terms.loan_job {
                return (request.approved(job.duty, job.term)
                    && request.fits(role.position)
                    && role.share > terms.home_share.unwrap_or_default()
                    && terms.loan_end == Some(job.term.end)
                    && role.share <= job.forecast + f32::EPSILON
                    && terms.loan_min_appearances.is_some_and(|n| n > 0))
                .then_some(());
            }
            if !request.accepts(
                role.position,
                role.share,
                terms.home_share.unwrap_or_default(),
            ) {
                return None;
            }
        }
        Some(())
    }
}

impl LoanPromise {
    /// A direct offer can predate the parent's decision to require starts.
    /// Check the current requirement as well as the terms of the original offer.
    pub(crate) fn matches_parent(
        parent: &Club,
        borrower: u32,
        player: u32,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) -> bool {
        Self::parent_check(parent, borrower, player, terms, date).is_ok()
    }

    pub(crate) fn parent_check(
        parent: &Club,
        borrower: u32,
        player: u32,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) -> Result<(), LoanCondition> {
        use LoanCondition::*;
        let p = PlayerView::find_player_in_club(parent, player).ok_or(Control)?;
        let support = p.agreed_support(date);
        if terms.full_retention
            && (!parent.can_retain_salary(p)
                || terms.loan_job.is_none()
                    && terms.playing_time.as_ref().is_some_and(|role| {
                        !support.regular(role.share, terms.home_share.unwrap_or_default())
                    })
                || !terms
                    .loan_end
                    .is_some_and(|end| support.available(borrower, 0., end)))
            || terms.borrower_wage.is_some_and(|wage| {
                p.contract
                    .as_ref()
                    .is_none_or(|c| !support.permits(wage, c.salary))
            })
        {
            return Err(Support);
        }
        if let Some(job) = terms.loan_job {
            let request = terms.placement_request.ok_or(Consent)?;
            request.preference.ok_or(Consent)?;
            if p.plan()
                .and_then(|v| v.owner)
                .is_some_and(|id| id != parent.id)
                || p.mind.career.history.owner != 0 && p.mind.career.history.owner != parent.id
                || !p
                    .contract
                    .as_ref()
                    .is_some_and(|c| c.expiration > job.term.end)
                || terms
                    .arrival_assessment
                    .is_some_and(|c| c.id != player || c.registration != p.registration)
            {
                return Err(Control);
            }
            if p.placement_held(date)
                || p.held_for_loan(date)
                || parent.transfer_plan.keeps_in_the_side(p, date)
            {
                return Err(Cover);
            }
            if !p.needs_loan_minutes() && !Self::current_request(parent, p, terms, date) {
                return Err(Requirement);
            }
            let preference = p.mind.career.history.preference.ok_or(Consent)?;
            if date >= job.term.end {
                return Err(Expired);
            }
            PlacementRequest::check(Some(request), terms).ok_or(Requirement)?;
            // A renewed preference speaks from its own date. It cannot
            // lengthen the permission attached to this version.
            let live = request.continuing(parent.id, p, date).ok_or(Consent)?;
            let remaining = LoanTerm {
                // New preferences can still rule out the duty. The earlier
                // search deadline does not set a second registration date.
                start: job.term.start.max(preference.offered),
                end: job.term.end,
            };
            return live
                .approved(job.duty, remaining)
                .then_some(())
                .ok_or(Preference);
        }
        let current = PlacementRequest::of(parent, player).or(terms.placement_request);
        if let Some(request) = current {
            return PlacementRequest::check(Some(request), terms).ok_or(Requirement);
        }
        let seeking_starts = p.positions.is_goalkeeper()
            && p.needs_loan_minutes()
            && p.mind.career.objective.is_some_and(|aim| {
                aim.club == parent.id
                    && aim.chosen <= date
                    && date <= aim.review
                    && aim.accepts_placement()
            });
        if seeking_starts
            && !terms
                .playing_time
                .as_ref()
                .is_some_and(|role| role.share >= 0.50)
        {
            return Err(Requirement);
        }
        Ok(())
    }

    /// Lack of a run of eligible omissions does not cancel a specific
    /// request for the player's preferred role. A new alternative still
    /// needs evidence of a blockage, and a real job at home takes priority.
    fn current_request(
        parent: &Club,
        p: &Player,
        terms: &PersonalTermsOffer,
        day: NaiveDate,
    ) -> bool {
        let Some(request) = PlacementRequest::of(parent, p.id) else {
            return false;
        };
        let home = p.mind.career.history.home;
        let Some(job) = terms.loan_job else {
            return false;
        };
        let released = p.released_for_minutes(day);
        home.available
            && !home.internal
            && (released
                || home.settled
                    && !p.signing_protection_active(day)
                    && p.release_decision(parent.id, day).is_none())
            && !p.promised_at_home(parent.id)
            && !p.is_force_match_selection
            && !p.is_picked(day)
            && request.preference.is_some_and(|v| v.preferred == job.duty)
            && terms.playing_time.as_ref().is_some_and(|r| {
                request.fits(r.position)
                    && r.share > LoanFootballBoard::home(parent.teams.main(), p)
            })
    }

    /// Carry the parent's playing-time plan and the borrower's share of the existing contract.
    pub(crate) fn attach_parent_terms(
        offer: &mut TransferOffer,
        country: &Country,
        borrower: &Team,
        parent: &Club,
        player: &Player,
        candidate: ArrivalCandidate,
        date: NaiveDate,
    ) -> Option<()> {
        let support = player.loan_support(date);
        let request = PlacementRequest::of(parent, player.id);
        let home = LoanFootballBoard::home(parent.teams.main(), player);
        let salary = player.contract.as_ref().map_or(0, |c| c.salary);
        if request.is_some_and(|r| {
            r.preference.is_some() || support.offers_retention(borrower.reputation.world)
        }) {
            if !player.open_to_placement(date)
                || parent.transfer_plan.keeps_in_the_side(player, date)
            {
                return None;
            }
            let until = borrower
                .league_id
                .and_then(|id| country.league(id))
                .and_then(|l| l.settings.season_end_after(date, 0))
                .or_else(|| offer.loan_end())?;
            let mut terms = Self::plan(
                country,
                borrower.club_id,
                candidate.for_placement(request),
                true,
                until,
                date,
                request,
                home,
            )?;
            terms.home_share = Some(home);
            terms.placement_request = request;
            PlacementRequest::check(request, &terms)?;
            let end = terms.loan_end?;
            let fee = support.quote(borrower.club_id, offer.base_fee.amount, end);
            let terms = Self::fund_wage(
                country,
                borrower.club_id,
                player.id,
                salary,
                player.loan_subsidy(),
                support,
                fee,
                terms,
                date,
            )?;
            offer.base_fee.amount = fee;
            offer.loan_duration_months = Some(TransferOffer::remaining_loan_months(date, end));
            offer.personal_terms = Some(terms);
            return Some(());
        }
        let terms = offer
            .personal_terms
            .get_or_insert_with(PersonalTermsOffer::default);
        terms.home_share = Some(home);
        terms.placement_request = request;
        Self::quote(terms, borrower, salary, player.loan_subsidy(), support);
        Some(())
    }

    /// Discount future contingent payments and never value them above the gross cost.
    pub(crate) fn net_cost(fee: f64, wage: u32, days: u32, expected: u64) -> f64 {
        let gross = fee + f64::from(wage) * f64::from(days) / 365.0;
        gross * gross / (gross + expected as f64).max(1.0)
    }

    fn quote(
        terms: &mut PersonalTermsOffer,
        team: &Team,
        salary: u32,
        subsidy: f32,
        support: LoanSupport,
    ) {
        let (wage, fee) =
            support.split(salary, f32::from(team.reputation.world) / 10000.0, subsidy);
        terms.borrower_wage.get_or_insert(wage);
        terms.loan_match_fee.get_or_insert(fee);
    }

    pub(crate) fn domestic(
        country: &Country,
        buyer: u32,
        seller: u32,
        player_id: u32,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
    ) -> Option<PersonalTermsOffer> {
        Self::domestic_for(
            country,
            buyer,
            seller,
            player_id,
            development,
            until,
            date,
            None,
            None,
            None,
        )
    }

    pub(crate) fn domestic_for(
        country: &Country,
        buyer: u32,
        seller: u32,
        player_id: u32,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
        request: Option<u32>,
        prepared: Option<PlacementRequest>,
        report: Option<&LoanVisit>,
    ) -> Option<PersonalTermsOffer> {
        let parent = country.clubs.iter().find(|c| c.id == seller)?;
        let player = PlayerView::find_player_in_club(parent, player_id)?;
        if !player.open_to_placement(date) || parent.transfer_plan.keeps_in_the_side(player, date) {
            return None;
        }
        if development
            && player
                .contract
                .as_ref()
                .is_none_or(|c| c.expiration <= until + chrono::Duration::days(90))
        {
            return None;
        }
        // An invitation can be projected before the owner writes today's
        // renewed request to the listing. Ordinary scans read the listing.
        let placement = prepared.or_else(|| PlacementRequest::of(parent, player_id));
        let home = LoanFootballBoard::home(parent.teams.main(), player);
        let mut candidate = ArrivalCandidate::observed(player, date);
        candidate.access.parent_team = parent.teams.main().map(|t| t.id);
        let mut terms = Self::plan(
            country,
            buyer,
            candidate
                .for_loan_request(
                    country,
                    buyer,
                    date,
                    request,
                    AbilityEstimator::roles(player, date).as_ref(),
                    report,
                )?
                .for_placement(placement),
            development,
            until,
            date,
            placement,
            home,
        )?;
        terms.home_share = Some(home);
        terms.placement_request = placement;
        PlacementRequest::check(terms.placement_request, &terms)?;
        Self::fund_wage(
            country,
            buyer,
            player.id,
            player.contract.as_ref().map_or(0, |c| c.salary),
            player.loan_subsidy(),
            player.loan_support(date),
            country
                .transfer_market
                .public_listing(parent.id, player.id, TransferListingType::Loan)
                .map_or(0.0, |l| l.asking_price.amount),
            terms,
            date,
        )
    }

    pub(crate) fn foreign(
        country: &Country,
        buyer: u32,
        player: &PlayerSummary,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
        request: Option<u32>,
        report: Option<&LoanVisit>,
    ) -> Option<PersonalTermsOffer> {
        if development
            && i64::from(player.contract_months_remaining) * 30 <= (until - date).num_days() + 90
        {
            return None;
        }
        let candidate = ArrivalCandidate::from_market(player)
            .for_loan_request(
                country,
                buyer,
                date,
                request,
                player.public_roles.as_ref(),
                report,
            )?
            .for_placement(player.placement);
        let mut terms = Self::plan(
            country,
            buyer,
            candidate,
            development,
            until,
            date,
            player.placement,
            player.planned_share.unwrap_or_default(),
        )?;
        terms.home_share = player.planned_share;
        terms.placement_request = player.placement;
        PlacementRequest::check(terms.placement_request, &terms)?;
        Self::fund_wage(
            country,
            buyer,
            player.player_id,
            player.salary,
            player.parent_subsidy,
            player.loan_support,
            player
                .listed_loan_fee
                .unwrap_or(player.estimated_value * 0.1),
            terms,
            date,
        )
    }

    fn fund_wage(
        country: &Country,
        buyer: u32,
        player: u32,
        salary: u32,
        subsidy: f32,
        support: LoanSupport,
        fee: f64,
        mut terms: PersonalTermsOffer,
        date: NaiveDate,
    ) -> Option<PersonalTermsOffer> {
        let team = country.clubs.iter().find(|c| c.id == buyer)?.teams.main()?;
        Self::quote(&mut terms, team, salary, subsidy, support);
        let share = terms.borrower_wage?;
        let term = ArrivalTerm {
            start: date,
            end: terms.loan_end,
        };
        let fee = support.quote(buyer, fee, term.end?);
        if support.funded(buyer, team.reputation.world, fee, term.end?)
            || !ClubView::can_reserve_wage_during(country, buyer, player, share, term)
        {
            let role = terms.playing_time.as_ref()?;
            if !support.available(buyer, fee, term.end?)
                || !support.regular(role.share, terms.home_share.unwrap_or_default())
            {
                return None;
            }
            terms.borrower_wage = Some(0);
            terms.loan_match_fee = Some(0);
            terms.full_retention = true;
        }
        Some(terms)
    }

    fn whole_percent(share: f32) -> f32 {
        // Keep a second conversion of an exact cent from losing a point.
        (share * 100. + 0.00001).floor() / 100.
    }

    /// A forecast is a ceiling. For an ordinary development loan, commit
    /// the whole games behind it, keeping the duty and the advantage over
    /// staying home. Recheck that exact commitment at every later stage.
    fn ordinary_share(forecast: f32, fixtures: f32, development: bool, home: f32) -> f32 {
        let share = Self::whole_percent(forecast);
        if !development || fixtures < 1. || share < 0.25 {
            return share;
        }
        let games = (share * fixtures).floor();
        let promise = (games * 100. / fixtures).ceil() / 100.;
        let floor = [0.60, 0.50, 0.45, 0.25]
            .into_iter()
            .find(|&n| share >= n)
            .unwrap_or(share);
        if promise >= floor && promise > home {
            promise.min(share)
        } else {
            share
        }
    }

    /// An unsigned outfield offer can lose part of its original workload
    /// while the clubs negotiate. Reprice the minutes for the same shirt
    /// across the possible reply dates. No new assessment or salary terms.
    pub(crate) fn reconsider_minutes(
        country: &Country,
        buyer: u32,
        terms: &mut PersonalTermsOffer,
        date: NaiveDate,
        expiry: NaiveDate,
    ) -> Option<()> {
        let previous = terms.playing_time.as_ref()?;
        let home = terms.home_share?;
        let end = terms.loan_end?;
        let mut candidate = terms.arrival_assessment?;
        if !terms.development_loan
            || terms.loan_job.is_some()
            || terms
                .placement_request
                .is_some_and(|r| r.preference.is_some())
            || previous.position.is_goalkeeper()
        {
            return None;
        }
        candidate.roles.retain(|p| p == previous.position);
        let until = ArrivalProjection::offset(date, end);
        // A new club decision tomorrow, a one-to-three-day player reply,
        // then the medical. The original deadline and end date still apply.
        let last = ArrivalProjection::offset(date, expiry.min(end))
            .saturating_sub(1)
            .min(5);
        let mut share = previous.share;
        let mut fixtures = f32::INFINITY;
        let mut status = previous.status.clone();
        for start in 3..=last {
            let now = ArrivalProjection::project_loan(
                country,
                buyer,
                candidate,
                previous.status.clone(),
                start..until,
                date,
            )?;
            if now.role.position != previous.position {
                return None;
            }
            if now.role.share < share {
                share = now.role.share;
                status = now.role.status;
            }
            fixtures = fixtures.min(now.fixtures);
        }
        if share >= previous.share || !fixtures.is_finite() {
            return None;
        }
        let share = Self::ordinary_share(share, fixtures, true, home);
        let games = (share * fixtures).floor() as u16;
        if !LoanFootballBoard::useful(share, fixtures, true, home)
            || terms
                .placement_request
                .is_some_and(|r| !r.accepts(previous.position, share, home))
            || games > terms.loan_min_appearances?
        {
            return None;
        }
        let role = terms.playing_time.as_mut()?;
        role.share = share;
        role.status = status;
        terms.squad_status_promise = PromisedSquadStatus::of_status(&role.status);
        terms.loan_expected_fixtures = Some(fixtures.round().max(1.0) as u16);
        terms.loan_min_appearances = Some(games);
        Some(())
    }

    fn terms(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
        home: f32,
    ) -> Option<PersonalTermsOffer> {
        let brief = if development {
            PlayerSquadStatus::FirstTeamRegular
        } else {
            PlayerSquadStatus::FirstTeamSquadRotation
        };
        let days = u16::try_from((until - date).num_days())
            .ok()
            .filter(|days| *days > 0)?;
        let mut projection =
            ArrivalProjection::project_loan(country, buyer, candidate, brief, 0..days, date)?;
        projection.role.share = Self::ordinary_share(
            projection.role.share,
            projection.fixtures,
            development && !projection.role.position.is_goalkeeper(),
            home,
        );
        let appearances = (projection.fixtures * projection.role.share).floor() as u16;
        Some(PersonalTermsOffer {
            arrival_assessment: Some(candidate),
            development_loan: development,
            loan_end: Some(until),
            squad_status_promise: PromisedSquadStatus::of_status(&projection.role.status),
            playing_time: Some(projection.role),
            loan_min_appearances: (development && appearances > 0).then_some(appearances),
            loan_expected_fixtures: (development && appearances > 0)
                .then_some(projection.fixtures.round().max(1.0) as u16),
            ..PersonalTermsOffer::default()
        })
    }
}

impl ArrivalCandidate {
    /// Compare only shirts that would fulfil the actual football brief.
    fn for_placement(mut self, request: Option<PlacementRequest>) -> Self {
        if let Some(r) = request {
            self.roles.retain(|p| r.fits(p));
        }
        self
    }

    /// A short youth record can provide a level without the evidence
    /// needed for admission to a senior shirt. Do not lose the option of
    /// observing the player merely because that first grade now exists.
    /// For keepers the senior order can already use short competitive
    /// appearances. A youth or friendly debut alone cannot settle it.
    pub(crate) fn needs_observation(&self) -> bool {
        self.level == 0
            || self.access.developmental
                && !(self.access.first_team_minutes && self.position.is_goalkeeper())
                && self.evidence.is_some_and(|roles| {
                    (!self.access.first_team_minutes
                        || roles.iter().any(|r| r.development_share > 0.0))
                        && roles
                            .iter()
                            .filter_map(|r| r.for_shirt())
                            .all(|r| r.confidence < 0.20)
                })
    }

    /// Assess the actual job on the day of the approach. A scout can supply
    /// evidence for a shirt the public record does not yet cover.
    pub(crate) fn for_loan(
        self,
        club: &Club,
        date: NaiveDate,
        request: Option<&TransferRequest>,
        roles: Option<&PublicRoles>,
    ) -> Result<Self, LoanCheck> {
        let scout = ScoutView::for_brief(&club.transfer_plan, self.id, date, request);
        self.loan_reading(club, date, request, roles, scout, None)
    }

    fn loan_reading(
        mut self,
        club: &Club,
        date: NaiveDate,
        request: Option<&TransferRequest>,
        roles: Option<&PublicRoles>,
        scout: ScoutView,
        report: Option<&LoanVisit>,
    ) -> Result<Self, LoanCheck> {
        if let Some(r) = request {
            if !self.roles.can_play(r.position) {
                return Err(LoanCheck::NoRole);
            }
            self.roles.retain(|p| r.fits_shirt(p));
            if let Some(public) = roles {
                self.evidence = public
                    .iter()
                    .find(|(g, _)| *g == r.position.position_group())
                    .map(|(_, readings)| *readings);
                self.level = self
                    .evidence
                    .and_then(|readings| readings[r.duty.index()].for_shirt())
                    .map_or(0, |reading| reading.level.round() as u8);
            }
        }
        if let Some((level, _)) = scout.assessed {
            self.level = level;
            self.access.assessed = date;
            // A documented match report with a supported projection is
            // distinct from a single provisional drill observation.
            self.access.private = !scout.projection.is_some_and(|r| r.confidence >= 0.20);
        }
        if scout.assessed.is_none() && self.needs_observation() {
            let Some((provisional, observed, confirmed, duty)) = club
                .transfer_plan
                .loan_visits
                .iter()
                .chain(report)
                .filter(|v| v.player == self.id && v.fits(club, request))
                .find_map(|visit| {
                    visit
                        .reading(
                            club.id,
                            self.id,
                            self.registration,
                            self.position,
                            request,
                            date,
                        )
                        .map(|reading| (reading, visit.scheduled, visit.confirmed(), visit.duty))
                })
            else {
                return Err(LoanCheck::Unassessed);
            };
            self = self.witnessed(provisional.level.round() as u8, observed, confirmed, duty);
        }
        if self.level == 0 {
            return Err(LoanCheck::Unassessed);
        }
        if request.is_some_and(|r| self.level < r.min_ability.saturating_sub(5)) {
            return Err(LoanCheck::BelowBrief);
        }
        Ok(self)
    }

    fn witnessed(
        mut self,
        level: u8,
        date: NaiveDate,
        confirmed: bool,
        duty: TacticalDuty,
    ) -> Self {
        self.level = level;
        self.evidence = None;
        self.access.assessed = date;
        self.access.private = true;
        self.access.confirmed = confirmed;
        // The same drill applies to equivalent shirts in other formations.
        // Keep the player's familiarity and any narrower recruitment brief.
        self.roles
            .retain(|position| duty.fits_shirt(self.position, position));
        self
    }

    pub(crate) fn for_loan_request(
        self,
        country: &Country,
        buyer: u32,
        date: NaiveDate,
        request: Option<u32>,
        roles: Option<&PublicRoles>,
        report: Option<&LoanVisit>,
    ) -> Option<Self> {
        let club = country.club(buyer)?;
        let brief = match request {
            Some(id) => Some(
                club.transfer_plan
                    .transfer_requests
                    .iter()
                    .find(|r| r.id == id)?,
            ),
            None => None,
        };
        let scout = ScoutView::for_brief(&club.transfer_plan, self.id, date, brief);
        self.loan_reading(club, date, brief, roles, scout, report)
            .ok()
    }

    pub(crate) fn from_market(player: &PlayerSummary) -> Self {
        Self {
            access: player.loan_access,
            record: SelectionRecord {
                current: player.current_reputation,
                world: player.world_reputation,
                caps: player.international_apps,
            },
            id: player.player_id,
            registration: player.registration,
            position: player.position,
            roles: player.role_levels,
            evidence: player.public_roles.as_ref().and_then(|v| {
                v.iter()
                    .find(|(g, _)| *g == player.position_group)
                    .map(|(_, a)| *a)
            }),
            level: player.observable_level,
            age: player.age,
            nationality: player.nationality_country_id,
        }
    }
}

/// The squad and fixture list stay fixed during an invitation round, even
/// when a new offer changes the available money or playing time.
#[derive(Default)]
pub(crate) struct LoanOutlook {
    shirts: OnceLock<BorrowerShirts>,
    reservations: OnceLock<Vec<ShirtReservation>>,
    programme: OnceLock<LoanProgramme>,
    vacancies: OnceLock<Vacancies>,
    keeper_level: OnceLock<Option<u8>>,
    room: OnceLock<ArrivalRoom>,
    scout_files: OnceLock<FxHashSet<u32>>,
}

impl LoanOutlook {
    /// An offer reserves both money and playing time. The squad and
    /// calendar stay fixed until registrations are delivered.
    pub(crate) fn arrival_reserved(&mut self) {
        self.room.take();
        self.reservations.take();
    }
}

/// The borrowing coach's chart and existing commitments for this market pass.
pub(crate) struct LoanFootballBoard<'a> {
    country: &'a Country,
    club: &'a Club,
    team: &'a Team,
    term: ArrivalTerm,
    date: NaiveDate,
    climate: ShareClimate,
    local: LoanOutlook,
    reviewed: Option<&'a LoanOutlook>,
    days: u16,
    except_player: u32,
    coaching: f32,
}

impl<'a> LoanFootballBoard<'a> {
    pub(crate) fn new(
        country: &'a Country,
        club: &'a Club,
        team: &'a Team,
        date: NaiveDate,
        end: NaiveDate,
    ) -> Self {
        let climate = team.share_climate(date, Some(club.philosophy.development_lean()));
        let coach = team.staffs.head_coach();
        let coaching = f32::from(coach.staff_attributes.coaching.working_with_youngsters) / 20.0;
        let term = ArrivalTerm {
            start: date,
            end: Some(end),
        };
        Self {
            country,
            club,
            team,
            term,
            date,
            climate,
            local: LoanOutlook::default(),
            reviewed: None,
            days: (end - date).num_days().clamp(1, i64::from(u16::MAX)) as u16,
            except_player: 0,
            coaching,
        }
    }

    /// Recheck the remaining programme at personal terms, after any
    /// matches played since the first projection.
    pub(crate) fn playable(
        country: &Country,
        buyer: u32,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Option<u16> {
        if end <= start {
            return Some(0);
        }
        let club = country.club(buyer)?;
        let team = club.teams.main()?;
        let climate = team.share_climate(start, Some(club.philosophy.development_lean()));
        let programme = LoanProgramme::read(country, team, start, start, end);
        Some(programme.workload(start, end, &climate).round() as u16)
    }

    pub(crate) fn expected_cost(&self, fee: f64, pay: Contribution, share: f32) -> f64 {
        let receipts =
            (self.remaining_fixtures() * share).floor() as u64 * u64::from(pay.per_start);
        LoanPromise::net_cost(fee, pay.wage, u32::from(self.days), receipts)
    }

    pub(crate) fn prepare_outlook(self) -> LoanOutlook {
        self.shirts();
        self.remaining_fixtures();
        self.room();
        self.reservations();
        self.local
    }

    fn reservations(&self) -> &[ShirtReservation] {
        // A recheck excludes the player's own offer and may use a shorter
        // term. Only ordinary enquiries share the morning's commitments.
        let outlook = if self.except_player == 0 {
            self.reviewed.unwrap_or(&self.local)
        } else {
            &self.local
        };
        outlook.reservations.get_or_init(|| {
            ArrivalProjection::reservations(
                self.country,
                self.club.id,
                self.except_player,
                self.date,
                self.term,
            )
        })
    }

    fn room(&self) -> &ArrivalRoom {
        self.reviewed
            .unwrap_or(&self.local)
            .room
            .get_or_init(|| ArrivalRoom::read(self.country, self.club, 0, self.term).for_loan())
    }

    pub(crate) fn share_outlook(&mut self, reviewed: &'a LoanOutlook) {
        self.reviewed = Some(reviewed);
    }

    fn programme(&self) -> &LoanProgramme {
        self.reviewed
            .unwrap_or(&self.local)
            .programme
            .get_or_init(|| {
                LoanProgramme::read(
                    self.country,
                    self.team,
                    self.date,
                    self.term.start,
                    self.term.end.unwrap(),
                )
            })
    }

    fn remaining_fixtures(&self) -> f32 {
        self.programme()
            .workload(self.term.start, self.term.end.unwrap(), &self.climate)
    }

    fn shirts(&self) -> &BorrowerShirts {
        self.reviewed.unwrap_or(&self.local).shirts.get_or_init(|| {
            let squad: Vec<_> = self.team.players.iter().collect();
            let chart = SquadDepthChart::for_observer(
                &squad,
                &self.team.tactics(),
                self.team.staffs.keeper_plan(),
                Some(&self.team.staffs.head_coach().coach_memory),
                self.climate.side,
                self.date,
                FootballObserver::Staff {
                    profile: &CoachProfile::from_staff(self.team.staffs.head_coach()),
                    club: Some(self.team.club_id),
                    team: Some(self.team.id),
                },
            );
            BorrowerShirts::read(self.team, &chart, &self.climate, self.date, None, true)
        })
    }

    pub(crate) fn home(parent: Option<&Team>, player: &Player) -> f32 {
        let Some(team) = parent else {
            return player.happiness.starter_ratio;
        };
        team.staffs
            .head_coach()
            .squad_plan
            .entry(player.id)
            .map_or_else(
                || {
                    if team.players.contains(player.id)
                        && player.happiness.appearances_tracked >= MindSituation::TRACKED_APPS
                    {
                        player.happiness.starter_ratio
                    } else {
                        0.0
                    }
                },
                |entry| entry.share,
            )
    }

    /// Cover must be useful during this term. A development placement
    /// should improve on home and reach at least the backup share.
    fn useful(share: f32, fixtures: f32, development: bool, home: f32) -> bool {
        share * fixtures >= 1.0
            && if development {
                share >= 0.25 && share > home
            } else {
                share >= 0.10
            }
    }

    pub(crate) fn quote(&self, support: LoanSupport, fee: f64) -> f64 {
        self.term
            .end
            .map_or(fee, |end| support.quote(self.club.id, fee, end))
    }

    pub(crate) fn funded(&self, support: LoanSupport, asking: f64) -> bool {
        self.term.end.is_some_and(|end| {
            support.funded(
                self.club.id,
                self.team.reputation.world,
                self.quote(support, asking),
                end,
            )
        })
    }

    pub(crate) fn funding(
        &self,
        look: LoanLook,
        passport: u32,
        fee: f64,
        salary: u32,
        subsidy: f32,
        support: LoanSupport,
    ) -> Option<Contribution> {
        let end = self.term.end?;
        let fee = support.quote(self.club.id, fee, end);
        if end <= self.date {
            look.record(LoanCheck::ExpiredTerm);
            return None;
        }
        let room = self.room();
        let (wage, per_start) = support.split(
            salary,
            f32::from(self.team.reputation.world) / 10000.0,
            subsidy,
        );
        if support.funded(self.club.id, self.team.reputation.world, fee, end)
            && room.admits(passport, 0., 0)
        {
            return Some(Contribution {
                wage: 0,
                per_start: 0,
                parent: Some(support),
            });
        }
        let obstacle = room.obstacle(passport, fee, wage);
        look.record(match obstacle {
            Some(ArrivalObstacle::Squad) => LoanCheck::FullSquad,
            Some(ArrivalObstacle::Foreign) => LoanCheck::ForeignLimit,
            Some(ArrivalObstacle::Fee) => LoanCheck::FeeBudget,
            Some(ArrivalObstacle::Wage)
                if support.available(self.club.id, fee, end) && room.admits(passport, 0., 0) =>
            {
                return Some(Contribution {
                    wage: 0,
                    per_start: 0,
                    parent: Some(support),
                });
            }
            Some(ArrivalObstacle::Wage) => LoanCheck::WageBudget,
            None => {
                return Some(Contribution {
                    wage,
                    per_start,
                    parent: None,
                });
            }
        });
        None
    }

    pub(crate) fn review(
        &self,
        candidate: ArrivalCandidate,
        request: Option<&TransferRequest>,
        roles: Option<&PublicRoles>,
        report: Option<&LoanVisit>,
    ) -> Result<ArrivalCandidate, LoanCheck> {
        let plan = &self.club.transfer_plan;
        let files = self
            .reviewed
            .unwrap_or(&self.local)
            .scout_files
            .get_or_init(|| ScoutView::files(plan));
        let scout = if files.contains(&candidate.id) {
            ScoutView::for_brief(plan, candidate.id, self.date, request)
        } else {
            ScoutView::default()
        };
        // Visits can be displaced or added during the round, so still
        // consult the live appointments even for an unknown player.
        candidate.loan_reading(self.club, self.date, request, roles, scout, report)
    }

    pub(crate) fn assess(
        &self,
        candidate: ArrivalCandidate,
        request: Option<&TransferRequest>,
        roles: Option<&PublicRoles>,
        look: LoanLook,
    ) -> Option<ArrivalCandidate> {
        self.review(candidate, request, roles, None)
            .map_err(|why| look.record(why))
            .ok()
    }

    #[cfg(feature = "career-census")]
    fn trace_projection(&self, candidate: ArrivalCandidate, phase: &str, share: Option<f32>) {
        if !LoanLook::tracked(candidate.id) {
            return;
        }
        let group = candidate.position.position_group();
        let best = self
            .team
            .players
            .iter()
            .filter(|p| p.position().position_group() == group && !p.player_attributes.is_injured)
            .map(|p| AbilityEstimator::level_on(p, self.date))
            .max();
        let keeper = self.team.staffs.keeper_plan().and_then(|r| r.number_one());
        let access = candidate.access;
        LoanLook::detail(format_args!(
            "projection {} {} {} {phase} {:?} {} {:?} {:?} {} {} {} {} {share:?}",
            self.date,
            candidate.id,
            self.club.id,
            candidate.position,
            candidate.level,
            best,
            keeper,
            self.programme().dates.len(),
            self.programme().undated,
            access.private,
            access.developmental
        ));
    }

    /// Ask whether a regular of our own standard could take this shirt.
    /// This hypothetical player never becomes an assessment or an offer.
    pub(crate) fn vacancy(
        &self,
        mut candidate: ArrivalCandidate,
        job: PlacementRequest,
        home: f32,
        visit: Option<&LoanVisit>,
    ) -> Option<u8> {
        if let Some(share) = self.possible_deputy(job, home) {
            return Some(share);
        }
        candidate.level = ClubLevelAnchor::for_reputation(self.team.reputation.overall_score())
            .starter_level(job.position.position_group());
        if (job.position.is_goalkeeper() || job.preference.is_some_and(|p| p.short_cover))
            && let Some(priority) = self.contestable(job, candidate.level, home)
        {
            #[cfg(feature = "career-census")]
            self.trace_projection(candidate, "contest", Some(f32::from(priority) / 100.));
            return Some(priority);
        }
        candidate.evidence = None;
        candidate.roles.retain(|p| job.fits(p));
        if !job.position.is_goalkeeper()
            && self.funded(job.support, 0.)
            && let Some(v) = visit
            && let Some(report) = v.reading(
                self.club.id,
                candidate.id,
                candidate.registration,
                candidate.position,
                None,
                self.date,
            )
        {
            // A good report can justify a visit even if a league-average
            // newcomer would be behind the incumbent.
            candidate.level = candidate.level.max(report.level.round() as u8);
        }
        let role = self.shirts().project(
            candidate,
            PlayerSquadStatus::FirstTeamRegular,
            0..self.days,
            self.reservations(),
            Some(self.programme()),
            self.team.staffs.keeper_plan(),
        );
        #[cfg(feature = "career-census")]
        self.trace_projection(candidate, "vacancy", role.as_ref().map(|r| r.share));
        if let Some(role) = role
            && job.accepts(role.position, role.share, home)
            && self.remaining_fixtures() * role.share >= 1.0
        {
            return Some((100.0 * role.share).floor() as u8);
        }
        if visit.is_some_and(LoanVisit::keep_without_vacancy) {
            return None;
        }
        self.scout_for_depth(candidate, job, home)
    }

    /// Ask the scout to return only if the limited horizon of a single
    /// training visit is what prevents a viable job. Neither projection
    /// supplies evidence or reserves any minutes.
    pub(crate) fn needs_confirmation(
        &self,
        candidate: ArrivalCandidate,
        level: u8,
        job: PlacementRequest,
        home: f32,
    ) -> bool {
        let supported_games = |confirmed| {
            let player = candidate.witnessed(level, self.date, confirmed, job.duty);
            if job.preference.is_some() {
                return self.work(player, job, home)?.loan_min_appearances;
            }
            let role = self.development_role(player, PlayerSquadStatus::FirstTeamRegular)?;
            let fixtures = self.remaining_fixtures();
            let share = LoanPromise::whole_percent(role.share);
            (Self::useful(share, fixtures, true, home) && job.accepts(role.position, share, home))
                .then_some((share * fixtures).floor() as u16)
        };
        // A single drill can appear sufficient today and lose a whole
        // match during negotiations. Corroborate it if doing so would
        // support more actual games, even when it clears today's minimum.
        supported_games(true) > supported_games(false)
    }

    fn development_role(
        &self,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
    ) -> Option<BorrowerPlayingTime> {
        if candidate.position.is_goalkeeper() {
            self.starting_keeper(candidate, brief, 0)
        } else {
            self.shirts().project(
                candidate,
                brief,
                0..self.days,
                self.reservations(),
                Some(self.programme()),
                None,
            )
        }
    }

    pub(crate) fn opportunity(
        &self,
        candidate: ArrivalCandidate,
        development: bool,
        home: f32,
        placement: Option<PlacementRequest>,
        look: LoanLook,
    ) -> Option<PlacementMinutes> {
        if let Some(r) = placement.filter(|r| r.preference.is_some()) {
            let proposed = self.work(candidate, r, home);
            #[cfg(feature = "career-census")]
            self.trace_projection(
                candidate,
                "job",
                proposed
                    .as_ref()
                    .and_then(|t| t.loan_job.map(|j| j.forecast)),
            );
            let Some(terms) = proposed else {
                look.record(LoanCheck::InsufficientMinutes);
                return None;
            };
            look.record(LoanCheck::ProjectedRole);
            return Some(PlacementMinutes {
                job: terms.loan_job,
                away: terms.playing_time?.share,
                borrower: self.club.id,
                home,
                coaching: self.coaching,
            });
        }
        let brief = if development {
            PlayerSquadStatus::FirstTeamRegular
        } else {
            PlayerSquadStatus::FirstTeamSquadRotation
        };
        let candidate = candidate.for_placement(placement);
        let role = self.development_role(candidate, brief);
        #[cfg(feature = "career-census")]
        self.trace_projection(candidate, "assessment", role.as_ref().map(|r| r.share));
        let Some(role) = role else {
            look.record(LoanCheck::NoRole);
            return None;
        };
        look.record(LoanCheck::ProjectedRole);
        let away = LoanPromise::ordinary_share(
            role.share,
            self.remaining_fixtures(),
            development && !role.position.is_goalkeeper(),
            home,
        );
        if !Self::useful(away, self.remaining_fixtures(), development, home)
            || placement.is_some_and(|r| !r.accepts(role.position, away, home))
        {
            look.record(LoanCheck::InsufficientMinutes);
            return None;
        }
        Some(PlacementMinutes {
            job: None,
            away,
            borrower: self.club.id,
            home,
            coaching: self.coaching,
        })
    }
}

/// The prospective recruit's place in the buying coach's plan.
pub(crate) struct ArrivalProjection {
    role: BorrowerPlayingTime,
    fixtures: f32,
}

impl ArrivalProjection {
    pub(crate) fn booked_shirts(
        country: &Country,
        buyer: u32,
        except: u32,
        position: PlayerPositionType,
        date: NaiveDate,
        term: ArrivalTerm,
    ) -> usize {
        Self::reservations(country, buyer, except, date, term)
            .iter()
            .filter(|s| s.role.position == position)
            .count()
    }

    pub(crate) fn has_role(
        country: &Country,
        buyer: u32,
        mut candidate: ArrivalCandidate,
        request: &TransferRequest,
        date: NaiveDate,
    ) -> bool {
        candidate.roles.retain(|p| request.fits_shirt(p));
        let start = request.handover.map_or(0, |h| Self::offset(date, h.due));
        Self::read_during(
            country,
            buyer,
            candidate,
            request.promised_status.clone(),
            start..start.saturating_add(365),
            date,
        )
        .is_some_and(|p| {
            request.fits_shirt(p.role.position)
                && p.role.share > 0.0
                && (request.handover.is_some()
                    || request.reason == TransferNeedReason::DevelopmentSigning
                    || country.club(buyer).is_some_and(|club| {
                        InternalOptions::needed(
                            country,
                            club,
                            candidate,
                            p.role.position,
                            date,
                            ArrivalTerm {
                                start: date,
                                end: None,
                            },
                        )
                    }))
        })
    }

    pub(crate) fn remaining_role(
        country: &Country,
        club: u32,
        player: &Player,
        date: NaiveDate,
        end: NaiveDate,
    ) -> Option<BorrowerPlayingTime> {
        let days = Self::offset(date, end);
        if days == 0 {
            return None;
        }
        Self::read_during(
            country,
            club,
            ArrivalCandidate::observed(player, date),
            PlayerSquadStatus::FirstTeamRegular,
            0..days,
            date,
        )
        .map(|p| p.role)
    }

    pub(crate) fn home_share(
        country: &Country,
        buyer: u32,
        player: &Player,
        date: NaiveDate,
    ) -> f32 {
        Self::home_minutes(
            country,
            buyer,
            ArrivalCandidate::observed(player, date),
            date,
            None,
        )
    }

    pub(crate) fn offer_requested_team(
        country: &Country,
        offer: &mut TransferOffer,
        request: Option<u32>,
    ) {
        let Some(request) = request else { return };
        let team = country
            .clubs
            .iter()
            .find(|c| c.id == offer.offering_club_id)
            .and_then(|club| ClubView::requested_team(club, Some(request)));
        if let Some(team) = team {
            let terms = offer.personal_terms.get_or_insert_with(Default::default);
            terms.youth_team = Some(team);
            terms.squad_status_promise = Some(PromisedSquadStatus::HotProspectForTheFuture);
        }
    }

    pub(crate) fn home_minutes(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        date: NaiveDate,
        incumbents: Option<&ProjectionSquad>,
    ) -> f32 {
        let Some(club) = country.club(buyer) else {
            return 0.0;
        };
        Self::project_assessed(
            country,
            buyer,
            Self::assessed_candidate(club, candidate, date),
            PlayerSquadStatus::FirstTeamRegular,
            0..365,
            date,
            false,
            incumbents,
        )
        .map_or(0.0, |p| p.role.share)
    }

    pub(crate) fn free_mandate(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        reason: &str,
        request: Option<u32>,
        date: NaiveDate,
    ) -> Option<SigningMandate> {
        let club = country.clubs.iter().find(|c| c.id == buyer)?;
        let purpose = if let Some(request) = request.and_then(|id| {
            club.transfer_plan
                .transfer_requests
                .iter()
                .find(|r| r.id == id)
        }) {
            MandatePurpose::from_request(request, None, date)
        } else if reason == TransferNeedReason::DevelopmentSigning.as_signing_reason_key() {
            MandatePurpose::Prospect
        } else {
            return None;
        };
        Some(
            SigningMandate::new(
                purpose,
                candidate.position.position_group(),
                candidate.age,
                date,
                club.board.mandate_author(),
            )
            .for_owner(&club.philosophy),
        )
    }

    pub(crate) fn supports_prospect(
        country: &Country,
        candidate: ArrivalCandidate,
        offer: &TransferOffer,
        mandate: &SigningMandate,
        date: NaiveDate,
    ) -> bool {
        Self::project_prospect(country, candidate, offer, *mandate, date).is_some()
    }

    fn prospect_reading(
        club: &Club,
        candidate: ArrivalCandidate,
        date: NaiveDate,
    ) -> (u8, u8, f32, f64) {
        let scout = ScoutView::for_player(&club.transfer_plan, candidate.id, date);
        let (level, ceiling) = scout.assessed.unwrap_or((candidate.level, candidate.level));
        (
            level,
            ceiling,
            scout
                .projection
                .map_or_else(|| scout.confidence.unwrap_or(0.35), |r| r.confidence),
            scout.estimated_value,
        )
    }

    /// On arrival, the coach and recruitment department can compare the football on offer.
    /// A ceiling materially below the player's observed level can rebut the original plan.
    pub(crate) fn development_loan_level(
        club: &Club,
        player: &Player,
        date: NaiveDate,
    ) -> Option<u8> {
        let observed = AbilityEstimator::level_on(player, date);
        let coach = PotentialEstimator::estimate_for_staff(
            player,
            club.teams.main()?.staffs.head_coach(),
            &EstimationContext::default(),
            date,
        );
        let scout = ScoutView::for_player(&club.transfer_plan, player.id, date);
        let (level, ceiling) = scout
            .assessed
            .unwrap_or((observed, coach.estimated_potential));
        let confidence = scout.projection.map_or_else(
            || scout.confidence.unwrap_or(coach.confidence),
            |r| r.confidence,
        );
        // Current ability and projected ceiling are both reported to the nearest whole point.
        let margin = PotentialEstimate::assessment_margin(coach.uncertainty, confidence).max(1.0);
        let upper = f32::from(ceiling) + margin + PotentialEstimator::recent_growth(player, date);
        (upper >= f32::from(observed)).then_some(level)
    }

    fn succession_at(
        club: &Club,
        candidate: ArrivalCandidate,
        date: NaiveDate,
    ) -> (Option<u32>, f32) {
        let slot = club
            .transfer_plan
            .brief
            .as_ref()
            .and_then(|b| b.slot_for(candidate.position));
        let successor = slot.and_then(|s| s.incumbent).filter(|i| {
            club.teams
                .main()
                .and_then(|t| t.players.find(i.player_id))
                .is_some_and(|p| {
                    i.age >= 30
                        || p.contract
                            .as_ref()
                            .is_some_and(|c| (c.expiration - date).num_days() < 730)
                })
        });
        let required = slot.map_or_else(
            || UpgradeMath::incumbent_level(club, candidate.position, None, date),
            |s| f32::from(s.incumbent_level),
        );
        (successor.map(|i| i.player_id), required)
    }

    fn development_delivery(
        club: &Club,
        destination: Option<ProspectDestination>,
        date: NaiveDate,
    ) -> f32 {
        let recent = club.board.mandate_ledger.rows().iter().filter(|row| {
            matches!(
                row.purpose,
                MandatePurpose::Prospect | MandatePurpose::Heir { .. }
            ) && (0..=730).contains(&(date - row.closed).num_days())
        });
        let mut outcomes = 2.0;
        let mut total = 2.0;
        for row in recent {
            if row.minutes_promised > 0.0 {
                total += 1.0;
                outcomes += (row.minutes_delivered / row.minutes_promised).clamp(0.0, 1.0);
            }
        }
        let placement = destination
            .and_then(|d| {
                club.loan_placements
                    .entries()
                    .iter()
                    .find(|e| e.country_id == d.country)
            })
            .filter(|e| e.signings >= 2 && (0..=730).contains(&(date - e.last_signing).num_days()))
            .map_or(1.0, |e| 0.5 + e.outcomes.clamp(0.0, 0.5));
        (outcomes / total) * placement
    }

    fn resale_receipts(
        country: &Country,
        owner: u32,
        candidate: ArrivalCandidate,
        offer: &TransferOffer,
        years: u8,
        level: u8,
        confidence: f32,
        market_value: f64,
        growth: f64,
    ) -> f64 {
        let proceeds_share = offer
            .clauses
            .iter()
            .filter_map(|c| {
                if let TransferClause::SellOnClause(pct) = c {
                    Some(f64::from(*pct))
                } else {
                    None
                }
            })
            .sum::<f64>()
            .clamp(0.0, 1.0);
        let demand = country.transfer_market.negotiations.values().any(|n| {
            n.player_id == candidate.id && n.buying_club_id != owner && n.status.is_active()
        }) || country.clubs.iter().any(|other| {
            other.id != owner
                && other.transfer_plan.transfer_requests.iter().any(|r| {
                    !matches!(
                        r.status,
                        TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
                    ) && r.position.position_group() == candidate.position.position_group()
                        && r.budget_allocation >= market_value
                        && f64::from(r.min_ability) <= f64::from(level) + growth
                })
        });
        if demand && years >= 2 {
            market_value
                * (1.0 + growth / f64::from(level.max(1))).powi(3)
                * (0.65 + 0.25 * f64::from(confidence))
                * (1.0 - proceeds_share)
        } else {
            0.0
        }
    }

    fn project_cost(offer: &TransferOffer, mandate: &SigningMandate) -> (f64, f64) {
        let fee = offer.base_fee.amount;
        let terms = offer.personal_terms.as_ref();
        let agent = terms
            .and_then(|t| t.agent_fee)
            .map_or_else(|| UpgradeMath::agent_fee(fee), f64::from);
        let bonus = terms.and_then(|t| t.signing_bonus).map_or(0.0, f64::from);

        let wage = offer
            .resolved_annual_wage()
            .map(f64::from)
            .unwrap_or(mandate.approved_wage);
        (fee + agent + bonus, wage)
    }

    fn prospect_objective(
        service: bool,
        resale: bool,
        successor: Option<u32>,
        expected_receipts: f64,
        expected_cost: f64,
        club: &Club,
        home_share: f32,
    ) -> Option<ProspectObjective> {
        let objective = match (service, resale) {
            (false, false) => return None,
            (true, false) => ProspectObjective::FirstTeam,
            (false, true) => ProspectObjective::Resale,
            (true, true)
                if successor.is_none()
                    && expected_receipts
                        > expected_cost
                            * (2.1 - f64::from(club.philosophy.development_lean()) * 0.7
                                + f64::from(home_share)) =>
            {
                ProspectObjective::Resale
            }
            _ => ProspectObjective::FirstTeam,
        };
        Some(objective)
    }

    pub(crate) fn project_prospect(
        country: &Country,
        candidate: ArrivalCandidate,
        offer: &TransferOffer,
        mut mandate: SigningMandate,
        date: NaiveDate,
    ) -> Option<SigningMandate> {
        let club = country
            .clubs
            .iter()
            .find(|c| c.id == offer.offering_club_id)?;
        if mandate.purpose != MandatePurpose::Prospect {
            return Some(mandate);
        }
        let capacity = DevelopmentCapacity::in_country(club, country, Some(candidate.id), date);
        let (level, ceiling, confidence, market_value) =
            Self::prospect_reading(club, candidate, date);
        let fee = offer.base_fee.amount;
        let (acquisition, wage) = Self::project_cost(offer, &mandate);
        let group = candidate.position.position_group();
        let room = capacity.acquisition_room(
            group,
            candidate.age,
            level,
            candidate.nationality,
            confidence,
            wage,
            market_value.max(fee),
        )?;
        if acquisition > room {
            return None;
        }
        let destinations = capacity.likely_destinations(
            group,
            level,
            candidate.nationality,
            wage.ceil() as u32,
            market_value.max(fee),
            &[],
        );
        let (successor, required) = Self::succession_at(club, candidate, date);
        let delivery = Self::development_delivery(club, destinations[0], date);
        let confidence = confidence * delivery;
        let growth = f64::from(ceiling.saturating_sub(level)) * f64::from(confidence);
        let expected_level = f64::from(level) + growth;
        let home_share = Self::home_minutes(country, club.id, candidate, date, None);
        let youth = offer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.youth_team)
            .or_else(|| mandate.prospect_appraisal.and_then(|a| a.youth_team));
        if let Some(team) = youth
            && (ceiling <= level || !capacity.youth.offers(team, group, candidate.age))
        {
            return None;
        }
        let development_football = destinations[0].is_some() || youth.is_some();
        let service = home_share >= 0.30
            || successor.is_some() && expected_level + 8.0 >= f64::from(required)
            || expected_level >= f64::from(required) && development_football;
        let years = offer
            .resolved_contract_years()
            .unwrap_or(mandate.amortisation_years)
            .max(1);
        let review_years = years.min(mandate.minutes.review_horizon()).max(1);
        let expected_cost = acquisition + wage * f64::from(review_years);
        let expected_receipts = Self::resale_receipts(
            country,
            club.id,
            candidate,
            offer,
            years,
            level,
            confidence,
            market_value,
            growth,
        ) * club.finance.development.resale_confidence(group, date);
        let resale =
            expected_receipts > expected_cost && (home_share >= 0.30 || development_football);
        let objective = Self::prospect_objective(
            service,
            resale,
            successor,
            expected_receipts,
            expected_cost,
            club,
            home_share,
        )?;
        if mandate.prospect_appraisal.is_none() {
            mandate.prospect_objective = Some(objective);
            mandate.prospect_appraisal = Some(ProspectAppraisal {
                youth_team: youth,
                incumbent: successor,
                home_share,
                confidence,
                expected_receipts,
                expected_cost,
                destinations,
                review_on: date + chrono::Duration::days(90),
            });
        }
        Some(mandate)
    }

    /// Reserve the expected shirt for a purchase or free signing, or record the actual
    /// playing-time offer for a loan. Run in the writer, after earlier offers are visible.
    pub(crate) fn prepare(
        country: &Country,
        candidate: ArrivalCandidate,
        offer: &mut TransferOffer,
        is_loan: bool,
        foreign: bool,
        date: NaiveDate,
    ) -> bool {
        let term = ArrivalTerm::offer(offer, is_loan, date);
        Self::prepare_during(country, candidate, offer, is_loan, foreign, date, term)
    }

    fn arrival_cost(offer: &TransferOffer, is_loan: bool, foreign: bool) -> (f64, u32) {
        let fee = TransferClause::upfront_after_installments(
            offer.base_fee.amount,
            is_loan || foreign,
            &offer.clauses,
        );
        let wage = if is_loan {
            offer
                .personal_terms
                .as_ref()
                .and_then(|terms| terms.borrower_wage)
        } else {
            offer.resolved_annual_wage()
        };
        (fee, wage.unwrap_or(0))
    }

    fn incoming_brief(offer: &TransferOffer) -> PlayerSquadStatus {
        offer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.squad_status_promise)
            .map_or(PlayerSquadStatus::MainBackupPlayer, |role| {
                role.as_squad_status()
            })
    }

    fn can_receive(
        country: &Country,
        club: &Club,
        candidate: ArrivalCandidate,
        offer: &TransferOffer,
        is_loan: bool,
        foreign: bool,
        term: ArrivalTerm,
    ) -> bool {
        let (fee, wage) = Self::arrival_cost(offer, is_loan, foreign);
        let room = ArrivalRoom::for_team(country, club, candidate.id, term, offer.youth_team());
        if is_loan {
            offer.honours_retention() && room.for_loan().admits(candidate.nationality, fee, wage)
        } else {
            room.admits(candidate.nationality, fee, wage)
        }
    }

    pub(crate) fn prepare_during(
        country: &Country,
        candidate: ArrivalCandidate,
        offer: &mut TransferOffer,
        is_loan: bool,
        foreign: bool,
        date: NaiveDate,
        term: ArrivalTerm,
    ) -> bool {
        let buyer = offer.offering_club_id;
        let Some(club) = country.clubs.iter().find(|club| club.id == buyer) else {
            return false;
        };
        if !Self::can_receive(country, club, candidate, offer, is_loan, foreign, term) {
            return false;
        }
        Self::project_admitted(country, club, candidate, offer, is_loan, date, term, None)
    }

    /// Resolve a job after the caller has checked its exact registration term,
    /// wages and costs. The pool pass reuses the room for comparable bids.
    pub(crate) fn project_admitted(
        country: &Country,
        club: &Club,
        candidate: ArrivalCandidate,
        offer: &mut TransferOffer,
        is_loan: bool,
        date: NaiveDate,
        term: ArrivalTerm,
        incumbents: Option<&ProjectionSquad>,
    ) -> bool {
        let buyer = club.id;
        if is_loan
            && let Some(terms) = offer
                .personal_terms
                .as_ref()
                .filter(|t| t.loan_job.is_some())
        {
            return terms
                .arrival_assessment
                .is_some_and(|p| p.id == candidate.id)
                && LoanPromise::honours(country, buyer, terms, date, term.start).is_ok();
        }
        if let Some(terms) = offer.personal_terms.as_mut()
            && let Some(team) = terms.youth_team
        {
            if is_loan || !Self::youth_place(Some(country), club, team, candidate, date, term.start)
            {
                return false;
            }
            terms.squad_status_promise = Some(PromisedSquadStatus::HotProspectForTheFuture);
            terms.arrival_assessment = Some(candidate);
            terms.playing_time = None;
            terms.bridge = None;
            return true;
        }
        let brief = Self::incoming_brief(offer);
        let until = offer.loan_end();
        let from = Self::offset(date, term.start);
        let duration = if is_loan {
            until.map_or(365, |end| Self::offset(term.start, end))
        } else {
            365
        };
        if duration == 0 {
            return false;
        }
        let days = from..from.saturating_add(duration);
        let promised = offer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.squad_status_promise);
        let candidate = candidate.for_placement(
            offer
                .personal_terms
                .as_ref()
                .and_then(|t| t.placement_request),
        );
        let projection = if is_loan {
            Self::project_loan(country, buyer, candidate, brief, days, date)
        } else {
            let assessed = Self::assessed_candidate(club, candidate, date);
            Self::project_assessed(
                country, buyer, assessed, brief, days, date, false, incumbents,
            )
        };
        let position = projection
            .as_ref()
            .map_or(candidate.position, |r| r.role.position);
        let funded = is_loan
            && offer.personal_terms.as_ref().is_some_and(|t| {
                t.full_retention && t.borrower_wage == Some(0) && t.loan_match_fee == Some(0)
            });
        if !funded
            && !offer
                .personal_terms
                .as_ref()
                .is_some_and(|t| t.loan_back.is_some() || t.possible_placement.is_some())
            && !InternalOptions::needed(country, club, candidate, position, date, term)
        {
            return false;
        }
        let Some(mut projection) = projection else {
            return !is_loan
                && promised.is_none_or(|role| {
                    matches!(role, PromisedSquadStatus::HotProspectForTheFuture)
                });
        };
        if is_loan && !projection.confirm_loan(offer) {
            return false;
        }
        projection.attach_role(country, club, candidate, offer, is_loan, date, term)
    }

    fn attach_role(
        self,
        country: &Country,
        club: &Club,
        candidate: ArrivalCandidate,
        offer: &mut TransferOffer,
        is_loan: bool,
        date: NaiveDate,
        term: ArrivalTerm,
    ) -> bool {
        let starter = matches!(
            self.role.status,
            PlayerSquadStatus::FirstTeamRegular | PlayerSquadStatus::KeyPlayer
        );
        let bridge = starter
            .then(|| PlannedShirt::for_shirt(country, club, self.role.position, date))
            .flatten();
        if let Some(job) = bridge
            && (job.available <= term.start
                || term
                    .end
                    .is_none_or(|end| end > job.available + chrono::Duration::days(60)))
        {
            return false;
        }
        let until = offer.loan_end();
        let terms = offer
            .personal_terms
            .get_or_insert_with(PersonalTermsOffer::default);
        terms.bridge = bridge;
        terms.arrival_assessment = Some(candidate);
        if is_loan {
            terms.loan_end = until;
        }
        if is_loan || terms.squad_status_promise.is_some() {
            terms.squad_status_promise = PromisedSquadStatus::of_status(&self.role.status);
        }
        terms.playing_time = Some(self.role);
        true
    }

    fn confirm_loan(&mut self, offer: &TransferOffer) -> bool {
        let terms = offer.personal_terms.as_ref();
        if let Some(original) = terms.and_then(|t| t.playing_time.as_ref()) {
            if self.role.position != original.position
                || self.role.share + f32::EPSILON < original.share
                || self.fixtures
                    < f32::from(
                        terms
                            .and_then(|t| t.loan_min_appearances)
                            .unwrap_or_default(),
                    )
            {
                return false;
            }
            // Extra room at revalidation doesn't increase a signed obligation.
            self.role = original.clone();
        }
        let home = terms.and_then(|t| t.home_share).unwrap_or_default();
        if terms
            .and_then(|t| t.placement_request)
            .is_some_and(|r| !r.accepts(self.role.position, self.role.share, home))
        {
            return false;
        }
        LoanFootballBoard::useful(
            self.role.share,
            self.fixtures,
            terms.is_some_and(|t| t.development_loan),
            home,
        )
    }

    fn offset(date: NaiveDate, on: NaiveDate) -> u16 {
        (on - date).num_days().clamp(0, i64::from(u16::MAX)) as u16
    }

    fn reservations(
        country: &Country,
        buyer: u32,
        except: u32,
        date: NaiveDate,
        term: ArrivalTerm,
    ) -> Vec<ShirtReservation> {
        let market = &country.transfer_market;
        let bids = market.incoming_for(buyer, except).filter_map(|talk| {
            let role = talk
                .current_offer
                .personal_terms
                .as_ref()?
                .playing_time
                .as_ref()?;
            Some((role, talk.shirt_term()))
        });
        let future = ClubView::incoming_pre_contracts(country, buyer, except).filter_map(
            |(p, agreement)| {
                let joining = p.contract.as_ref().map_or(date, |c| c.expiration);
                Some((
                    agreement.playing_time.as_ref()?,
                    ArrivalTerm::permanent(joining, agreement.contract_years),
                ))
            },
        );
        let pool = market
            .incoming_from_pool(buyer, except)
            .filter_map(|row| Some((row.playing_time.as_ref()?, row.term)));
        bids.chain(future)
            .chain(pool)
            .filter(|(_, reserved)| term.overlaps(*reserved))
            .map(|(role, reserved)| ShirtReservation {
                role: role.clone(),
                days: Self::offset(date, reserved.start)
                    ..reserved.end.map_or(u16::MAX, |e| Self::offset(date, e)),
            })
            .collect()
    }

    pub(crate) fn still_offered(
        country: &Country,
        buyer: u32,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) -> bool {
        Self::role_check(country, buyer, terms, date, date).is_ok()
    }

    pub(crate) fn role_check(
        country: &Country,
        buyer: u32,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
        start: NaiveDate,
    ) -> Result<(), LoanCondition> {
        Self::check_role(country, buyer, terms, date, start, Some(country))
    }

    /// There is no domestic registration to look up for a player in the
    /// global pool. Keep the ordinary lookup for a different assessment.
    pub(crate) fn still_offered_from_pool(
        country: &Country,
        buyer: u32,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
        player: u32,
    ) -> bool {
        let roster = terms
            .arrival_assessment
            .filter(|c| c.id != player)
            .map(|_| country);
        Self::check_role(country, buyer, terms, date, date, roster).is_ok()
    }

    fn check_role(
        country: &Country,
        buyer: u32,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
        start: NaiveDate,
        roster: Option<&Country>,
    ) -> Result<(), LoanCondition> {
        if let Some(team) = terms.youth_team {
            return (terms.agreed_youth_team().is_some()
                && terms.arrival_assessment.is_some_and(|candidate| {
                    country
                        .clubs
                        .iter()
                        .find(|c| c.id == buyer)
                        .is_some_and(|club| {
                            Self::youth_place(roster, club, team, candidate, date, date)
                        })
                }))
            .then_some(())
            .ok_or(LoanCondition::Squad);
        }
        let (Some(original), Some(candidate)) = (&terms.playing_time, terms.arrival_assessment)
        else {
            return Ok(());
        };
        if matches!(
            original.status,
            PlayerSquadStatus::FirstTeamRegular | PlayerSquadStatus::KeyPlayer
        ) && let Some(club) = country.clubs.iter().find(|c| c.id == buyer)
            && let Some(job) = PlannedShirt::for_shirt(country, club, original.position, date)
            && (job.available <= start || terms.bridge != Some(job))
        {
            return Err(LoanCondition::Commitment);
        }
        let days = terms.loan_end.map_or(365, |end| {
            (end - date).num_days().clamp(0, i64::from(u16::MAX)) as u16
        });
        let offset = Self::offset(date, start);
        if days <= offset {
            return Err(LoanCondition::Expired);
        }
        if terms.loan_end.is_some() {
            if terms.loan_job.is_some() {
                return LoanPromise::honours(country, buyer, terms, date, start);
            }
            if PlacementRequest::check(terms.placement_request, terms).is_none() {
                return Err(LoanCondition::Requirement);
            }
            let mut agreed = candidate;
            agreed.roles.retain(|p| p == original.position);
            let now = Self::project_loan(
                country,
                buyer,
                agreed,
                original.status.clone(),
                offset..days,
                date,
            )
            .ok_or(LoanCondition::Projection)?;
            if now.role.position != original.position {
                return Err(LoanCondition::Position);
            }
            if now.role.share + f32::EPSILON < original.share {
                #[cfg(feature = "career-census")]
                LoanLook::detail(format_args!(
                    "forecast {date} {} {buyer} {start} {} {} {}",
                    candidate.id, original.share, now.role.share, now.fixtures
                ));
                return Err(LoanCondition::Forecast);
            }
            return (now.fixtures >= f32::from(terms.loan_min_appearances.unwrap_or_default())
                && LoanFootballBoard::useful(
                    original.share,
                    now.fixtures,
                    terms.development_loan,
                    terms.home_share.unwrap_or_default(),
                ))
            .then_some(())
            .ok_or(LoanCondition::Fixtures);
        }
        let candidate = roster
            .and_then(|c| PlayerView::find_player_in_country(c, candidate.id))
            .map_or(candidate, |player| {
                let mut observed = ArrivalCandidate::observed(player, date);
                observed.roles.retain(|p| candidate.roles.can_play(p));
                observed
            });
        Self::read(
            country,
            buyer,
            candidate,
            original.status.clone(),
            days,
            date,
        )
        .is_some_and(|now| {
            now.role.position == original.position
                && now.role.share + f32::EPSILON >= original.share
        })
        .then_some(())
        .ok_or(LoanCondition::Projection)
    }

    fn youth_place(
        roster: Option<&Country>,
        club: &Club,
        team: u32,
        candidate: ArrivalCandidate,
        today: NaiveDate,
        start: NaiveDate,
    ) -> bool {
        let age = roster
            .and_then(|c| PlayerView::find_player_in_country(c, candidate.id))
            .and_then(|p| start.years_since(p.birth_date))
            .and_then(|years| u8::try_from(years).ok())
            .unwrap_or(candidate.age);
        YouthRecruitment::at(club, today).offers(team, candidate.position.position_group(), age)
    }

    fn read(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        days: u16,
        date: NaiveDate,
    ) -> Option<Self> {
        Self::read_during(country, buyer, candidate, brief, 0..days, date)
    }

    pub(crate) fn assessed_candidate(
        club: &Club,
        mut candidate: ArrivalCandidate,
        date: NaiveDate,
    ) -> ArrivalCandidate {
        if let Some((level, _)) =
            ScoutView::for_player(&club.transfer_plan, candidate.id, date).assessed
        {
            candidate.level = level;
        }
        candidate
    }

    pub(crate) fn post_loan_role(
        country: &Country,
        buyer: u32,
        player: &PlayerSummary,
        today: NaiveDate,
        start: NaiveDate,
        incumbents: &ProjectionSquad,
    ) -> Option<BorrowerPlayingTime> {
        let first = u16::try_from((start - today).num_days()).ok()?;
        let candidate = ArrivalCandidate {
            evidence: None,
            level: player.skill_ability,
            ..ArrivalCandidate::from_market(player)
        };
        let brief = PlayerSquadStatus::FirstTeamSquadRotation;
        let candidate = Self::assessed_candidate(country.club(buyer)?, candidate, today);
        Self::project_assessed(
            country,
            buyer,
            candidate,
            brief,
            first..first.checked_add(365)?,
            today,
            false,
            Some(incumbents),
        )
        .map(|p| p.role)
    }

    fn read_during(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        days: Range<u16>,
        date: NaiveDate,
    ) -> Option<Self> {
        let club = country.clubs.iter().find(|club| club.id == buyer)?;
        let candidate = Self::assessed_candidate(club, candidate, date);
        Self::project_assessed(country, buyer, candidate, brief, days, date, false, None)
    }

    fn project_loan(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        days: Range<u16>,
        date: NaiveDate,
    ) -> Option<Self> {
        if candidate.position.is_goalkeeper() {
            let club = country.club(buyer)?;
            let team = club.teams.main()?;
            let end = date.checked_add_days(Days::new(u64::from(days.end)))?;
            let mut board = LoanFootballBoard::new(country, club, team, date, end);
            board.term.start = date.checked_add_days(Days::new(u64::from(days.start)))?;
            board.except_player = candidate.id;
            let mut role = board.starting_keeper(candidate, brief, days.start)?;
            role.share = LoanPromise::whole_percent(role.share);
            let fixtures = board.remaining_fixtures();
            return (fixtures > 0.0).then_some(Self { role, fixtures });
        }
        Self::project_assessed(country, buyer, candidate, brief, days, date, true, None)
    }

    fn project_assessed(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        days: Range<u16>,
        date: NaiveDate,
        temporary: bool,
        incumbents: Option<&ProjectionSquad>,
    ) -> Option<Self> {
        let club = country.club(buyer)?;
        let team = club.teams.main()?;
        let climate = team.share_climate(date, Some(club.philosophy.development_lean()));
        let term = ArrivalTerm {
            start: date.checked_add_days(Days::new(u64::from(days.start)))?,
            end: date.checked_add_days(Days::new(u64::from(days.end))),
        };
        let reserved = Self::reservations(country, buyer, candidate.id, date, term);
        let duration = days.end.checked_sub(days.start)?;
        let programme = if temporary {
            Some(LoanProgramme::read(
                country, team, date, term.start, term.end?,
            ))
        } else {
            None
        };
        let role = BorrowerPlayingTime::during(
            team,
            candidate,
            brief,
            date,
            &climate,
            days,
            &reserved,
            programme.as_ref(),
            incumbents,
        );
        #[cfg(feature = "career-census")]
        if temporary && LoanLook::tracked(candidate.id) {
            let slots = team.tactics();
            let competing = team
                .players
                .iter()
                .filter(|p| p.positions.has_position(candidate.position))
                .map(|p| {
                    (
                        p.id,
                        AbilityEstimator::level_on(p, date),
                        p.player_attributes.days_until_available(),
                    )
                })
                .collect::<Vec<_>>();
            let commitments = reserved
                .iter()
                .map(|r| (r.role.position, r.role.share))
                .collect::<Vec<_>>();
            LoanLook::detail(format_args!(
                "recheck {date} {} {buyer} {} {:?} {} {:?} {competing:?} {commitments:?} {:?} {:?}",
                candidate.id,
                term.start,
                candidate.position,
                candidate.level,
                role.as_ref().map(|r| r.share),
                slots.positions(),
                candidate.access
            ));
        }
        let mut role = role?;
        if temporary {
            // Commit whole percentage points so a fractional change as the
            // term shortens cannot erase an otherwise unchanged offer.
            role.share = LoanPromise::whole_percent(role.share);
        }
        let expected_fixtures = if let Some(games) = programme {
            games.workload(term.start, term.end?, &climate)
        } else {
            f32::from(duration) / 7.0 * climate.fixtures_per_week
        };
        if temporary && expected_fixtures == 0.0 {
            return None;
        }
        Some(Self {
            role,
            fixtures: expected_fixtures,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::TransferNegotiation;
    use crate::transfers::loan::observation::LoanRoute;
    use crate::transfers::pipeline::{ReportBasis, TransferNeedPriority};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

    #[test]
    fn an_opening_offer_reserves_money_and_minutes_for_the_next_invitation() {
        let day = TestDate::today();
        let end = day + Days::new(90);
        let mut borrower = TestClub::new(2).build();
        borrower.finance.transfer_budget = Some(CurrencyValue::new(100., Currency::Usd));
        let mut country = TestCountry::new(1).clubs(vec![borrower]).build();
        let club = &country.clubs[0];
        let mut outlook =
            LoanFootballBoard::new(&country, club, club.teams.main().unwrap(), day, end)
                .prepare_outlook();
        assert!(outlook.room.get().unwrap().admits(1, 100., 0));
        assert!(outlook.reservations.get().unwrap().is_empty());

        let mut offer = TransferOffer::new(CurrencyValue::new(70., Currency::Usd), 2, day);
        offer.personal_terms = Some(PersonalTermsOffer {
            loan_end: Some(end),
            playing_time: Some(BorrowerPlayingTime {
                position: PlayerPositionType::Striker,
                position_slot: 0,
                share: 0.6,
                status: PlayerSquadStatus::FirstTeamRegular,
            }),
            ..Default::default()
        });
        let mut talk = TransferNegotiation::new(1, 11, 0, 1, 2, offer, day, 0.4, 0.4, 25, 0.5);
        talk.is_loan = true;
        country.transfer_market.negotiations.insert(1, talk);
        outlook.arrival_reserved();
        let club = &country.clubs[0];
        let mut board =
            LoanFootballBoard::new(&country, club, club.teams.main().unwrap(), day, end);
        board.share_outlook(&outlook);
        assert!(board.room().admits(1, 30., 0));
        assert!(!board.room().admits(1, 31., 0));
        assert_eq!(board.reservations().len(), 1);
        assert_eq!(board.reservations()[0].role.share, 0.6);
        board.except_player = 11;
        assert!(board.reservations().is_empty());
    }

    #[test]
    fn a_lower_division_must_have_fixtures_left_for_an_u18_loan() {
        use crate::league::{ScheduleItem, ScheduleTour};
        use crate::transfers::loan::LoanPipeline;
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(102);
        let (mut country, date) = LoanPipeline::right_back_market(true);
        let end = date + Days::new(40);
        let terms = |world: &Country| LoanPromise::domestic(world, 2, 1, 200, true, end, date);
        let agreed = terms(&country).expect("an unpublished schedule still permits planning");
        let fixture = |day: NaiveDate| {
            ScheduleItem::new(
                2,
                "second".into(),
                20,
                33,
                day.and_hms_opt(15, 0, 0).unwrap(),
                None,
            )
        };
        let mut tour = ScheduleTour::new(1, 4);
        tour.items.push(fixture(date - Days::new(2)));
        tour.items.push(fixture(end + Days::new(7)));
        country.leagues.leagues[1].schedule.tours.push(tour);
        assert!(terms(&country).is_none());
        assert!(!ArrivalProjection::still_offered(
            &country, 2, &agreed, date
        ));
        LoanPipeline::scan_loan_market(&mut country, date);
        assert!(!country.transfer_market.has_active_negotiation_for(200, 2));
        // Two listings for the same day can supply only one start.
        for offset in [6, 13, 13, 20, 27] {
            country.leagues.leagues[1].schedule.tours[0]
                .items
                .push(fixture(date + Days::new(offset)));
        }
        let agreed = terms(&country).unwrap();
        assert_eq!(agreed.loan_expected_fixtures, Some(4));
        assert!(ArrivalProjection::still_offered(&country, 2, &agreed, date));
        assert!(!ArrivalProjection::still_offered(
            &country,
            2,
            &agreed,
            date + Days::new(28)
        ));
    }

    #[test]
    fn loan_pricing_uses_the_assessed_minutes_and_the_parent_can_offer_a_starting_shirt() {
        use crate::transfers::pipeline::{DetailedScoutingReport, ScoutingRecommendation};
        let date = TestDate::today();
        let end = date + chrono::Duration::days(180);
        let keeper = |id, level| {
            TestPlayer::new(id)
                .position(PlayerPositionType::Goalkeeper)
                .position_level(20)
                .ability(level)
                .age(26)
                .skills_match_ability()
                .proven()
                .build()
        };
        let candidate = keeper(11, 145);
        let observed = ArrivalCandidate::observed(&candidate, date);
        let mut country = TestCountry::new(1)
            .clubs(vec![
                TestClub::new(1).build(),
                TestClub::new(2).players(vec![keeper(22, 95)]).build(),
            ])
            .build();
        assert!(ArrivalProjection::home_share(&country, 1, &candidate, date) > 0.60);
        let quote = |world: &Country| {
            let borrower = &world.clubs[1];
            let board =
                LoanFootballBoard::new(world, borrower, borrower.teams.main().unwrap(), date, end);
            let observed = observed.for_loan(borrower, date, None, None).unwrap();
            let price = board.opportunity(
                observed,
                true,
                0.0,
                None,
                LoanLook::new(board.date, LoanRoute::Direct, observed.id, 1, board.club.id),
            );
            let Some(price) = price else {
                return 0.0;
            };
            let terms =
                LoanPromise::terms(world, borrower.id, observed, true, end, date, 0.).unwrap();
            assert_eq!(price.away, terms.playing_time.unwrap().share);
            price.away
        };
        let unscouted = quote(&country);
        assert!(unscouted >= 0.25);
        let unknown = ArrivalCandidate {
            level: 0,
            ..observed
        };
        let mut request = TransferRequest::new(
            1,
            candidate.position(),
            TransferNeedPriority::Critical,
            TransferNeedReason::DepthCover,
            60,
            90,
            100_000.0,
        );
        let decide = |world: &Country, request: &TransferRequest, day| {
            unknown
                .for_loan(&world.clubs[1], day, Some(request), None)
                .map(|p| p.level)
        };
        assert_eq!(decide(&country, &request, date), Err(LoanCheck::Unassessed));
        country.clubs[1]
            .transfer_plan
            .scouting_reports
            .push(DetailedScoutingReport {
                basis: Some(ReportBasis::recorded(&candidate, date)),
                player_id: 11,
                assignment_id: 1,
                assessed_ability: 40,
                assessed_potential: 65,
                confidence: 0.9,
                estimated_value: 5_000.0,
                recommendation: ScoutingRecommendation::Pass,
                role_fit: 1.0,
                risk_flags: Vec::new(),
            });
        assert!(quote(&country) < unscouted);
        assert_eq!(decide(&country, &request, date), Err(LoanCheck::BelowBrief));
        country.clubs[1].transfer_plan.scouting_reports[0].assessed_ability = 145;
        assert_eq!(decide(&country, &request, date), Ok(145));
        assert_eq!(
            decide(&country, &request, date - Days::new(1)),
            Err(LoanCheck::Unassessed)
        );
        assert_eq!(
            decide(&country, &request, date + Days::new(181)),
            Err(LoanCheck::Unassessed)
        );
        request.min_ability = 160;
        assert_eq!(decide(&country, &request, date), Err(LoanCheck::BelowBrief));
    }

    #[test]
    fn a_future_keeper_and_an_incoming_cover_loan_only_reserve_their_common_days() {
        use crate::PlayerClubContract;
        use crate::club::player::transfer::PreContractAgreement;
        use chrono::Duration;

        let date = TestDate::today();
        let joining = date + Duration::days(150);
        let keeper = |id| {
            TestPlayer::new(id)
                .age(26)
                .position(PlayerPositionType::Goalkeeper)
                .position_level(20)
                .ability(135)
                .skills_match_ability()
                .proven()
                .contract_until(20_000, date + Duration::days(1000))
                .country_id(1)
                .build()
        };
        let mut future = keeper(11);
        future.contract = Some(PlayerClubContract::new(20_000, joining));
        let promised = BorrowerPlayingTime {
            position: PlayerPositionType::Goalkeeper,
            position_slot: 0,
            share: 0.90,
            status: PlayerSquadStatus::FirstTeamRegular,
        };
        future.stage_pre_contract(
            PreContractAgreement {
                mandate: None,
                signing_reason: None,
                request_id: None,
                pitch: None,
                pitch_eligible: None,
                playing_time: Some(promised),
                to_club_id: 2,
                to_country_id: 1,
                annual_wage: 20_000,
                contract_years: 2,
                promised_status: None,
                agreed_on: date,
            },
            date,
        );
        let seller = TestClub::new(1).players(vec![future, keeper(12)]).build();
        let buyer = TestClub::new(2).build();
        let world = TestCountry::new(1).clubs(vec![seller, buyer]).build();
        let projected = |term| {
            LoanPromise::domestic(&world, 2, 1, 12, true, term, date)
                .unwrap()
                .playing_time
                .unwrap()
                .share
        };
        let short = projected(date + Duration::days(30));
        assert_eq!(short, projected(joining));
        let overlap = projected(joining + Duration::days(150));
        assert!(short > overlap && overlap > 0.10);
        let full_overlap = ArrivalProjection::read_during(
            &world,
            2,
            ArrivalCandidate::observed(&keeper(12), date),
            PlayerSquadStatus::FirstTeamRegular,
            150..180,
            date,
        )
        .unwrap()
        .role
        .share;
        assert!((full_overlap - 0.10).abs() < 0.001);
    }

    #[test]
    fn a_development_loan_waits_until_the_parent_has_secured_control() {
        let date = TestDate::today();
        let end = date + chrono::Duration::days(180);
        let player = TestPlayer::new(12)
            .age(19)
            .position(PlayerPositionType::Goalkeeper)
            .contract_until(20_000, end)
            .ability(115)
            .skills_match_ability()
            .proven()
            .build();
        let mut country = TestCountry::new(1)
            .clubs(vec![
                TestClub::new(1).players(vec![player]).build(),
                TestClub::new(2).build(),
            ])
            .build();
        assert!(LoanPromise::domestic(&country, 2, 1, 12, true, end, date).is_none());
        assert!(LoanPromise::domestic(&country, 2, 1, 12, false, end, date).is_some());
        country.clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(12)
            .unwrap()
            .contract
            .as_mut()
            .unwrap()
            .expiration = end + chrono::Duration::days(365);
        assert!(LoanPromise::domestic(&country, 2, 1, 12, true, end, date).is_some());
    }

    #[test]
    fn a_veteran_can_bridge_the_graduates_shirt_until_he_is_ready() {
        use crate::PlayerPlan;
        use crate::club::board::mandate::MandateAuthor;
        use crate::club::player::OwnershipObjective;
        let date = TestDate::today();
        let pos = PlayerPositionType::Goalkeeper;
        let graduate = TestPlayer::new(33)
            .age(19)
            .position(pos)
            .ability(65)
            .contract_until(10_000, date + chrono::Duration::days(1400))
            .build();
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(2).players(vec![graduate]).build()])
            .build();
        let graduate = country.clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(33)
            .unwrap();
        graduate.reconcile_ownership(2, date);
        let plan = graduate.plan.as_mut().unwrap();
        plan.intention.objective = OwnershipObjective::Succeed;
        plan.intention.horizon = date + chrono::Duration::days(365);
        let veteran = TestPlayer::new(99)
            .age(34)
            .position(pos)
            .position_level(20)
            .ability(150)
            .skills_match_ability()
            .proven()
            .build();
        let observed = ArrivalCandidate::observed(&veteran, date);
        let propose = |years, fee| {
            TransferOffer::new(CurrencyValue::new(fee, Currency::Usd), 2, date).with_personal_terms(
                PersonalTermsOffer {
                    contract_years: Some(years),
                    annual_wage: Some(1000),
                    squad_status_promise: Some(PromisedSquadStatus::FirstTeamRegular),
                    ..Default::default()
                },
            )
        };
        let mut short = propose(1, 1000.0);
        assert!(ArrivalProjection::prepare(
            &country, observed, &mut short, false, false, date
        ));
        let terms = short.personal_terms.unwrap();
        let bridge = terms
            .bridge
            .expect("veteran was offered the graduate's future shirt");
        assert_eq!(bridge.player, 33);
        let mut mandate = SigningMandate::new(
            MandatePurpose::Starter,
            pos.position_group(),
            34,
            date,
            MandateAuthor::Manager,
        );
        mandate.bridge = terms.bridge;
        let arrival = PlayerPlan::from_mandate(mandate, date);
        assert_eq!(
            (arrival.intention.objective, arrival.intention.horizon),
            (OwnershipObjective::Bridge, bridge.available)
        );
        assert!(ArrivalProjection::still_offered(&country, 2, &terms, date));
        assert!(!ArrivalProjection::prepare(
            &country,
            observed,
            &mut propose(3, 0.0),
            false,
            false,
            date
        ));
        country.clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(33)
            .unwrap()
            .plan
            .as_mut()
            .unwrap()
            .intention
            .horizon = date;
        assert!(!ArrivalProjection::still_offered(&country, 2, &terms, date));
    }

    #[test]
    fn one_board_values_a_future_starter_and_a_resale_against_different_evidence() {
        use crate::transfers::pipeline::{
            DetailedScoutingReport, ScoutingRecommendation, TransferNeedPriority, TransferRequest,
        };
        let date = TestDate::today();
        let pos = PlayerPositionType::Striker;
        let mut investor = TestClub::new(1).balance(40_000_000).build();
        investor.finance.transfer_budget = Some(CurrencyValue::new(15_000_000.0, Currency::Usd));
        investor.finance.wage_budget = Some(CurrencyValue::new(1_000_000.0, Currency::Usd));
        for (id, value) in [(7, 100_000.0), (8, 4_000_000.0)] {
            investor
                .transfer_plan
                .scouting_reports
                .push(DetailedScoutingReport {
                    basis: Some(ReportBasis::recorded(
                        &TestPlayer::new(id).on(date).ability(110).proven().build(),
                        date,
                    )),
                    player_id: id,
                    assignment_id: 1,
                    assessed_ability: 110,
                    assessed_potential: 143,
                    confidence: 0.8,
                    estimated_value: value,
                    recommendation: ScoutingRecommendation::Buy,
                    role_fit: 1.0,
                    risk_flags: vec![],
                });
        }
        let mut other = TestClub::new(2).balance(50_000_000).build();
        other
            .transfer_plan
            .transfer_requests
            .push(TransferRequest::new(
                12,
                pos,
                TransferNeedPriority::Critical,
                TransferNeedReason::FormationGap,
                95,
                120,
                7_000_000.0,
            ));
        let world = TestCountry::new(1).clubs(vec![investor, other]).build();
        let assess = |world: &Country, id, fee| {
            let player = TestPlayer::new(id)
                .age(19)
                .position(pos)
                .ability(110)
                .skills_match_ability()
                .proven()
                .build();
            let candidate = ArrivalCandidate::observed(&player, date);
            let mandate = ArrivalProjection::free_mandate(
                world,
                1,
                candidate,
                TransferNeedReason::DevelopmentSigning.as_signing_reason_key(),
                None,
                date,
            )
            .unwrap();
            let mut offer = TransferOffer::new(CurrencyValue::new(fee, Currency::Usd), 1, date);
            offer.personal_terms = Some(PersonalTermsOffer {
                annual_wage: Some(50_000),
                contract_years: Some(4),
                ..Default::default()
            });
            ArrivalProjection::project_prospect(world, candidate, &offer, mandate, date)
        };
        let football = assess(&world, 7, 300_000.0).unwrap();
        let trade = assess(&world, 8, 300_000.0).unwrap();
        assert_eq!(
            football.prospect_objective,
            Some(ProspectObjective::FirstTeam)
        );
        assert_eq!(trade.prospect_objective, Some(ProspectObjective::Resale));
        let forecast = trade.prospect_appraisal.unwrap();
        assert!(forecast.expected_receipts > forecast.expected_cost);
        assert!(forecast.destinations.iter().flatten().any(|d| d.club == 2));
        assert!(assess(&world, 8, 30_000_000.0).is_none());
        let mut losses = world.clone();
        let club = &mut losses.clubs[0];
        let earlier = date - chrono::Duration::days(60);
        for id in [21, 22] {
            club.finance
                .development
                .acquire(id, earlier, Some(trade), Some(300_000), 15_000);
            club.finance.development.sold(id, date, 90_000);
        }
        let revised = assess(&losses, 8, 300_000.0)
            .unwrap()
            .prospect_appraisal
            .unwrap();
        assert!(revised.expected_receipts < forecast.expected_receipts * 0.5);
        assert_eq!(revised.expected_cost, forecast.expected_cost);
        let place = forecast.destinations[0].unwrap();
        let before = ArrivalProjection::development_delivery(&losses.clubs[0], Some(place), date);
        for _ in 0..3 {
            losses.clubs[0].on_loanee_placed(place.country, date);
            losses.clubs[0].on_loanee_returned_from(place.country, 0.0);
        }
        assert!(
            ArrivalProjection::development_delivery(&losses.clubs[0], Some(place), date) < before
        );
    }

    #[test]
    fn a_fee_free_development_signing_spends_only_its_actual_acquisition_costs_and_wages() {
        let date = TestDate::today();
        let candidate = ArrivalCandidate::observed(
            &TestPlayer::new(12)
                .age(21)
                .ability(120)
                .position(PlayerPositionType::DefenderCenter)
                .skills_match_ability()
                .proven()
                .build(),
            date,
        );
        for (fee_room, wage_room, agent, allowed) in [
            (0.0, 100_000.0, 0, true),
            (9_000.0, 100_000.0, 0, true),
            (0.0, 100_000.0, 100, false),
            (9_000.0, 9_999.0, 0, false),
        ] {
            let mut buyer = TestClub::new(2).build();
            buyer.finance.transfer_budget = Some(CurrencyValue::new(fee_room, Currency::Usd));
            buyer.finance.wage_budget = Some(CurrencyValue::new(wage_room, Currency::Usd));
            let world = TestCountry::new(1).clubs(vec![buyer]).build();
            let mandate = ArrivalProjection::free_mandate(
                &world,
                2,
                candidate,
                TransferNeedReason::DevelopmentSigning.as_signing_reason_key(),
                None,
                date,
            )
            .unwrap();
            let mut offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), 2, date);
            offer.personal_terms = Some(PersonalTermsOffer {
                annual_wage: Some(10_000),
                agent_fee: Some(agent),
                ..Default::default()
            });
            assert_eq!(
                ArrivalProjection::supports_prospect(&world, candidate, &offer, &mandate, date),
                allowed
            );
        }
    }

    #[test]
    fn revalidation_checks_the_role_and_keeps_the_accepted_share() {
        use crate::transfers::pipeline::LoanOutReason;
        let date = TestDate::today();
        let p = TestPlayer::new(1)
            .position(PlayerPositionType::Goalkeeper)
            .age(19)
            .build();
        let parent = TestClub::new(1).build();
        let request = PlacementRequest::recommend(
            parent.teams.main().unwrap(),
            &p,
            LoanOutReason::NeedsGameTime,
            date,
        )
        .unwrap();
        let mut role = BorrowerPlayingTime {
            position: p.position(),
            position_slot: 0,
            share: 0.60,
            status: PlayerSquadStatus::FirstTeamRegular,
        };
        let offer = TransferOffer::default().with_personal_terms(PersonalTermsOffer {
            playing_time: Some(role.clone()),
            home_share: Some(0.2),
            placement_request: Some(request),
            development_loan: true,
            ..Default::default()
        });
        assert!(!request.accepts(role.position, 0.25, 0.2));
        assert!(request.accepts(role.position, role.share, 0.2));
        role.share = 0.80;
        let mut review = ArrivalProjection {
            role,
            fixtures: 12.0,
        };
        assert!(review.confirm_loan(&offer));
        assert_eq!(review.role.share, 0.60);
        review.role.share = 0.55;
        assert!(!review.confirm_loan(&offer));
        review.role.share = 0.8;
        review.role.position = PlayerPositionType::DefenderRight;
        assert!(!review.confirm_loan(&offer));
    }

    #[test]
    fn a_loan_reserves_minutes_and_money_but_leaves_the_foreign_slot_free() {
        let date = TestDate::today();
        let keepers = (11..=12)
            .map(|id| {
                TestPlayer::new(id)
                    .age(25)
                    .position(PlayerPositionType::Goalkeeper)
                    .position_level(20)
                    .ability(135)
                    .skills_match_ability()
                    .proven()
                    .contract_until(20_000, date + chrono::Duration::days(1000))
                    .country_id(9)
                    .build()
            })
            .collect();
        let mut buyer = TestClub::new(2).build();
        buyer.finance.transfer_budget = Some(CurrencyValue::new(100.0, Currency::Usd));
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(1).players(keepers).build(), buyer])
            .build();
        country.regulations.foreign_player_limit = Some(1);
        let quote = |world: &Country, id, months| {
            let until = date
                .checked_add_months(chrono::Months::new(months))
                .unwrap();
            LoanPromise::domestic(world, 2, 1, id, true, until, date)
        };
        let first = quote(&country, 11, 10).unwrap();
        let rival = quote(&country, 12, 10).unwrap();
        assert!(ArrivalProjection::still_offered(&country, 2, &rival, date));
        let half = quote(&country, 11, 5).unwrap();
        assert_eq!(half.playing_time, first.playing_time);
        assert!(half.loan_end < first.loan_end);
        assert!(half.loan_min_appearances.unwrap() < first.loan_min_appearances.unwrap());
        let share = first.playing_time.as_ref().unwrap().share;
        let wage = first.borrower_wage.unwrap();
        assert!(wage > 0);
        let payroll: f64 = country.clubs[1]
            .teams
            .iter()
            .map(|t| f64::from(t.get_annual_salary()))
            .sum();
        country.clubs[1].finance.wage_budget = Some(CurrencyValue::new(
            payroll + f64::from(wage + 50),
            Currency::Usd,
        ));
        let offer = TransferOffer::default().with_personal_terms(first);
        let mut talk = TransferNegotiation::new(1, 11, 0, 1, 2, offer, date, 0.4, 0.4, 25, 0.5);
        talk.is_loan = true;
        talk.current_offer.base_fee = CurrencyValue::new(70.0, Currency::Usd);
        country.transfer_market.negotiations.insert(1, talk);
        assert!(!ArrivalProjection::still_offered(&country, 2, &rival, date));
        let mut expiring = country.transfer_market.negotiations[&1].clone();
        for signed in [false, true] {
            if signed {
                let talk = country.transfer_market.negotiations.get_mut(&1).unwrap();
                talk.accept();
                talk.registration_fee = Some(70.0);
                assert!(country.clubs[1].finance.reserve_transfer_budget(70.0));
            }
            assert!(!ClubView::can_reserve_wage(&country, 2, 12, 51));
            assert!(ClubView::can_reserve_wage(&country, 2, 12, 50));
            let second = ArrivalProjection::read(
                &country,
                2,
                ArrivalCandidate::observed(
                    &country.clubs[0].teams.main().unwrap().players.players[1],
                    date,
                ),
                PlayerSquadStatus::FirstTeamRegular,
                300,
                date,
            )
            .map(|offer| offer.role);
            assert!(share + second.map_or(0.0, |r| r.share) <= 1.0);
            assert!(ClubView::can_reserve_arrival(&country, 2, 12, Some(9), 0.0));
            assert!(!ClubView::can_reserve_arrival(
                &country,
                2,
                12,
                Some(1),
                31.0
            ));
            assert!(ClubView::can_reserve_arrival(
                &country,
                2,
                12,
                Some(1),
                30.0
            ));
        }
        country.clubs[1].finance.refund_transfer_budget(70.0);
        let talk = country.transfer_market.negotiations.get_mut(&1).unwrap();
        talk.registration_fee = None;
        talk.reject();
        assert!(ArrivalProjection::still_offered(&country, 2, &rival, date));
        assert!(ClubView::can_reserve_wage(&country, 2, 12, wage));
        assert_eq!(
            quote(&country, 12, 10).unwrap().playing_time.unwrap().share,
            share
        );
        assert!(ClubView::can_reserve_arrival(
            &country,
            2,
            12,
            Some(9),
            100.0
        ));
        expiring.counter_offer(expiring.current_offer.clone());
        assert!(expiring.check_expired(expiring.expiry_date));
        country.transfer_market.negotiations.insert(1, expiring);
        assert_eq!(
            quote(&country, 12, 10).unwrap().playing_time.unwrap().share,
            share
        );
        assert!(ClubView::can_reserve_arrival(
            &country,
            2,
            12,
            Some(9),
            100.0
        ));
    }
}
