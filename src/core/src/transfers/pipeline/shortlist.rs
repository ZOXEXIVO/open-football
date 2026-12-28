use crate::club::staff::DossierTuning;
use crate::club::staff::perception::AbilityEstimator;
use crate::r#match::engine::teamplay::coach::CoachCard;
use crate::transfers::pipeline::advice::RecommendationIntake;
use crate::transfers::pipeline::advice::report::{AdviceReport, AdviceSupport};
use crate::transfers::pipeline::{RecruitmentHorizon, ReportBasis};
use crate::transfers::scouting::recruitment::meeting::MeetingPass;
use crate::transfers::squad::development::DevelopmentCapacity;
use crate::transfers::view::player::PlayerView;
use chrono::NaiveDate;
use log::debug;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::club::BoardTransferProposal;
use crate::club::board::mandate::{FeeEnvelope, MandatePurpose, SigningMandate, TargetBelief};
use crate::club::board::{BoardDossierSummary, BoardTransferEconomics};
use crate::club::player::contract::contract::ClubLevelAnchor;
use crate::club::staff::Staff;
use crate::club::staff::StaffEventType;
use crate::club::staff::perception::PotentialEstimator;
use crate::transfers::ClubTransferPlan;
use crate::transfers::MarketMap;
use crate::transfers::ScoutMonitoringStatus;
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::fit::{SquadFitSnapshot, SquadRegistrationLimits};
use crate::transfers::gate::{MoveTerms, PursuitAction, TransferMovePlausibility};
use crate::transfers::market::TransferListing;
use crate::transfers::pipeline::{
    DetailedScoutingReport, FileReading, KnownPlayerMemory, PlayerSummary, ReportRiskFlag,
    ScoutingAssignment, ScoutingRecommendation, ShortlistCandidate, ShortlistCandidateStatus,
    TransferNeedReason, TransferRequest, TransferRequestStatus, TransferShortlist,
};
use crate::transfers::squad::plan::{MoneySlack, PlanningCadence};
use crate::transfers::value::PlayerValuationCalculator;
use crate::transfers::value::upgrade::UpgradeMath;
use crate::transfers::view::player::CountryPlayerLookup;
use crate::transfers::view::world::WorldPool;
use crate::{
    Club, Country, Person, PlayerFieldPositionGroup, PlayerPreferredFoot, StaffPosition, TeamType,
    TransferInterestSource, TransferInterestStage,
};
use std::cmp::Ordering;

struct ShortlistResult {
    club_id: u32,
    shortlist: TransferShortlist,
    request_id: u32,
    /// The gate's reading of each name on it.
    readings: Vec<(u32, FileReading)>,
}

/// Squad depth snapshot at the main team — used to weight shortlist scoring
/// so well-covered positions don't outrank real gaps.
struct PositionDepth {
    count: usize,
    max: usize,
    best_ability: u8,
}

impl PositionDepth {
    /// The club's main-team depth in `group`, or `None` when it has no
    /// main team.
    fn at(club: &Club, group: PlayerFieldPositionGroup, date: NaiveDate) -> Option<PositionDepth> {
        let main = club.teams.iter().find(|t| t.team_type == TeamType::Main)?;
        let max = group.ideal_squad_depth();
        let (count, best_ability) = main
            .players
            .iter()
            .filter(|p| p.position().position_group() == group)
            .map(|p| AbilityEstimator::level_on(p, date))
            .fold((0usize, 0u8), |(c, b), a| (c + 1, b.max(a)));
        Some(PositionDepth {
            count,
            max,
            best_ability,
        })
    }

    /// A multiplier applied to candidate score based on whether the club
    /// actually needs depth at this position. Surplus positions get scaled
    /// down; clear gaps get a small boost.
    fn weight_for(&self, candidate_ability: u8) -> f32 {
        if self.count == 0 {
            return 1.25;
        }
        if self.count >= self.max {
            // Surplus — only candidates clearly better than our best should
            // score well.
            let gap = candidate_ability as i16 - self.best_ability as i16;
            if gap >= 10 {
                0.95
            } else if gap >= 0 {
                0.7
            } else {
                0.4
            }
        } else {
            // Room to grow — moderate boost scaled by how thin we are.
            let fill = self.count as f32 / self.max as f32;
            1.0 + (1.0 - fill) * 0.2
        }
    }
}

/// What the board is told about a player it has never seen. Folded once per
/// country, because a proposal has to be weighed against numbers that are
/// not on the shortlist row.
#[derive(Clone, Copy)]
struct PlayerApprovalSnapshot {
    age: u8,
    ability: u8,
    /// Where on the pitch he plays, and the reputation of the league he
    /// plays it in. Both are facts about the deal the board is being
    /// asked to price, not about the player: the shirt decides what a
    /// point of improvement is worth, and the league decides how much of
    /// the headline number the board should believe.
    group: PlayerFieldPositionGroup,
    league_reputation: u16,
    potential: u8,
    /// Current annual wage — the best signal we have at shortlist
    /// stage for what the player would commit the club to.
    annual_salary: u32,
    /// Nationality country id, for the homegrown / domestic check.
    country_id: u32,
    injury_proneness: u8,
    world_reputation: i16,
}

/// One board hearing's verdict, staged so the whole read pass can finish
/// before anything mutates a club.
struct Decision {
    club_id: u32,
    request_id: u32,
    approved: bool,
    named_target: Option<u32>,
    satisfaction_delta: f32,
    loyalty_delta: i16,
    /// Lead scout id if the dossier surfaced one — used to fire
    /// a `BoardPresentation` event so the staff feed shows
    /// which scout took the dossier in front of the board.
    lead_scout_staff_id: Option<u32>,
}

/// The club-level numbers every proposal this club puts to its board is
/// weighed against — read once per club rather than once per shortlist.
#[derive(Clone, Copy)]
struct BoardClubFinances {
    remaining_transfer_budget: f64,
    squad_avg_ability: u8,
    committed_wages: f64,
    wage_budget: Option<f64>,
    league_country_id: u32,
    /// The buyer's own standing — what a point of improvement is worth
    /// here, and how far above the seller's football this club plays.
    rep_score: f32,
    league_reputation: u16,
}

/// The club a shortlist is built for: one account of it, and where it can
/// read the names it is offered.
struct ShortlistBuyer<'a> {
    development: Option<DevelopmentCapacity<'a>>,
    suitor: Suitor<'a>,
    world: WorldPool<'a>,
    market_map: &'a MarketMap,
}

impl<'a> ShortlistBuyer<'a> {
    /// A funded loan place can support a player who would fall below the owner's depth chart.
    fn can_place(
        &self,
        horizon: RecruitmentHorizon,
        man: &PlayerSummary,
        level: u8,
        ceiling: u8,
        confidence: f32,
        fee: f64,
        budget: f64,
    ) -> bool {
        if horizon != RecruitmentHorizon::Development
            || ceiling <= level
            || fee <= 0.0
            || budget < fee
        {
            return false;
        }
        let Some(capacity) = self.development.as_ref() else {
            return false;
        };
        let group = man.position_group;
        capacity.budget(
            group,
            man.age,
            level,
            man.nationality_country_id,
            confidence,
            fee,
            f64::from(man.salary),
        ) >= fee
            && (capacity.youth.place(group, man.age).is_some()
                || capacity
                    .destinations(group, level, man.nationality_country_id, man.salary, fee)
                    .any(|p| p.projected_share >= 0.5))
    }
}

/// The fixed inputs of one market fallback screen: the buying club, the
/// request being filled, and the squad-fit projection every listing is
/// judged against.
struct MarketScreen<'a> {
    country: &'a Country,
    club: &'a Club,
    player_lookup: &'a CountryPlayerLookup,
    date: NaiveDate,
    buyer: &'a ShortlistBuyer<'a>,
    request: &'a TransferRequest,
    fee_free_only: bool,
    fit: SquadFitSnapshot,
}

/// The fixed inputs of one assignment's report screen: everything that is
/// resolved once for the assignment rather than once per report.
struct ReportScreen<'a> {
    assignment: &'a ScoutingAssignment,
    country: &'a Country,
    player_lookup: &'a CountryPlayerLookup,
    date: NaiveDate,
    plan: &'a ClubTransferPlan,
    buyer: &'a ShortlistBuyer<'a>,
    budget_alloc: f64,
    depth: Option<PositionDepth>,
    manager: Option<&'a Staff>,
    fit: SquadFitSnapshot,
    wanted_foot: Option<PlayerPreferredFoot>,
}

/// Turning scouting reports and market rows into a ranked list, and putting the top name to the board.
pub struct ShortlistPass;

impl ShortlistPass {
    /// Score lift a candidate the club has been carrying on its year-round
    /// watchlist gets over a cold market find. Deliberately the same modest
    /// size as the recruitment-meeting endorsement: preparation should tilt
    /// a close call, not overrule a scout who has actually seen the player.
    const WATCHLIST_LIFT: f32 = 1.10;
    /// What the stronger foot a shirt asks for is worth between two men
    /// otherwise alike: a preference, never a bar.
    const FOOT_LIFT: f32 = 1.06;

    /// Value at or below which a club with no transfer budget can still
    /// take a player on: a token payment a board signs off out of running
    /// cash, not a transfer fee it has to find.
    const FEE_FREE_VALUE_CEILING: f64 = 50_000.0;
    /// Contract months at or below which the seller is in the last window
    /// where a fee is realistic at all — a deal at nominal money rather
    /// than losing him for nothing months later.
    const NEAR_EXPIRY_MONTHS: i16 = 6;

