//! The football a club can offer incoming players after its existing commitments.

use super::development::DevelopmentCapacity;
use super::youth::YouthRecruitment;
use crate::PlayerPositionType;
use crate::club::board::mandate::{
    MandatePurpose, PlannedShirt, ProspectAppraisal, ProspectDestination, ProspectObjective,
    SigningMandate,
};
use crate::club::player::calculators::WageCalculator;
use crate::club::staff::CoachProfile;
use crate::club::staff::coach::projection::{
    ArrivalCandidate, BorrowerPlayingTime, BorrowerShirts, ShirtReservation,
};
use crate::club::staff::coach::{ShareClimate, SquadDepthChart};
use crate::club::staff::perception::FootballObserver;
use crate::club::staff::perception::{
    AbilityEstimator, EstimationContext, PotentialEstimate, PotentialEstimator,
};
use crate::transfers::deal::offer::{
    ArrivalTerm, PersonalTermsOffer, PromisedSquadStatus, TransferClause, TransferOffer,
};
use crate::transfers::loan::PlacementMinutes;
use crate::transfers::pipeline::TransferNeedReason;
use crate::transfers::pipeline::processor::PlayerSummary;
use crate::transfers::pipeline::{TransferRequest, TransferRequestStatus};
use crate::transfers::scouting::judgement::ScoutView;
use crate::transfers::value::UpgradeMath;
use crate::transfers::view::club::{ArrivalRoom, ClubView};
use crate::transfers::view::player::PlayerView;
use crate::{Club, Country, Player, PlayerSquadStatus, Team};
use chrono::{Days, NaiveDate};
use std::ops::Range;
use std::sync::OnceLock;

/// Football the borrowing coach can commit to over the offered term.
pub struct LoanPromise;

impl LoanPromise {
    /// Carry the parent's playing-time plan and the borrower's share of the existing contract.
    pub(crate) fn attach_parent_terms(
        offer: &mut TransferOffer,
        borrower: &Team,
        parent: &Club,
        player: &Player,
    ) {
        let terms = offer
            .personal_terms
            .get_or_insert_with(PersonalTermsOffer::default);
        terms.home_share = Some(LoanFootballBoard::home(parent.teams.main(), player));
        terms.borrower_wage = Some(Self::wage_share(
            borrower,
            player.contract.as_ref().map_or(0, |c| c.salary),
            player.loan_subsidy(),
        ));
    }

    fn wage_share(team: &Team, salary: u32, subsidy: f32) -> u32 {
        WageCalculator::loan_wage_split_v2(
            salary,
            f32::from(team.reputation.world) / 10000.0,
            subsidy,
        )
        .0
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
        let parent = country.clubs.iter().find(|c| c.id == seller)?;
        let player = PlayerView::find_player_in_club(parent, player_id)?;
        if development
            && player
                .contract
                .as_ref()
                .is_none_or(|c| c.expiration <= until + chrono::Duration::days(90))
        {
            return None;
        }
        let mut terms = Self::terms(
            country,
            buyer,
            ArrivalCandidate::observed(player, date),
            development,
            until,
            date,
        )?;
        terms.home_share = parent
            .teams
            .main()
            .and_then(|team| team.staffs.head_coach().squad_plan.entry(player_id))
            .map(|entry| entry.share);
        Self::fund_wage(
            country,
            buyer,
            player.id,
            player.contract.as_ref().map_or(0, |c| c.salary),
            player.loan_subsidy(),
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
    ) -> Option<PersonalTermsOffer> {
        if development
            && i64::from(player.contract_months_remaining) * 30 <= (until - date).num_days() + 90
        {
            return None;
        }
        let candidate = ArrivalCandidate::from_market(player);
        let mut terms = Self::terms(country, buyer, candidate, development, until, date)?;
        terms.home_share = player.planned_share;
        Self::fund_wage(
            country,
            buyer,
            player.player_id,
            player.salary,
            player.parent_subsidy,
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
        mut terms: PersonalTermsOffer,
        date: NaiveDate,
    ) -> Option<PersonalTermsOffer> {
        let team = country.clubs.iter().find(|c| c.id == buyer)?.teams.main()?;
        let share = Self::wage_share(team, salary, subsidy);
        terms.borrower_wage = Some(share);
        let term = ArrivalTerm {
            start: date,
            end: terms.loan_end,
        };
        ClubView::can_reserve_wage_during(country, buyer, player, share, term).then_some(terms)
    }

    fn terms(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
    ) -> Option<PersonalTermsOffer> {
        let brief = if development {
            PlayerSquadStatus::FirstTeamRegular
        } else {
            PlayerSquadStatus::FirstTeamSquadRotation
        };
        let days = u16::try_from((until - date).num_days())
            .ok()
            .filter(|days| *days > 0)?;
        let projection = ArrivalProjection::read(country, buyer, candidate, brief, days, date)?;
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
    pub(crate) fn from_market(player: &PlayerSummary) -> Self {
        Self {
            id: player.player_id,
            position: player.position,
            roles: player.role_levels,
            level: player.observable_level,
            age: player.age,
            nationality: player.nationality_country_id,
        }
    }
}

/// The borrowing coach's chart and existing commitments for this market pass.
pub(crate) struct LoanFootballBoard<'a> {
    country: &'a Country,
    club: &'a Club,
    team: &'a Team,
    room: OnceLock<ArrivalRoom>,
    term: ArrivalTerm,
    date: NaiveDate,
    climate: ShareClimate,
    shirts: OnceLock<BorrowerShirts<'a>>,
    days: u16,
    reserved: Vec<ShirtReservation<'a>>,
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
            room: OnceLock::new(),
            term,
            date,
            climate,
            shirts: OnceLock::new(),
            days: (end - date).num_days().clamp(1, i64::from(u16::MAX)) as u16,
            reserved: ArrivalProjection::reservations(country, club.id, 0, date, term),
            coaching,
        }
    }