    /// Whether this candidate is within reach of the request's money.
    ///
    /// Normally that is the allocation the plan set aside. For a club with
    /// no allocation at all it becomes the fee-free market — nominal-value
    /// players and contracts about to expire — which is how clubs with no
    /// transfer budget recruit in reality.
    fn affordable_for_request(
        request: &TransferRequest,
        candidate: &PlayerSummary,
        fee_free_only: bool,
    ) -> bool {
        if !fee_free_only {
            return candidate.estimated_value <= request.budget_allocation * 2.0;
        }
        candidate.estimated_value <= Self::FEE_FREE_VALUE_CEILING
            || (candidate.contract_months_remaining > 0
                && candidate.contract_months_remaining <= Self::NEAR_EXPIRY_MONTHS)
    }

    // ============================================================
    // Step 5: Shortlist Building
    // ============================================================

    pub fn build_shortlists(
        country: &mut Country,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
    ) {
        // One country walk up front so the per-report / per-listing summary
        // resolutions below are hash probes instead of country scans.
        // Rosters don't change inside this pass (results apply at the end).
        let player_lookup = CountryPlayerLookup::build(country);

        // Pass 1 (PARALLEL): each club's shortlist build reads only the
        // country, the shared lookup, and its own plan — no RNG, no
        // mutation — so the clubs fan out across the pool. Ordered
        // collect + flatten keeps the applied sequence identical to the
        // serial scan.
        let country_ref: &Country = country;
        let results: Vec<ShortlistResult> = country_ref
            .clubs
            .par_iter()
            .map(|club| {
                Self::build_club_shortlists(
                    country_ref,
                    club,
                    &player_lookup,
                    world,
                    market_map,
                    date,
                )
            })
            .collect::<Vec<Vec<ShortlistResult>>>()
            .into_iter()
            .flatten()
            .collect();

        if !results.is_empty() {
            debug!("Transfer pipeline: built {} shortlists", results.len());
        }

        for result in results {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == result.club_id) {
                let plan = &mut club.transfer_plan;
                if !plan.open_shortlist(result.shortlist, &result.readings) {
                    continue;
                }
                if let Some(req) = plan
                    .transfer_requests
                    .iter_mut()
                    .find(|r| r.id == result.request_id)
                {
                    req.status = TransferRequestStatus::Shortlisted;
                }
            }
        }
    }

    /// The gate's reading of every name on a shortlist the pass built.
    fn readings(
        country: &Country,
        player_lookup: &CountryPlayerLookup,
        buyer: &ShortlistBuyer<'_>,
        shortlist: &TransferShortlist,
        unsolicited: bool,
        date: NaiveDate,
    ) -> Vec<(u32, FileReading)> {
        shortlist
            .candidates
            .iter()
            .filter_map(|c| {
                let summary = player_lookup
                    .find_summary(country, c.player_id, date)
                    .or_else(|| buyer.world.find(c.player_id))?;
                let reading = TransferMovePlausibility::read(
                    &buyer.suitor,
                    summary,
                    buyer
                        .suitor
                        .club
                        .transfer_plan
                        .scouting_terms(summary, unsolicited),
                    buyer.market_map,
                );
                Some((c.player_id, FileReading::of(&reading, date)))
            })
            .collect()
    }

    /// One club's shortlist build — pass 1 of [`Self::build_shortlists`],
    /// hoisted per club so the scan parallelizes. Strictly read-only;
    /// the staged shortlists are applied by the caller in club order.
    fn build_club_shortlists(
        country: &Country,
        club: &Club,
        player_lookup: &CountryPlayerLookup,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
    ) -> Vec<ShortlistResult> {
        let mut results: Vec<ShortlistResult> = Vec::new();
        {
            let plan = &club.transfer_plan;
            let existing_shortlist_request_ids: Vec<u32> = plan
                .shortlists
                .iter()
                .map(|s| s.transfer_request_id)
                .collect();
            // A scouted name can still qualify for a funded request in
            // another state. All other routes require an open request.
            if !plan.transfer_requests.iter().any(|request| {
                !existing_shortlist_request_ids.contains(&request.id)
                    && (matches!(
                        request.status,
                        TransferRequestStatus::Pending | TransferRequestStatus::ScoutingActive
                    ) || request.budget_allocation > 0.0
                        && plan.scouting_assignments.iter().any(|a| {
                            a.transfer_request_id == request.id
                                && (a.completed || a.reports_produced > 0)
                        }))
            }) {
                return results;
            }
            let buyer = ShortlistBuyer {
                development: plan
                    .transfer_requests
                    .iter()
                    .any(|r| {
                        r.horizon() == RecruitmentHorizon::Development
                            && r.budget_allocation > 0.0
                            && !matches!(
                                r.status,
                                TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
                            )
                    })
                    .then(|| DevelopmentCapacity::in_country(club, country, None, date)),
                suitor: Suitor::of(country, club, date),
                world,
                market_map,
            };

            Self::shortlists_from_names_behind(
                country,
                player_lookup,
                club,
                date,
                plan,
                &buyer,
                &existing_shortlist_request_ids,
                &mut results,
            );

            Self::shortlists_from_scouting(
                country,
                club,
                player_lookup,
                date,
                plan,
                &buyer,
                &existing_shortlist_request_ids,
                &mut results,
            );

            Self::shortlists_from_market(
                country,
                club,
                player_lookup,
                date,
                plan,
                &buyer,
                &existing_shortlist_request_ids,
                &mut results,
            );
        }
        results
    }

    /// Board-approval pass. Runs right after shortlists are built. For
    /// each shortlist whose top candidate clearly blows past the allocated
    /// budget, or that clashes with the chairman's financial stance, the
    /// board quietly vetoes — status goes to Abandoned, chairman_loyalty
    /// drifts down, and the manager takes a job_satisfaction hit. Named
    /// targets that DO pass the filter get `board_approved = Some(true)`
    /// so the downstream negotiation pipeline can pin them as priority #1.
    /// Rough resale projection at the end of a standard deal. A buy-low /
    /// sell-high heuristic: younger players with growth headroom (potential
    /// above current ability) hold or grow their value, while ageing
    /// signings depreciate. Deliberately simple — the board only uses it to
    /// gauge whether a deal is sound for a resale-driven owner.
    fn project_resale(fee: f64, age: u8, ability: u8, potential: u8) -> f64 {
        let age_factor = (1.15 - (f64::from(age) - 23.0).max(0.0) * 0.073).clamp(0.25, 1.15);
        // Unrealised potential adds upside; a maxed-out player has none.
        let growth = ((potential as f32 - ability as f32) / 50.0).clamp(0.0, 1.0) as f64;
        fee * age_factor * (0.85 + growth * 0.4)
    }

    pub fn evaluate_board_approvals(country: &mut Country, date: NaiveDate) {
        RecommendationIntake::review_legacy(
            country,
            WorldPool::empty(),
            &MarketMap::default(),
            date,
        );
        let mut decisions: Vec<Decision> = Vec::new();

        let player_snapshots = Self::snapshot_players(country, date);

        Self::review_shortlists(country, &player_snapshots, date, &mut decisions);

        // Board-approved pursuits go public in the rumour mill after the
        // drain below — collected first because the drain holds a mutable
        // borrow on the buying club while the target lives elsewhere.
        let mut approved_targets: Vec<(u32, u32)> = Vec::new();

        for d in &decisions {
            if d.approved
                && let Some(player_id) = d.named_target
            {
                approved_targets.push((d.club_id, player_id));
            }
        }

        Self::apply_board_decisions(country, decisions);

        Self::leak_approved_pursuits(country, date, approved_targets);
    }

    /// A replacement search for a shirt the desk was already keeping names
    /// behind starts from those names: the files are the observation a new
    /// search would otherwise wait weeks for.
    #[allow(clippy::too_many_arguments)]
    fn shortlists_from_names_behind(
        country: &Country,
        player_lookup: &CountryPlayerLookup,
        club: &Club,
        date: NaiveDate,
        plan: &ClubTransferPlan,
        buyer: &ShortlistBuyer<'_>,
        existing_shortlist_request_ids: &[u32],
        results: &mut Vec<ShortlistResult>,
    ) {
        for request in plan.transfer_requests.iter().filter(|r| {
            r.reason == TransferNeedReason::Replacement
                && r.budget_allocation > 0.0
                && matches!(
                    r.status,
                    TransferRequestStatus::Pending | TransferRequestStatus::ScoutingActive
                )
                && !existing_shortlist_request_ids.contains(&r.id)
        }) {
            let mut candidates: Vec<ShortlistCandidate> = plan
                .watchlist
                .iter()
                .filter(|e| e.slot_position == request.position && !e.is_loan)
                .filter(|e| e.believed_ability >= request.min_ability)
                .filter(|e| e.estimated_value <= request.budget_allocation * 2.0)
                .filter(|e| !plan.is_rejected(e.player_id, date))
                .map(|e| ShortlistCandidate {
                    basis: None,
                    player_id: e.player_id,
                    score: e.score,
                    estimated_fee: e.estimated_value,
                    status: ShortlistCandidateStatus::Available,
                })
                .collect();
            if candidates.is_empty() {
                continue;
            }
            candidates.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));
            candidates.truncate(10);
            let shortlist = TransferShortlist::new(request.id, request.budget_allocation)
                .with_candidates(candidates);
            results.push(ShortlistResult {
                club_id: club.id,
                readings: Self::readings(country, player_lookup, buyer, &shortlist, true, date),
                shortlist,
                request_id: request.id,
            });
        }
    }

    /// One shortlist per scouting assignment that has produced a report.
    #[allow(clippy::too_many_arguments)]
    fn shortlists_from_scouting(
        country: &Country,
        club: &Club,
        player_lookup: &CountryPlayerLookup,
        date: NaiveDate,
        plan: &ClubTransferPlan,
        buyer: &ShortlistBuyer<'_>,
        existing_shortlist_request_ids: &[u32],
        results: &mut Vec<ShortlistResult>,
    ) {
        // Use assignments that have produced at least one report,
        // not just fully completed ones. This prevents the pipeline
        // from stalling when scouts can only find 1 viable candidate.
        let completed_assignments: Vec<&ScoutingAssignment> = plan
            .scouting_assignments
            .iter()
            .filter(|a| a.completed || a.reports_produced > 0)
            .collect();

        for assignment in completed_assignments {
            if existing_shortlist_request_ids.contains(&assignment.transfer_request_id)
                || results
                    .iter()
                    .any(|r| r.club_id == club.id && r.request_id == assignment.transfer_request_id)
            {
                continue;
            }

            let request = plan
                .transfer_requests
                .iter()
                .find(|r| r.id == assignment.transfer_request_id);
            let budget_alloc = request.map(|r| r.budget_allocation).unwrap_or(0.0);

            // Zero-allocation requests are the free-agent matcher's
            // exclusive territory (empty-squad, SquadPadding, and
            // dry-pot Critical gaps all emit them for exactly that
            // purpose). Treating zero as "unlimited" here let a
            // broke club shortlist arbitrarily expensive scouted
            // targets that could only die at the budget reservation.
            if budget_alloc <= 0.0 {
                continue;
            }

            let mut active = FxHashSet::default();
            let reports: Vec<&DetailedScoutingReport> = plan
                .scouting_reports
                .iter()
                .rev()
                .filter(|r| r.assignment_id == assignment.id && active.insert(r.player_id))
                .collect();

            if reports.is_empty() {
                continue;
            }

            let candidates = Self::score_reported_candidates(
                country,
                club,
                player_lookup,
                date,
                plan,
                buyer,
                assignment,
                budget_alloc,
                &reports,
            );

            if !candidates.is_empty() {
                let shortlist =
                    TransferShortlist::new(assignment.transfer_request_id, budget_alloc)
                        .with_candidates(candidates);

                results.push(ShortlistResult {
                    club_id: club.id,
                    readings: Self::readings(country, player_lookup, buyer, &shortlist, true, date),
                    shortlist,
                    request_id: assignment.transfer_request_id,
                });
            }
        }
    }

    /// Market shortlist: for any request without one, build it directly from
    /// market listings. This keeps transfers flowing while scouts work on
    /// deeper evaluations in parallel.
    #[allow(clippy::too_many_arguments)]
    fn shortlists_from_market(
        country: &Country,
        club: &Club,
        player_lookup: &CountryPlayerLookup,
        date: NaiveDate,
        plan: &ClubTransferPlan,
        buyer: &ShortlistBuyer<'_>,
        existing_shortlist_request_ids: &[u32],
        results: &mut Vec<ShortlistResult>,
    ) {
        // Market shortlist: for any request without a shortlist, also try building
        // one directly from market listings. This keeps transfers flowing while
        // scouts work on deeper evaluations in parallel.
        for request in &plan.transfer_requests {
            if request.status != TransferRequestStatus::Pending
                && request.status != TransferRequestStatus::ScoutingActive
            {
                continue;
            }
            // Emergency depth requests are serviced exclusively by the
            // free-agent matcher.
            if request.is_emergency_free_agent_depth() {
                continue;
            }
            // A request with no allocation belongs to a club that
            // cannot pay a FEE — not one that has stopped recruiting.
            // Such a club still shops, it just shops where fees aren't
            // charged: players listed for a token sum and contracts
            // about to run out. Skipping the pass outright meant a
            // loss-making club could not open a negotiation for anyone
            // at any price, including a player available for nothing,
            // which is the opposite of how clubs in that position
            // actually behave.
            let fee_free_only = request.budget_allocation <= 0.0;
            if existing_shortlist_request_ids.contains(&request.id) {
                continue;
            }
            // Skip if we already built a shortlist from scouting reports above
            if results
                .iter()
                .any(|r| r.club_id == club.id && r.request_id == request.id)
            {
                continue;
            }

            let fit = SquadFitSnapshot::build(
                club,
                request.position.position_group(),
                date,
                SquadRegistrationLimits::new(country.id, &country.regulations),
            );
            let screen = MarketScreen {
                country,
                club,
                player_lookup,
                date,
                buyer,
                request,
                fee_free_only,
                fit,
            };
            let mut market_candidates: Vec<ShortlistCandidate> = country
                .transfer_market
                .get_available_listings()
                .iter()
                .filter(|l| l.club_id != club.id)
                .filter(|l| l.is_seller_advertised())
                // Recruitment-meeting rejections blocklist this player
                // for 6 months — the market fallback used to re-insert
                // him the week after the meeting voted him down.
                .filter(|l| !plan.is_rejected(l.player_id, date))
                .filter_map(|l| screen.candidate(l))
                .collect();

            market_candidates
                .sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));
            market_candidates.truncate(5);

            if !market_candidates.is_empty() {
                let shortlist = TransferShortlist::new(request.id, request.budget_allocation)
                    .with_candidates(market_candidates);

                results.push(ShortlistResult {
                    club_id: club.id,
                    readings: Self::readings(
                        country,
                        player_lookup,
                        buyer,
                        &shortlist,
                        false,
                        date,
                    ),
                    shortlist,
                    request_id: request.id,
                });
            }
        }
    }

    /// Grade one assignment's reports into a ranked ten. Everything that can
    /// veto a name outright — surplus on arrival, unregistrable, implausible —
    /// runs before the scoring; everything that only shades the club's
    /// enthusiasm is a multiplier on top of the base read.
    #[allow(clippy::too_many_arguments)]
    fn score_reported_candidates(
        country: &Country,
        club: &Club,
        player_lookup: &CountryPlayerLookup,
        date: NaiveDate,
        plan: &ClubTransferPlan,
        buyer: &ShortlistBuyer<'_>,
        assignment: &ScoutingAssignment,
        budget_alloc: f64,
        reports: &[&DetailedScoutingReport],
    ) -> Vec<ShortlistCandidate> {
        let depth = PositionDepth::at(club, assignment.target_position.position_group(), date);
        // What the man in the dugout makes of each name, where he has
        // worked with him before. Read once for the whole assignment: the
        // dossier lookup is a binary search but the head-coach resolution
        // walks the staff list, and there is no reason to do it per report.
        let manager = club.teams.main().map(|team| team.staffs.head_coach());
        let fit = SquadFitSnapshot::build(
            club,
            assignment.target_position.position_group(),
            date,
            SquadRegistrationLimits::new(country.id, &country.regulations),
        );

        let wanted_foot = plan
            .transfer_requests
            .iter()
            .find(|request| request.id == assignment.transfer_request_id)
            .and_then(|request| request.preferred_foot);

        let screen = ReportScreen {
            assignment,
            country,
            player_lookup,
            date,
            plan,
            buyer,
            budget_alloc,
            depth,
            manager,
            fit,
            wanted_foot,
        };

        let mut candidates: Vec<ShortlistCandidate> = reports
            .iter()
            .filter_map(|r| screen.candidate(r))
            .map(|(r, plausibility_mult)| screen.score(&r, plausibility_mult))
            .collect();

        candidates.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));
        candidates.truncate(10);

        candidates
    }

    /// One walk over every roster in the country, so a board hearing does not
    /// have to go looking for the man it is being asked to buy.
    fn snapshot_players(
        country: &Country,
        date: NaiveDate,
    ) -> FxHashMap<u32, PlayerApprovalSnapshot> {
        let mut player_snapshots: FxHashMap<u32, PlayerApprovalSnapshot> = FxHashMap::default();
        let league_reps: FxHashMap<u32, u16> = country
            .clubs
            .iter()
            .map(|c| {
                (
                    c.id,
                    PlayerValuationCalculator::seller_context(country, c).0,
                )
            })
            .collect();

        for club in &country.clubs {
            for team in &club.teams.teams {
                for player in &team.players.players {
                    player_snapshots.insert(
                        player.id,
                        PlayerApprovalSnapshot {
                            age: player.age(date),
                            ability: AbilityEstimator::level_on(player, date),
                            group: player.position().position_group(),
                            league_reputation: league_reps.get(&club.id).copied().unwrap_or(0),
                            // Board approvals read the observable ceiling
                            // — hidden biological PA stays hidden.
                            potential: PotentialEstimator::observable_ceiling(player, date),
                            annual_salary: player.contract.as_ref().map(|c| c.salary).unwrap_or(0),
                            country_id: player.country_id,
                            injury_proneness: player.player_attributes.injury_proneness,
                            world_reputation: player.player_attributes.world_reputation,
                        },
                    );
                }
            }
        }

        player_snapshots
    }

    /// Every club's open shortlists, put in front of its own board. Read-only:
    /// each hearing is staged as a [`Decision`] and applied afterwards.
    fn review_shortlists(
        country: &Country,
        player_snapshots: &FxHashMap<u32, PlayerApprovalSnapshot>,
        date: NaiveDate,
        decisions: &mut Vec<Decision>,
    ) {
        let league_country_id = country.id;
        let days_left_frac = PlanningCadence::deadline_window(country, date).days_left_fraction();
        for club in &country.clubs {
            let plan = &club.transfer_plan;
            let finances = BoardClubFinances {
                remaining_transfer_budget: club
                    .finance
                    .transfer_budget
                    .as_ref()
                    .map(|b| b.amount)
                    .unwrap_or(plan.total_budget),
                squad_avg_ability: club
                    .teams
                    .main()
                    .map(|t| AbilityEstimator::squad_level(&t.players, date))
                    .unwrap_or(0),
                // Wage-budget headroom for the economics dossier: the board’s
                // wage mandate (season target) minus what the club already pays.
                // `None` when no target has been set yet (test fixtures / cold
                // start) — the dossier then treats wages as neutral.
                committed_wages: club
                    .teams
                    .iter()
                    .map(|t| t.get_annual_salary() as f64)
                    .sum(),
                wage_budget: club
                    .board
                    .season_targets
                    .as_ref()
                    .map(|t| t.wage_budget.max(0) as f64),
                league_country_id,
                rep_score: club
                    .teams
                    .main()
                    .map(|t| t.reputation.overall_score())
                    .unwrap_or(0.0),
                league_reputation: PlayerValuationCalculator::seller_context(country, club).0,
            };

            for shortlist in &plan.shortlists {
                // The candidate currently being pursued — not permanently
                // the first name on the list. A veto advances the pursuit
                // index so the club moves down its own shortlist; reading
                // `first()` regardless would put the same rejected player
                // back in front of the board every week until the list ran
                // out, which is neither a decision nor a recruitment.
                let Some(top) = shortlist.candidates.get(shortlist.current_pursuit_index) else {
                    continue;
                };
                let req = match plan
                    .transfer_requests
                    .iter()
                    .find(|r| r.id == shortlist.transfer_request_id)
                {
                    Some(r)
                        if r.board_approved.is_none()
                            || r.named_target != Some(top.player_id)
                            || r.reason == TransferNeedReason::StaffRecommendation =>
                    {
                        r
                    }
                    _ => continue,
                };
                if req.status != TransferRequestStatus::Shortlisted {
                    continue;
                }

                let alloc = req.budget_allocation.max(1.0);
                let fee = top.estimated_fee;

                let (mut proposal, lead_scout_id) = Self::board_proposal(
                    club,
                    req,
                    top,
                    fee,
                    alloc,
                    finances,
                    player_snapshots,
                    date,
                    days_left_frac,
                );
                proposal.advice_support = AdviceReport::support(country, club, req, top, date);
                let board_decision = club.board.hear(&proposal);
                log::debug!(target: "recruitment_census",
                    "hearing day={date} buyer={} player={} request={} decision={board_decision:?} reason={}",
                    club.id, top.player_id, req.id, req.reason.as_signing_reason_key());
                decisions.push(Decision {
                    club_id: club.id,
                    request_id: req.id,
                    approved: board_decision.is_approved(),
                    named_target: Some(top.player_id),
                    satisfaction_delta: board_decision.manager_satisfaction_delta(&req.priority),
                    loyalty_delta: board_decision.loyalty_delta(&req.priority),
                    lead_scout_staff_id: lead_scout_id,
                });
            }
        }
    }

    /// Commit the hearings: pin the named target or move the club down its
    /// own list, drift the chairman-manager bond, and tell the scout who took
    /// the dossier in how it went.
    fn apply_board_decisions(country: &mut Country, decisions: Vec<Decision>) {
        for d in decisions {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == d.club_id) {
                if let Some(req) = club
                    .transfer_plan
                    .transfer_requests
                    .iter_mut()
                    .find(|r| r.id == d.request_id)
                {
                    req.named_target = d.named_target;
                    if d.approved {
                        req.board_approved = Some(true);
                    } else {
                        // The board vetoed THIS target — usually on price
                        // or on the wage it would add — not the squad need
                        // behind it. Abandoning the whole request treated
                        // one refusal as a verdict on the position, so a
                        // club knocked back over an expensive first choice
                        // stopped looking at that position for the rest of
                        // the window and never asked about the cheaper
                        // names its own scouts had already filed. Real
                        // recruitment moves down the list. The request stays
                        // live with the vetoed candidate dropped; only an
                        // exhausted shortlist ends it.
                        let exhausted = club
                            .transfer_plan
                            .shortlists
                            .iter_mut()
                            .find(|s| s.transfer_request_id == d.request_id)
                            .map(|shortlist| {
                                shortlist.advance_to_next();
                                shortlist.all_exhausted()
                            })
                            .unwrap_or(true);
                        // A need the club has already failed to fill goes back
                        // to the market rather than closing, exactly as it
                        // does when a negotiation runs the list dry: one
                        // board refusal on the last remaining name is not a
                        // reason to stop needing a centre-forward. The count
                        // is capped, so the retry loop terminates and the
                        // search is picked up by the next squad evaluation.
                        if exhausted && !req.escalation.reopens_on_exhaustion() {
                            req.board_approved = Some(false);
                            req.status = TransferRequestStatus::Abandoned;
                        } else if exhausted {
                            req.board_approved = None;
                            req.status = TransferRequestStatus::Pending;
                        } else {
                            // Cleared so the next candidate gets its own
                            // hearing rather than inheriting this verdict.
                            req.board_approved = None;
                            req.status = TransferRequestStatus::Shortlisted;
                        }
                    }
                }

                // Fire the manager hit/boost + loyalty drift once per board review.
                if d.loyalty_delta != 0 {
                    let cur = club.board.chairman.manager_loyalty as i16;
                    club.board.chairman.manager_loyalty =
                        (cur + d.loyalty_delta).clamp(0, 100) as u8;
                }
                if d.satisfaction_delta.abs() > 0.01
                    && let Some(main_team) = club.teams.main_mut()
                    && let Some(mgr) = main_team
                        .staffs
                        .find_mut_by_position(StaffPosition::Manager)
                {
                    mgr.job_satisfaction =
                        (mgr.job_satisfaction + d.satisfaction_delta).clamp(0.0, 100.0);
                }
                // Surface a BoardPresentation event on the lead scout
                // so the staff page reflects who took the dossier in
                // front of the board.
                if let Some(scout_id) = d.lead_scout_staff_id {
                    for team in &mut club.teams.teams {
                        if let Some(staff) = team.staffs.find_mut(scout_id) {
                            staff.add_event(StaffEventType::BoardPresentation);
                            break;
                        }
                    }
                }
                // If approved, advance the monitoring rows for the
                // signed target so subsequent ticks see Negotiating
                // status rather than PromotedToShortlist.
                if d.approved
                    && let Some(player_id) = d.named_target
                {
                    club.transfer_plan.set_monitoring_status_for_player(
                        player_id,
                        ScoutMonitoringStatus::Negotiating,
                    );
                }
                // Vetoed targets fall back to monitoring — scouts
                // keep an eye but downstream pursuit halts.
                if !d.approved
                    && let Some(player_id) = d.named_target
                {
                    club.transfer_plan
                        .resume_watching(player_id, ScoutMonitoringStatus::PromotedToShortlist);
                }
            }
        }
    }

    /// The rumour mill: a board-approved pursuit leaks.
    fn leak_approved_pursuits(
        country: &mut Country,
        date: NaiveDate,
        approved_targets: Vec<(u32, u32)>,
    ) {
        // The rumour mill: a board-approved pursuit leaks. With the
        // target's contract running down the story is the agent drumming
        // up the move (leverage); otherwise the press pick up the
        // shortlisting. Domestic targets only — a foreign target's beat
        // arrives with the concrete cross-border approach.
        for (buyer_club_id, player_id) in approved_targets {
            let months_remaining = PlayerView::find_player_in_country(country, player_id)
                .and_then(|p| p.contract.as_ref())
                .map(|c| ((c.expiration - date).num_days() / 30) as i32);
            let (stage, source) = match months_remaining {
                Some(m) if m <= 12 => (
                    TransferInterestStage::AgentSoundingOut,
                    TransferInterestSource::AgentLeak,
                ),
                _ => (
                    TransferInterestStage::Shortlisted,
                    TransferInterestSource::LocalPress,
                ),
            };
            let signal =
                PlayerView::local_interest_signal(country, buyer_club_id, player_id, stage, source);
            if let Some(sig) = signal {
                for club in &mut country.clubs {
                    for team in club.teams.iter_mut() {
                        if let Some(player) = team.players.find_mut(player_id) {
                            player.on_transfer_interest_signal(&sig);
                        }
                    }
                }
            }
        }
    }

    /// What the board is actually handed: the scouting dossier behind the
    /// name, the economics of paying for him, and the proposal itself.
    /// Returns the lead scout alongside it, so the staff feed can show who
    /// took the dossier in.
    #[allow(clippy::too_many_arguments)]
    fn board_proposal(
        club: &Club,
        req: &TransferRequest,
        top: &ShortlistCandidate,
        fee: f64,
        alloc: f64,
        finances: BoardClubFinances,
        player_snapshots: &FxHashMap<u32, PlayerApprovalSnapshot>,
        date: NaiveDate,
        days_left_frac: f32,
    ) -> (BoardTransferProposal, Option<u32>) {
        let plan = &club.transfer_plan;

        // Veto rules live on the board so chairman temperament,
        // confidence, and long-term vision stay in one domain.
        // Pull a dossier off the recruitment-meeting state if
        // any scouts have been monitoring this candidate; the
        // board uses it to relax/tighten tolerance.
        let (dossier_summary, lead_scout_id) = Self::board_file(plan, req, top);

        let snapshot = player_snapshots.get(&top.player_id).copied();
        // A FOREIGN target appears on no roster in this country, so
        // the snapshot walk above cannot see him and the board was
        // handed a proposal with no age, no ability and no
        // economics — precisely on the biggest and least reversible
        // purchases a club makes. The club's own institutional
        // memory of him is the honest substitute: it is what its
        // scouts believe, which is all a board ever has.
        let foreign_memory = if snapshot.is_none() {
            plan.known_players
                .iter()
                .find(|m| m.player_id == top.player_id)
        } else {
            None
        };

        // Build the economics dossier from real data where we have
        // it, leaving genuinely unavailable signals neutral rather
        // than invented (a bad proxy is worse than a neutral 0).
        let economics =
            Self::proposal_economics(snapshot, fee, finances, dossier_summary.is_some());

        // What the club says it is buying him FOR, and what its own board
        // says that purpose is worth. A hearing that knows only the fee and
        // the allocation cannot tell a starter from an heir, which is how a
        // bench purpose came to carry a starter's fee.
        let (mandate, envelope) = Self::mandate_and_envelope(
            club,
            req,
            snapshot,
            foreign_memory,
            dossier_summary,
            finances,
            date,
            alloc,
            days_left_frac,
        );

        let proposal = BoardTransferProposal {
            advice_support: AdviceSupport::NotAdvised,
            fee,
            mandate,
            envelope,
            allocated_budget: alloc,
            remaining_transfer_budget: finances.remaining_transfer_budget,
            priority: req.priority.clone(),
            reason: req.reason.clone(),
            player_age: snapshot
                .map(|s| s.age)
                .or_else(|| foreign_memory.map(|m| m.age)),
            player_ability: snapshot
                .map(|s| s.ability)
                .or_else(|| foreign_memory.map(|m| m.assessed_ability)),
            squad_avg_ability: finances.squad_avg_ability,
            shortlist_score: top.score,
            dossier: dossier_summary,
            economics,
        };

        (proposal, lead_scout_id)
    }

    /// The recruitment meeting's dossier summary and the scout who filed the
    /// most confident observation of him.
    fn board_file(
        plan: &ClubTransferPlan,
        req: &TransferRequest,
        top: &ShortlistCandidate,
    ) -> (Option<BoardDossierSummary>, Option<u32>) {
        let dossier = MeetingPass::build_board_dossier(plan, top.player_id, req.id);
        let lead_scout_id = plan
            .scout_monitoring
            .iter()
            .filter(|m| m.player_id == top.player_id)
            .max_by(|a, b| {
                a.confidence
                    .partial_cmp(&b.confidence)
                    .unwrap_or(Ordering::Equal)
            })
            .map(|m| m.scout_staff_id);
        let dossier_summary = if dossier.scout_votes > 0 || dossier.matches_watched > 0 {
            Some(BoardDossierSummary {
                scout_votes: dossier.scout_votes,
                chief_scout_support: dossier.chief_scout_support,
                avg_confidence: dossier.avg_confidence,
                avg_role_fit: dossier.avg_role_fit,
                risk_flag_count: dossier.risk_flag_count,
                consensus_score: dossier.consensus_score,
                data_support: dossier.data_support,
                matches_watched: dossier.matches_watched,
            })
        } else {
            None
        };
        (dossier_summary, lead_scout_id)
    }

    /// The wage, resale and homegrown economics the board weighs the fee
    /// against. `None` when the target appears on no domestic roster.
    fn proposal_economics(
        snapshot: Option<PlayerApprovalSnapshot>,
        fee: f64,
        finances: BoardClubFinances,
        manager_priority: bool,
    ) -> Option<BoardTransferEconomics> {
        snapshot.map(|s| {
            let wage_impact = s.annual_salary as f64;
            // Headroom = wage mandate − committed wages. With no
            // mandate set we leave it equal to the impact, so the
            // board's wage-breach rule stays neutral.
            let headroom = finances
                .wage_budget
                .map(|wb| (wb - finances.committed_wages).max(0.0))
                .unwrap_or(wage_impact);
            BoardTransferEconomics {
                wage_impact_annual: wage_impact,
                wage_budget_headroom: headroom,
                // Agent fee isn't modelled at this stage.
                agent_fee: 0.0,
                // Standard projection length; real terms are agreed
                // later in negotiation.
                contract_length_years: 4,
                resale_projection: Self::project_resale(fee, s.age, s.ability, s.potential),
                // No discipline/professionalism signal sourced yet.
                professionalism_risk: 0.0,
                homegrown_fit: s.country_id == finances.league_country_id,
                injury_risk: (s.injury_proneness as f32 / 20.0).clamp(0.0, 1.0),
                commercial_value: (s.world_reputation as f32 / 10_000.0).clamp(0.0, 1.0),
                manager_priority,
            }
        })
    }

    /// The mandate the signing is made under and the fee envelope the board
    /// is willing to fund for that purpose.
    #[allow(clippy::too_many_arguments)]
    fn mandate_and_envelope(
        club: &Club,
        req: &TransferRequest,
        snapshot: Option<PlayerApprovalSnapshot>,
        foreign_memory: Option<&KnownPlayerMemory>,
        dossier_summary: Option<BoardDossierSummary>,
        finances: BoardClubFinances,
        date: NaiveDate,
        alloc: f64,
        days_left_frac: f32,
    ) -> (SigningMandate, FeeEnvelope) {
        let plan = &club.transfer_plan;
        let slot = plan.brief.as_ref().and_then(|b| b.for_request(req));
        let group = snapshot
            .map(|s| s.group)
            .unwrap_or(req.position.position_group());
        let age = snapshot
            .map(|s| s.age)
            .or_else(|| foreign_memory.map(|m| m.age))
            .unwrap_or(24);
        let mandate = SigningMandate::new(
            MandatePurpose::from_request(req, slot, date),
            group,
            age,
            date,
            club.board.mandate_author(),
        );
        let believed_level = snapshot
            .map(|s| s.ability)
            .or_else(|| foreign_memory.map(|m| m.assessed_ability))
            .unwrap_or(0) as f32;
        let seller_league = snapshot
            .map(|s| s.league_reputation)
            .unwrap_or(finances.league_reputation);
        let envelope = club.board.fee_envelope(
            &mandate,
            &TargetBelief {
                group,
                tier: req.tier,
                believed_level,
                incumbent_level: slot.map(|s| s.incumbent_level as f32).unwrap_or_else(|| {
                    UpgradeMath::incumbent_level(club, req.position, Some(req), date)
                }),
                replacement_level: ClubLevelAnchor::for_reputation(finances.rep_score)
                    .rotation_floor(group) as f32,
                believed_ceiling: snapshot
                    .map(|s| s.potential)
                    .or_else(|| foreign_memory.map(|m| m.assessed_potential))
                    .unwrap_or(0) as f32,
                league_gap: ((finances.league_reputation as f32 - seller_league as f32) / 10_000.0)
                    .clamp(0.0, 1.0),
                confidence: dossier_summary
                    .map(|d| d.avg_confidence)
                    .or_else(|| foreign_memory.map(|m| m.confidence))
                    .unwrap_or(0.0),
                age,
                annual_wage: snapshot.map(|s| s.annual_salary as f64).unwrap_or(0.0),
            },
            &MoneySlack::of(club, date, alloc, 0.0),
            alloc,
            days_left_frac,
        );
        (mandate, envelope)
    }
}

impl MarketScreen<'_> {
    /// One listing, if it survives the squad-fit, age-band, affordability and
    /// plausibility gates, scored for this request.
    fn candidate(&self, listing: &TransferListing) -> Option<ShortlistCandidate> {
        let p = self
            .player_lookup
            .find_summary(self.country, listing.player_id, self.date)?;
        // Squad-fit veto — same surplus-on-arrival
        // projection as the scouted path, with the
        // ceiling read the way scouts do (observable
        // growth estimate, never hidden PA).
        let assessment = p.role(self.request.position, self.request.duty);
        let candidate = assessment.for_shirt()?;
        let est_potential = assessment.projection().map_or(0, |r| r.level.round() as u8);
        let assessed_level = candidate.level.round() as u8;
        let horizon = self.request.horizon();
        let level = horizon.assess(assessment);
        let forecast_confidence = assessment.projection().map_or(0.0, |p| p.confidence);
        if self
            .fit
            .surplus_for(horizon, assessed_level, est_potential, forecast_confidence)
            && !self.buyer.can_place(
                horizon,
                p,
                assessed_level,
                est_potential,
                forecast_confidence,
                p.estimated_value,
                self.request.budget_allocation,
            )
        {
            return None;
        }
        if self.fit.would_be_unregistrable(p.nationality_country_id) {
            return None;
        }
        if !p
            .coverage
            .covers_group(self.request.position.position_group())
            || level < f32::from(self.request.min_ability)
            || !ShortlistPass::affordable_for_request(self.request, p, self.fee_free_only)
        {
            return None;
        }

        let reading = TransferMovePlausibility::read(
            &self.buyer.suitor,
            p,
            MoveTerms::purchase(false),
            self.buyer.market_map,
        );
        if !reading.reaches(PursuitAction::FillNow.needs()) {
            return None;
        }
        let plausibility_mult = reading.adjustment.shortlist_score_multiplier;
        let rival_penalty = if self.club.is_rival(listing.club_id) {
            0.75
        } else {
            1.0
        };
        let budget_fit = if self.request.budget_allocation > 0.0 {
            (1.0 - (p.estimated_value / self.request.budget_allocation).min(1.2) as f32 * 0.35)
                .clamp(0.55, 1.15)
        } else {
            0.9
        };
        Some(ShortlistCandidate {
            basis: None,
            player_id: p.player_id,
            score: (level / 200.0 + 0.035 * p.experience.recognition())
                * self.request.age_preference(p.age)
                * budget_fit
                * rival_penalty
                * plausibility_mult,
            estimated_fee: p.estimated_value,
            status: ShortlistCandidateStatus::Available,
        })
    }
}