    fn shirts(&self) -> &BorrowerShirts<'a> {
        self.shirts.get_or_init(|| {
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
            BorrowerShirts::read(self.team, &chart, &self.climate, self.date, None)
        })
    }

    pub(crate) fn home(parent: Option<&Team>, player: &Player) -> f32 {
        parent
            .and_then(|team| team.staffs.head_coach().squad_plan.entry(player.id))
            .map_or(player.happiness.starter_ratio, |entry| entry.share)
    }

    pub(crate) fn can_fund(&self, passport: u32, fee: f64, salary: u32, subsidy: f32) -> bool {
        if self.term.end.is_some_and(|end| end <= self.date) {
            return false;
        }
        let room = self
            .room
            .get_or_init(|| ArrivalRoom::read(self.country, self.club, 0, self.term));
        room.admits(
            passport,
            fee,
            LoanPromise::wage_share(self.team, salary, subsidy),
        )
    }

    pub(crate) fn opportunity(
        &self,
        candidate: ArrivalCandidate,
        development: bool,
        home: f32,
    ) -> Option<PlacementMinutes> {
        let brief = if development {
            PlayerSquadStatus::FirstTeamRegular
        } else {
            PlayerSquadStatus::FirstTeamSquadRotation
        };
        let observed = ArrivalProjection::assessed_candidate(self.club, candidate, self.date);
        let role = self
            .shirts()
            .project(observed, brief, 0..self.days, &self.reserved)?;
        Some(PlacementMinutes {
            away: role.share,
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
        .is_some_and(|p| request.fits_shirt(p.role.position) && p.role.share > 0.0)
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

    fn home_minutes(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        date: NaiveDate,
    ) -> f32 {
        Self::read(
            country,
            buyer,
            candidate,
            PlayerSquadStatus::FirstTeamRegular,
            365,
            date,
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
            scout.confidence.unwrap_or(0.35),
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
        let confidence = scout.confidence.unwrap_or(coach.confidence);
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
            || UpgradeMath::incumbent_level(club, candidate.position.position_group()),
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
        let home_share = Self::home_minutes(country, club.id, candidate, date);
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
        let Some(club) = country.clubs.iter().find(|club| club.id == buyer) else {
            return false;
        };
        if !ArrivalRoom::for_team(country, club, candidate.id, term, offer.youth_team()).admits(
            candidate.nationality,
            fee,
            wage.unwrap_or(0),
        ) {
            return false;
        }
        if let Some(terms) = offer.personal_terms.as_mut()
            && let Some(team) = terms.youth_team
        {
            if is_loan || !Self::youth_place(country, club, team, candidate, date, term.start) {
                return false;
            }
            terms.squad_status_promise = Some(PromisedSquadStatus::HotProspectForTheFuture);
            terms.arrival_assessment = Some(candidate);
            terms.playing_time = None;
            terms.bridge = None;
            return true;
        }
        let brief = offer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.squad_status_promise)
            .map_or(PlayerSquadStatus::MainBackupPlayer, |role| {
                role.as_squad_status()
            });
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
        let Some(projection) = Self::read_during(country, buyer, candidate, brief, days, date)
        else {
            return !is_loan
                && promised.is_none_or(|role| {
                    matches!(role, PromisedSquadStatus::HotProspectForTheFuture)
                });
        };
        let starter = matches!(
            projection.role.status,
            PlayerSquadStatus::FirstTeamRegular | PlayerSquadStatus::KeyPlayer
        );
        let bridge = starter
            .then(|| PlannedShirt::for_shirt(country, club, projection.role.position, date))
            .flatten();
        if let Some(job) = bridge
            && (job.available <= term.start
                || term
                    .end
                    .is_none_or(|end| end > job.available + chrono::Duration::days(60)))
        {
            return false;
        }
        let terms = offer
            .personal_terms
            .get_or_insert_with(PersonalTermsOffer::default);
        terms.bridge = bridge;
        terms.arrival_assessment = Some(candidate);
        if is_loan {
            terms.loan_end = until;
        }
        if is_loan || promised.is_some() {
            terms.squad_status_promise = PromisedSquadStatus::of_status(&projection.role.status);
        }
        terms.playing_time = Some(projection.role);
        true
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
    ) -> Vec<ShirtReservation<'_>> {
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
                role,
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
        if let Some(team) = terms.youth_team {
            return terms.agreed_youth_team().is_some()
                && terms.arrival_assessment.is_some_and(|candidate| {
                    country
                        .clubs
                        .iter()
                        .find(|c| c.id == buyer)
                        .is_some_and(|club| {
                            Self::youth_place(country, club, team, candidate, date, date)
                        })
                });
        }
        let (Some(original), Some(candidate)) = (&terms.playing_time, terms.arrival_assessment)
        else {
            return true;
        };
        if matches!(
            original.status,
            PlayerSquadStatus::FirstTeamRegular | PlayerSquadStatus::KeyPlayer
        ) && let Some(club) = country.clubs.iter().find(|c| c.id == buyer)
            && let Some(job) = PlannedShirt::for_shirt(country, club, original.position, date)
            && (job.available <= date || terms.bridge != Some(job))
        {
            return false;
        }
        let days = terms.loan_end.map_or(365, |end| {
            (end - date).num_days().clamp(0, i64::from(u16::MAX)) as u16
        });
        if days == 0 {
            return false;
        }
        let candidate =
            PlayerView::find_player_in_country(country, candidate.id).map_or(candidate, |player| {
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
    }

    fn youth_place(
        country: &Country,
        club: &Club,
        team: u32,
        candidate: ArrivalCandidate,
        today: NaiveDate,
        start: NaiveDate,
    ) -> bool {
        let age = PlayerView::find_player_in_country(country, candidate.id)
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
    ) -> Option<BorrowerPlayingTime> {
        let first = u16::try_from((start - today).num_days()).ok()?;
        let candidate = ArrivalCandidate {
            id: player.player_id,
            position: player.position,
            roles: player.role_levels,
            level: player.skill_ability,
            age: player.age,
            nationality: player.nationality_country_id,
        };
        let brief = PlayerSquadStatus::FirstTeamSquadRotation;
        Self::read_during(
            country,
            buyer,
            candidate,
            brief,
            first..first.checked_add(365)?,
            today,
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
        let team = club.teams.main()?;
        let candidate = Self::assessed_candidate(club, candidate, date);
        let climate = team.share_climate(date, Some(club.philosophy.development_lean()));
        let term = ArrivalTerm {
            start: date.checked_add_days(Days::new(u64::from(days.start)))?,
            end: date.checked_add_days(Days::new(u64::from(days.end))),
        };
        let reserved = Self::reservations(country, buyer, candidate.id, date, term);
        let duration = days.end.checked_sub(days.start)?;
        let role =
            BorrowerPlayingTime::during(team, candidate, brief, date, &climate, days, &reserved)?;
        let expected_fixtures = f32::from(duration) / 7.0 * climate.fixtures_per_week;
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
    use crate::transfers::pipeline::ReportBasis;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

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
            let price = board.opportunity(observed, true, 0.0).unwrap();
            let terms = LoanPromise::terms(world, borrower.id, observed, true, end, date).unwrap();
            assert_eq!(price.away, terms.playing_time.unwrap().share);
            price.away
        };
        let unscouted = quote(&country);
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
    fn a_second_offer_cannot_promise_the_first_keepers_minutes_money_or_registration() {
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
            assert!(!ClubView::can_reserve_arrival(
                &country,
                2,
                12,
                Some(9),
                0.0
            ));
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