impl ReportScreen<'_> {
    /// One report, if it survives the plausibility, squad-fit and manager
    /// vetoes, with the multipliers that are not part of the score itself.
    fn candidate(&self, report: &DetailedScoutingReport) -> Option<(DetailedScoutingReport, f32)> {
        // Plausibility veto — drop HardReject candidates
        // before scoring so they never become shortlist
        // entries. Soft Allow adjustments dampen score.
        // A report on a man who cannot be read shortlists nothing.
        let summary = self
            .player_lookup
            .find_summary(self.country, report.player_id, self.date)
            .or_else(|| self.buyer.world.find(report.player_id))?;
        let mut report = report.clone();
        report.estimated_value = summary.estimated_value;
        if report.estimated_value > self.budget_alloc * 2.0 {
            return None;
        }
        let job = self.assignment;
        if summary.loan.is_some() && job.horizon == RecruitmentHorizon::Immediate {
            return None;
        }
        if let Some(basis) = &report.basis
            && basis.duty != job.duty
        {
            return None;
        }
        if report.basis.as_ref().is_none_or(|b| b.evidence.is_none()) {
            let role = summary.role(job.target_position, job.duty);
            let current = role.for_shirt()?;
            let source = summary.experience.sample()?.clone();
            report.assessed_ability = current.level.round() as u8;
            report.assessed_potential = role.projection().map_or(0, |r| r.level.round() as u8);
            report.confidence = current.confidence;
            report.role_fit = job.role_fit(role);
            report.basis = Some(ReportBasis::for_assignment(
                job,
                job.scout_staff_id,
                self.date,
                Some(source),
                false,
                role,
            ));
        }
        // Squad-fit veto — the scout's own assessed numbers
        // say this player would classify as surplus the day
        // he arrived (below the squad-average gap, or ranked
        // outside the rebalance depth cap in a full group).
        let forecast_confidence = report
            .basis
            .as_ref()
            .and_then(|b| b.projection)
            .map_or(0.0, |p| p.confidence);
        if self.fit.surplus_for(
            self.assignment.horizon,
            report.assessed_ability,
            report.assessed_potential,
            forecast_confidence,
        ) && !self.buyer.can_place(
            self.assignment.horizon,
            summary,
            report.assessed_ability,
            report.assessed_potential,
            forecast_confidence,
            report.estimated_value,
            self.budget_alloc,
        ) {
            return None;
        }
        // A club does not shortlist a player it could not
        // register. Counting the slot AFTER the signing is
        // what produced a champion dumping a marquee
        // foreigner in January.
        if self
            .fit
            .would_be_unregistrable(summary.nationality_country_id)
        {
            return None;
        }
        let reading = TransferMovePlausibility::read(
            &self.buyer.suitor,
            summary,
            MoveTerms::purchase(true).when_available(summary),
            self.buyer.market_map,
        );
        if !reading.reaches(PursuitAction::Shortlist.needs()) {
            return None;
        }
        let plausibility_mult = reading.adjustment.shortlist_score_multiplier;
        // A manager who has been let down badly enough by a player
        // will not have him at any price, and the club does not
        // put a name in front of him that he has already answered.
        // An emergency overrides him — a squad that cannot field a
        // side takes who it can get.
        if self
            .manager
            .filter(|coach| coach.id != 0)
            .is_some_and(|coach| {
                coach.affinity_for(report.player_id, self.date) <= DossierTuning::AFFINITY_VETO
            })
            && !self.fit.is_emergency()
        {
            return None;
        }
        let foot_mult = match self.wanted_foot {
            Some(foot)
                if summary.preferred_foot == foot
                    || summary.preferred_foot == PlayerPreferredFoot::Both =>
            {
                ShortlistPass::FOOT_LIFT
            }
            _ => 1.0,
        };
        Some((
            report,
            plausibility_mult
                * foot_mult
                * self.assignment.age_preference(summary.age)
                * (1.0 + 0.055 * summary.experience.recognition()),
        ))
    }

    /// Apply the same preference the coach takes to kickoff, only to the
    /// evidence actually filed for an already admissible candidate.
    fn manager_fit(&self, report: &DetailedScoutingReport) -> f32 {
        let Some(card) = self.manager.and_then(CoachCard::of_head_coach) else {
            return 1.0;
        };
        let Some(basis) = &report.basis else {
            return 1.0;
        };
        let Some(row) = basis.evidence.as_ref().map(|e| &e.example) else {
            return 1.0;
        };
        let Some(line) = &row.performance else {
            return 1.0;
        };
        if row.minutes.unwrap_or_default() < 45 {
            return 1.0;
        }
        let press = (f32::from(line.pressures[0]) / 6.0).min(1.0);
        let progress = (f32::from(line.progression) / 8.0).min(1.0);
        let game = card.preference;
        let tilt = (game.press - 0.5) * press + (0.5 - game.directness) * progress;
        1.0 + 0.1 * tilt * report.confidence.clamp(0.0, 1.0)
    }

    /// The weighted score for one report that passed the screen.
    fn score(&self, report: &DetailedScoutingReport, plausibility_mult: f32) -> ShortlistCandidate {
        let level_score = report
            .basis
            .as_ref()
            .filter(|b| b.current.is_some())
            .map_or_else(
                || f32::from(report.assessed_ability),
                |b| self.assignment.horizon.score(b.current, b.projection),
            )
            / 200.0;
        let value_fit = if self.budget_alloc > 0.0 {
            1.0 - (report.estimated_value / self.budget_alloc).min(1.0) as f32
        } else {
            0.5
        };
        let confidence_score = report.confidence;

        let base_score = level_score * 0.5
            + value_fit * 0.25
            + confidence_score * 0.1
            + match report.recommendation {
                ScoutingRecommendation::StrongBuy => 0.15,
                ScoutingRecommendation::Buy => 0.10,
                ScoutingRecommendation::Consider => 0.05,
                ScoutingRecommendation::Pass => 0.0,
            };

        // Risk flags dampen the score multiplicatively — serious
        // flags (injured, bad attitude, wage demand) hurt more
        // than softer ones (age, contract-expiring which is
        // actually a mild positive).
        let mut risk_multiplier: f32 = 1.0;
        for flag in &report.risk_flags {
            risk_multiplier *= match flag {
                ReportRiskFlag::CurrentlyInjured => 0.85,
                ReportRiskFlag::PoorAttitude => 0.8,
                ReportRiskFlag::WageDemands => 0.75,
                ReportRiskFlag::AgeRisk => 1.0,
                ReportRiskFlag::ContractExpiring => 1.05,
            };
        }

        let depth_mult = match &self.depth {
            Some(d) => d.weight_for(report.assessed_ability),
            None => 1.0,
        };
        // role_fit is ~[0.5, 1.25]; center it around 1.0 so a perfect
        // fit lifts score ~25% and a bad fit drops ~50%.
        let role_mult = report.role_fit.clamp(0.5, 1.25);
        // Meeting endorsement multiplier: candidates who
        // were explicitly promoted by a recruitment
        // meeting earn a small boost so they outrank
        // raw market fallbacks at equal raw quality.
        // Players the meeting rejected are filtered
        // out via `rejected_players`, so the negative
        // case is handled there.
        let meeting_mult = if self.plan.scout_monitoring.iter().any(|m| {
            m.player_id == report.player_id
                && matches!(
                    m.status,
                    ScoutMonitoringStatus::PromotedToShortlist | ScoutMonitoringStatus::Negotiating
                )
        }) {
            1.10
        } else {
            1.0
        };
        // The club's own standing board. A name the
        // recruitment department has been carrying and
        // watching all year is not the same proposition as
        // one a scout happened to file last week, and the
        // shortlist is where that year of work has to
        // show — otherwise the watchlist is knowledge that
        // never reaches a decision. Its belief score is
        // already the club's own, so this reads the board's
        // ORDER rather than re-scoring the player.
        let watchlist_mult = match self
            .plan
            .watchlist
            .iter()
            .position(|e| e.player_id == report.player_id)
        {
            Some(_) => ShortlistPass::WATCHLIST_LIFT,
            None => 1.0,
        };
        // And what the manager thinks of a man he has had before.
        // This is the one term on the list that is not about the
        // player at all — it is about a working relationship, and
        // it is why managers sign the same people over and over.
        let affinity = self
            .manager
            .filter(|coach| coach.id != 0)
            .map(|coach| coach.affinity_for(report.player_id, self.date))
            .unwrap_or(0.0);
        let affinity_mult = 1.0 + DossierTuning::AFFINITY_SCALE * affinity;

        let score = base_score
            * depth_mult
            * risk_multiplier
            * role_mult
            * meeting_mult
            * watchlist_mult
            * affinity_mult
            * self.manager_fit(report)
            * plausibility_mult;

        ShortlistCandidate {
            basis: report.basis.clone(),
            player_id: report.player_id,
            score,
            estimated_fee: report.estimated_value,
            status: ShortlistCandidateStatus::Available,
        }
    }
}

#[cfg(test)]
mod market_fallback_age_tests {
    use crate::club::academy::ClubAcademy;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::player::development::{SessionWork, SkillKey};
    use crate::club::staff::perception::PotentialEstimator;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue, Location};
    use crate::transfers::MarketMap;
    use crate::transfers::market::{TransferListing, TransferListingType};
    use crate::transfers::pipeline::shortlist::ShortlistPass;
    use crate::transfers::pipeline::{
        DetailedScoutingReport, RecruitmentHorizon, ScoutingRecommendation, TransferNeedPriority,
        TransferNeedReason, TransferRequest, TransferRequestStatus, WatchAvailability,
        WatchlistEntry,
    };
    use crate::transfers::scouting::ScoutingPass;
    use crate::transfers::squad::development::DevelopmentCapacity;
    use crate::transfers::squad::plan::BriefTier;
    use crate::transfers::view::world::WorldPool;
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, Goalkeeping, Mental,
        PersonAttributes, Physical, Player, PlayerAttributes, PlayerCollection,
        PlayerFieldPositionGroup, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills, PlayerStatusType, StaffCollection, Team, TeamCollection, TeamReputation,
        TeamType, Technical, TrainingSchedule,
    };
    use chrono::{Duration, NaiveDate, NaiveTime};

    /// Fixtures for the market-fallback age-band gate. The scenario pins
    /// the Radunović bug: a Serie A club with an open GK
    /// DevelopmentSigning request (age band 16-21) must not shortlist a
    /// listed 32-year-old keeper from the domestic market just because
    /// he tops the group on current ability.
    use crate::club::player::statistics::TestDisplay;

    struct MarketAgeFixtures;

    impl MarketAgeFixtures {
        const BUYER_ID: u32 = 1;
        const SELLER_ID: u32 = 2;
        const VETERAN_ID: u32 = 901;
        const PROSPECT_ID: u32 = 902;

        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        /// Uniform mid-level skills so both keepers clear the request's
        /// ability floor and are plausibility-identical — the ONLY thing
        /// separating them is the birth year.
        fn skills(v: f32) -> PlayerSkills {
            PlayerSkills {
                technical: Technical {
                    corners: v,
                    crossing: v,
                    dribbling: v,
                    finishing: v,
                    first_touch: v,
                    free_kicks: v,
                    heading: v,
                    long_shots: v,
                    long_throws: v,
                    marking: v,
                    passing: v,
                    penalty_taking: v,
                    tackling: v,
                    technique: v,
                },
                mental: Mental {
                    aggression: v,
                    anticipation: v,
                    bravery: v,
                    composure: v,
                    concentration: v,
                    decisions: v,
                    determination: v,
                    flair: v,
                    leadership: v,
                    off_the_ball: v,
                    positioning: v,
                    teamwork: v,
                    vision: v,
                    work_rate: v,
                },
                physical: Physical {
                    acceleration: v,
                    agility: v,
                    balance: v,
                    jumping: v,
                    natural_fitness: v,
                    pace: v,
                    stamina: v,
                    strength: v,
                    match_readiness: v,
                },
                goalkeeping: Goalkeeping {
                    aerial_reach: v,
                    command_of_area: v,
                    communication: v,
                    eccentricity: v,
                    first_touch: v,
                    handling: v,
                    kicking: v,
                    one_on_ones: v,
                    passing: v,
                    punching: v,
                    reflexes: v,
                    rushing_out: v,
                    throwing: v,
                },
            }
        }

        fn gk(id: u32, birth_year: i32) -> Player {
            PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".to_string(), format!("Keeper{id}")))
                .birth_date(Self::d(birth_year, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(Self::skills(12.0))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Goalkeeper,
                        level: 18,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .build()
                .unwrap()
        }

        fn team(id: u32, club_id: u32, players: Vec<Player>) -> Team {
            Team::builder()
                .id(id)
                .league_id(Some(10))
                .club_id(club_id)
                .name(format!("Team {id}"))
                .slug(format!("team-{id}"))
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(5000, 5000, 5000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap()
        }

        fn club(id: u32, name: &str, teams: Vec<Team>) -> Club {
            Club::new(
                id,
                name.to_string(),
                Location::new(1),
                ClubFinances::new(100_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(teams),
                ClubFacilities::default(),
            )
        }

        fn league(id: u32) -> League {
            League::new(
                id,
                "L".to_string(),
                "league".to_string(),
                1,
                500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            )
        }

        /// Country with a buyer holding one pending GK DevelopmentSigning
        /// request and a seller advertising two listed keepers who differ
        /// only in age: a 32-year-old veteran and a 19-year-old prospect.
        fn world(date: NaiveDate) -> Country {
            let buyer = Self::club(
                Self::BUYER_ID,
                "Buyer",
                vec![Self::team(11, Self::BUYER_ID, vec![Self::gk(801, 1998)])],
            );
            let mut veteran = Self::gk(Self::VETERAN_ID, 1994);
            let mut prospect = Self::gk(Self::PROSPECT_ID, 2007);
            TestDisplay::at_level(&mut veteran, date, 115);
            TestDisplay::growing(&mut prospect, date, 82, 120);
            veteran.statuses.add(date, PlayerStatusType::Lst);
            prospect.statuses.add(date, PlayerStatusType::Lst);
            let seller = Self::club(
                Self::SELLER_ID,
                "Seller",
                vec![Self::team(21, Self::SELLER_ID, vec![veteran, prospect])],
            );

            let mut country = Country::builder()
                .id(1)
                .code("IT".to_string())
                .slug("italy".to_string())
                .name("Italy".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![Self::league(10)]))
                .clubs(vec![buyer, seller])
                .build()
                .unwrap();

            // Give the buyer real spending power — the plausibility fee
            // and wage gates read these and would otherwise HardReject
            // every candidate, hiding the age-band behaviour under test.
            country.clubs[0].finance.transfer_budget = Some(CurrencyValue {
                amount: 50_000_000.0,
                currency: Currency::Usd,
            });
            country.clubs[0].finance.wage_budget = Some(CurrencyValue {
                amount: 20_000_000.0,
                currency: Currency::Usd,
            });

            country.clubs[0]
                .transfer_plan
                .transfer_requests
                .push(TransferRequest::new(
                    1,
                    PlayerPositionType::Goalkeeper,
                    TransferNeedPriority::Optional,
                    TransferNeedReason::DevelopmentSigning,
                    40,
                    70,
                    50_000_000.0,
                ));

            for player_id in [Self::VETERAN_ID, Self::PROSPECT_ID] {
                country.transfer_market.add_listing(TransferListing::new(
                    player_id,
                    Self::SELLER_ID,
                    21,
                    CurrencyValue {
                        amount: 1_000_000.0,
                        currency: Currency::Usd,
                    },
                    date,
                    TransferListingType::Transfer,
                ));
            }
            country
        }
    }

    #[test]
    fn an_affordable_ready_keeper_beats_an_expensive_high_ceiling_for_a_senior_vacancy() {
        let date = MarketAgeFixtures::d(2026, 7, 1);
        let mut country = MarketAgeFixtures::world(date);
        for listing in &mut country.transfer_market.listings {
            listing.asking_price.amount = if listing.player_id == MarketAgeFixtures::VETERAN_ID {
                900_000.0
            } else {
                9_500_000.0
            };
        }
        let buyer = &mut country.clubs[0].transfer_plan;
        buyer.initialized = true;
        buyer.transfer_requests[0] = TransferRequest::new(
            1,
            PlayerPositionType::Goalkeeper,
            TransferNeedPriority::Important,
            TransferNeedReason::FormationGap,
            95,
            110,
            10_000_000.0,
        );
        let map = MarketMap::default();
        ScoutingPass::assign_scouts(&mut country, WorldPool::empty(), &map, date);
        let plan = &mut country.clubs[0].transfer_plan;
        let assignment = &mut plan.scouting_assignments[0];
        assert_eq!(assignment.horizon, RecruitmentHorizon::Immediate);
        assignment.reports_produced = 2;
        let report = |player_id, assessed_ability, assessed_potential, estimated_value| {
            DetailedScoutingReport {
                basis: None,
                player_id,
                assignment_id: assignment.id,
                assessed_ability,
                assessed_potential,
                confidence: 0.9,
                estimated_value,
                recommendation: ScoutingRecommendation::Buy,
                role_fit: 1.0,
                risk_flags: Vec::new(),
            }
        };
        plan.scouting_reports = vec![
            report(MarketAgeFixtures::PROSPECT_ID, 102, 174, 9_500_000.0),
            report(MarketAgeFixtures::VETERAN_ID, 110, 111, 900_000.0),
        ];
        ShortlistPass::build_shortlists(&mut country, WorldPool::empty(), &map, date);
        let candidates = &country.clubs[0].transfer_plan.shortlists[0].candidates;
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].player_id, MarketAgeFixtures::VETERAN_ID);
        assert_eq!(candidates[0].estimated_fee, 900_000.0);
    }

    #[test]
    fn a_late_improver_with_a_reachable_borrower_meets_a_development_brief() {
        let date = MarketAgeFixtures::d(2026, 7, 1);
        let mut country = MarketAgeFixtures::world(date);
        let id = MarketAgeFixtures::VETERAN_ID;
        let players = &mut country.clubs[1].teams.teams[0].players;
        let improver = players.find_mut(id).unwrap();
        improver.birth_date = MarketAgeFixtures::d(2000, 1, 1);
        improver.skills = MarketAgeFixtures::skills(9.0);
        improver.player_attributes.potential_ability = 180;
        let mut work = SessionWork::default();
        for key in SkillKey::ALL {
            work.practise(key, 0.4);
        }
        for day in 0..70 {
            improver.on_training_session(&work, date - Duration::days(70 - day));
        }
        improver.on_training_session(&SessionWork::default(), date);
        TestDisplay::growing(improver, date, 70, 116);
        let ability = PotentialEstimator::visible_ability(improver);
        let growth = PotentialEstimator::recent_growth(improver, date);
        assert!(growth >= 5.0, "observed level gain {growth}");
        let control = MarketAgeFixtures::PROSPECT_ID;
        let mut unchanged = improver.clone();
        unchanged.id = control;
        unchanged.development = Default::default();
        unchanged.statistics = Default::default();
        TestDisplay::growing(&mut unchanged, date, ability, ability);
        *players.find_mut(control).unwrap() = unchanged;
        country.clubs.push(MarketAgeFixtures::club(
            3,
            "Borrower",
            vec![MarketAgeFixtures::team(31, 3, Vec::new())],
        ));
        let capacity = DevelopmentCapacity::in_country(&country.clubs[0], &country, None, date);
        let group = PlayerFieldPositionGroup::Goalkeeper;
        assert!(capacity.external_place(group, ability, 1, 100_000, 10_000_000.0));
        let budget = capacity.budget(group, 19, ability, 1, 0.8, 10_000_000.0, 100_000.0);
        assert!(budget > 0.0);
        let request = &mut country.clubs[0].transfer_plan.transfer_requests[0];
        request.min_ability = ability + 1;
        request.budget_allocation = budget;
        let map = MarketMap::default();
        ShortlistPass::build_shortlists(&mut country, WorldPool::empty(), &map, date);
        let candidates = &country.clubs[0].transfer_plan.shortlists[0].candidates;
        assert!(candidates.iter().any(|c| c.player_id == id));
        assert!(!candidates.iter().any(|c| c.player_id == control));
    }

    #[test]
    fn development_fallback_prefers_runway_and_keeps_suitable_veterans() {
        let date = MarketAgeFixtures::d(2026, 7, 1);
        let mut country = MarketAgeFixtures::world(date);

        ShortlistPass::build_shortlists(
            &mut country,
            WorldPool::empty(),
            &MarketMap::default(),
            date,
        );

        let plan = &country.clubs[0].transfer_plan;
        let shortlist = plan
            .shortlists
            .iter()
            .find(|s| s.transfer_request_id == 1)
            .expect("market fallback must still build a shortlist from the in-band prospect");

        assert!(
            shortlist
                .candidates
                .iter()
                .any(|c| c.player_id == MarketAgeFixtures::PROSPECT_ID),
            "the 19-year-old listed keeper fits the DevelopmentSigning band and must be shortlisted"
        );
        let score = |id| {
            shortlist
                .candidates
                .iter()
                .find(|c| c.player_id == id)
                .unwrap()
                .score
        };
        assert!(score(MarketAgeFixtures::PROSPECT_ID) > score(MarketAgeFixtures::VETERAN_ID));
        assert_eq!(
            plan.transfer_requests[0].status,
            TransferRequestStatus::Shortlisted
        );
    }

    /// The names the desk kept behind the buyer's keeper: one man it has
    /// a file on and nobody has listed.
    const FILED: u32 = 990;

    fn replacement_world(date: NaiveDate, with_names: bool) -> Country {
        let mut country = MarketAgeFixtures::world(date);
        // A keeper at the other club whom nobody has put on the market.
        country.clubs[1].teams.teams[0]
            .players
            .add(MarketAgeFixtures::gk(FILED, 2000));
        let plan = &mut country.clubs[0].transfer_plan;
        plan.transfer_requests[0].reason = TransferNeedReason::Replacement;
        plan.transfer_requests[0].min_ability = 40;
        plan.transfer_requests[0].preferred_age_min = 20;
        plan.transfer_requests[0].preferred_age_max = 30;
        if with_names {
            plan.watchlist.push(WatchlistEntry {
                evidence: None,
                player_id: FILED,
                club_id: MarketAgeFixtures::SELLER_ID,
                country_id: 1,
                position: PlayerPositionType::Goalkeeper,
                position_group: PlayerFieldPositionGroup::Goalkeeper,
                age: 26,
                believed_ability: 120,
                estimated_value: 4_000_000.0,
                score: 50.0,
                availability: WatchAvailability::None,
                slot_position: PlayerPositionType::Goalkeeper,
                slot_tier: BriefTier::B,
                last_refreshed: date,
                is_loan: false,
            });
        }
        country
    }

    fn shortlist_of(country: &Country) -> Vec<u32> {
        country.clubs[0]
            .transfer_plan
            .shortlists
            .iter()
            .find(|s| s.transfer_request_id == 1)
            .map(|s| s.candidates.iter().map(|c| c.player_id).collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_replacement_search_starts_from_the_names_the_desk_kept_behind_the_shirt() {
        let date = MarketAgeFixtures::d(2026, 7, 1);
        let mut country = replacement_world(date, true);
        ShortlistPass::build_shortlists(
            &mut country,
            WorldPool::empty(),
            &MarketMap::default(),
            date,
        );
        assert_eq!(
            shortlist_of(&country),
            vec![FILED],
            "shortlisted on the day, unscouted"
        );
    }

    #[test]
    fn a_replacement_search_with_no_names_behind_it_runs_as_any_search_does() {
        let date = MarketAgeFixtures::d(2026, 7, 1);
        let mut country = replacement_world(date, false);
        ShortlistPass::build_shortlists(
            &mut country,
            WorldPool::empty(),
            &MarketMap::default(),
            date,
        );
        assert!(!shortlist_of(&country).contains(&FILED));
    }
}

#[cfg(test)]
mod readable_report_tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::club::player::statistics::RecruitmentExperience;
    use crate::r#match::squad::selection::TacticalDuty;
    use crate::transfers::pipeline::{DetailedScoutingReport, ScoutingRecommendation};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestSummary};
    use crate::transfers::view::world::WorldPoolIndex;

    struct Fx;

    impl Fx {
        fn report(player_id: u32) -> DetailedScoutingReport {
            let shirt = PlayerPositionType::MidfielderCenter;
            let date = TestDate::today();
            let player = TestPlayer::new(player_id)
                .position(shirt)
                .ability(120)
                .proven()
                .build();
            DetailedScoutingReport {
                basis: Some(ReportBasis {
                    current: None,
                    projection: None,
                    fixture: None,
                    advice: None,
                    observer: Some(74),
                    date,
                    duty: TacticalDuty::for_shirt(shirt, None),
                    confidence: 0.8,
                    reason: None,
                    evidence: RecruitmentExperience::read(&player, date).sample().cloned(),
                    attended: false,
                    question: None,
                }),
                player_id,
                assignment_id: 1,
                assessed_ability: 120,
                assessed_potential: 125,
                confidence: 0.8,
                estimated_value: 500_000.0,
                recommendation: ScoutingRecommendation::Buy,
                role_fit: 1.0,
                risk_flags: Vec::new(),
            }
        }
    }

    /// A foreign report on a man who no longer resolves reaches no
    /// shortlist; one the gate can read and allows does.
    #[test]
    fn a_foreign_report_with_no_summary_reaches_no_shortlist() {
        let mut club = TestClub::new(1).reputation(4_000).build();
        club.transfer_plan.total_budget = 5_000_000.0;
        let country = TestCountry::new(1).clubs(vec![club]).build();
        let readable = [TestSummary::new(91)
            .club_id(70)
            .country(2, "es")
            .league(4_000, 0.4)
            .salary(100_000)
            .value(500_000.0)
            .build()];
        let index = WorldPoolIndex::build(&readable);
        let lookup = CountryPlayerLookup::build(&country);
        let club = &country.clubs[0];
        let map = MarketMap::default();
        let buyer = ShortlistBuyer {
            development: None,
            suitor: Suitor::of(&country, club, TestDate::today()),
            world: WorldPool::new(&readable, &index),
            market_map: &map,
        };
        let assignment = ScoutingAssignment::new(
            1,
            1,
            None,
            PlayerPositionType::MidfielderCenter,
            90,
            18,
            32,
            2_000_000.0,
        );
        let reports = [Fx::report(91), Fx::report(92)];
        let refs: Vec<&DetailedScoutingReport> = reports.iter().collect();
        let candidates = ShortlistPass::score_reported_candidates(
            &country,
            club,
            &lookup,
            TestDate::today(),
            &club.transfer_plan,
            &buyer,
            &assignment,
            2_000_000.0,
            &refs,
        );
        assert_eq!(
            candidates.iter().map(|c| c.player_id).collect::<Vec<_>>(),
            vec![91]
        );
    }
}
