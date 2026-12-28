//! The free-agent market, as one country runs it on one day.
//!
//! Eight passes, which the comments inside the old 935-line
//! `handle_free_agents` already numbered: find who is out of contract, add the
//! ones the rest of the world is letting go, honour any staged pre-contract,
//! fill an emergency hole, match everybody else to a club that needs them,
//! turn the staged depth offers into real ones, clear what the market has left
//! sitting, and finally execute.
//!
//! Its ten parameters are two ideas: what the pass reads from outside the
//! country ([`FreeAgentWorld`]) and what it reports back to the tick
//! ([`FreeAgentLedger`]). Both were spelled out at every call site.

use super::choice::JobSearch;
use super::competition::FreeAgentQuote;
use super::depth::{
    DepthNegotiationAction, EmergencyDepthRequestPlanner, FreeAgentNegotiationStager,
};
use super::pricing::{BuyerRoleFit, FreeAgentMarketCalculator, FreeAgentOfferPricing};
use crate::club::player::transfer::FreeAgentBlockReason;
use crate::club::staff::perception::AbilityEstimator;
use crate::club::staff::perception::PotentialEstimator;
use crate::club::team::SquadLadder;
use crate::country::result::transfers::config::TransferConfig;
use crate::country::result::transfers::execution::{DevelopmentLoanPathway, TransferExecutor};
use crate::country::result::transfers::free::{CandidateGroups, FreeAgentPass};
use crate::country::result::transfers::types::{
    CountryRoster, DeferredTransfer, TransferActivitySummary,
};
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::MarketMap;
use crate::transfers::deal::negotiation::{
    FreeAgentArrival, NegotiationPhase, NegotiationStatus, TransferNegotiation,
};
use crate::transfers::deal::offer::{ArrivalTerm, PersonalTermsOffer, TransferOffer};
use crate::transfers::deal::pitch::RecruitmentPitch;
use crate::transfers::deal::reason::TransferReason;
use crate::transfers::gate::fit::{SquadFitSnapshot, SquadRegistrationLimits};
use crate::transfers::loan::LoanPipeline;
use crate::transfers::market::PoolArrival;
use crate::transfers::market::region::ScoutingRegion;
use crate::transfers::pipeline::approach::ApproachPass;
use crate::transfers::pipeline::{TransferNeedReason, TransferRequest, TransferRequestStatus};
#[cfg(feature = "career-census")]
use crate::transfers::pool::PoolEvent;
use crate::transfers::pool::ReviewBudget;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::squad::promotion::ShirtQuote;
use crate::transfers::squad::youth::YouthRecruitment;
use crate::transfers::view::club::ClubView;
use crate::transfers::{CompletedTransfer, TransferType};
use crate::utils::IntegerUtils;
use crate::{Club, Country, Person, PlayerStatusType};
use chrono::NaiveDate;
use log::debug;
use rustc_hash::FxHashSet;
use std::borrow::Cow;
use std::cell::OnceCell;

use super::*;

/// What the free-agent pass reads from outside this country: the pool the rest
/// of the world is letting go, the geography between here and there, and the
/// market's own tuning.
pub(crate) struct FreeAgentWorld<'a> {
    pub global_pool: &'a [GlobalFreeAgentSummary],
    pub market_map: &'a MarketMap,
    pub config: &'a TransferConfig,
}

/// What the pass reports back to the tick. Every field is a bucket the world
/// pass drains after the country is done.
pub(crate) struct FreeAgentLedger<'a> {
    pub summary: &'a mut TransferActivitySummary,
    pub domestic_signed_ids: &'a mut Vec<u32>,
    pub global_offered_ids: &'a mut Vec<u32>,
    pub global_rejected_ids: &'a mut Vec<u32>,
    pub global_blocked: &'a mut Vec<(u32, FreeAgentBlockReason)>,
}

/// What expiry day did to this country's rosters: who ran out of contract, and
/// who the club talked into staying before the release sweep could clear them.
struct ExpiryOutcome {
    expired: Vec<u32>,
    renewed: FxHashSet<u32>,
}

/// The market as this country sees it today: who is free, who can see whom,
/// what the registration rules allow, and the caps the tuning sets. Read once
/// for the whole tick, because every one of these is a property of the market
/// rather than of the club doing the asking.
struct FreeAgentMarket<'a> {
    date: NaiveDate,
    /// The day's candidates by position group, in their order, so a
    /// request reads only its own shirt.
    by_group: CandidateGroups<'a>,
    visibility: &'a FreeAgentMarketVisibility,
    registration: &'a SquadRegistrationLimits,
    config: &'a TransferConfig,
    max_signings_per_day: usize,
    ability_slack: u8,
    buyer_country_reputation: u16,
    buyer_continent_id: u32,
    buyer_region_prestige: f32,
}

/// The matching in progress. Every club reads what the clubs before it did —
/// the day's signing cap, who has already been approached today — so this is
/// one accumulator rather than a per-club return value.
struct MatchState<'a> {
    signings: Vec<FreeAgentSigning>,
    /// Includes direct signings and the players reserved by depth offers.
    claimed: FxHashSet<u32>,
    staged: FxHashSet<u32>,
    recorder: BlockReasonRecorder,
    /// What the emergency pass already signed, so the day's cap counts only
    /// what the request matcher adds on top.
    emergency_signing_count: usize,
    global_offered_ids: &'a mut Vec<u32>,
    global_rejected_ids: &'a mut Vec<u32>,
}

/// One club as the free-agent market reads it: what it can pay, who negotiates
/// for it, and how much room it has left under the foreigner quota.
struct FreeAgentBuyer<'a> {
    club: &'a Club,
    /// Where a newcomer would stand in the main squad — the role every
    /// offer is priced and promised on.
    ladder: SquadLadder,
    fit: OnceCell<[SquadFitSnapshot; PlayerFieldPositionGroup::COUNT]>,
    youth: OnceCell<YouthRecruitment>,
    club_score: f32,
    league_reputation: u16,
    negotiator_skill: u8,
    foreign_slots: ForeignSlotCount,
    benefactor: f32,
}

/// Keep the decisions in country order after releasing the club borrows
/// held by parallel ranking. Staging a live negotiation can now fail in place.
struct Bidder {
    id: u32,
    index: usize,
    club_score: f32,
    league_reputation: u16,
    negotiator_skill: u8,
    negotiator_staff_id: Option<u32>,
}

struct RequestBrief {
    id: u32,
    reason: &'static str,
    group: PlayerFieldPositionGroup,
    is_depth_request: bool,
    urgency_bonus: f32,
}

/// Why one candidate's turn ended.
enum CandidateOutcome {
    Next,
    Refused,
    /// The shirt is spoken for — signed outright, or a depth pursuit staged.
    Filled,
}

/// Only record a block if the request gets a turn while the player is still free.
struct RankedRequest<'a> {
    brief: RequestBrief,
    ranked: Vec<(&'a FreeAgentCandidate<'a>, f32, BuyerRoleFit)>,
    blocked: Vec<(u32, FreeAgentBlockReason)>,
}

/// The pass itself.
pub(crate) struct FreeAgentMarketPass;

impl FreeAgentMarketPass {
    pub(crate) fn run(
        country: &mut Country,
        date: NaiveDate,
        world: &FreeAgentWorld<'_>,
        ledger: &mut FreeAgentLedger<'_>,
    ) -> Vec<GlobalFreeAgentSigning> {
        let market_map = world.market_map;
        let config = world.config;
        let global_blocked = &mut *ledger.global_blocked;
        let global_offered_ids = &mut *ledger.global_offered_ids;
        let global_rejected_ids = &mut *ledger.global_rejected_ids;

        let candidates = Self::candidates(country, date, world);

        if candidates.is_empty() {
            return Vec::new();
        }

        // How visible each candidate is to THIS market — the corridor from
        // his passport and his last league, the market's own familiarity
        // with both, how long he has been available, and whether this is a
        // league that buys names. Computed once here because the answer is a
        // property of the market, not of the club doing the asking.
        let visibility = FreeAgentMarketVisibility::build(country.id, market_map, &candidates)
            .with_clubs(country);

        // The league's foreigner quota, resolved once for the whole pass.
        // Every free-agent door — request matcher, emergency fill, both
        // clearing tiers — asks it before it signs anybody, which is what
        // the paid paths have always done.
        let registration = SquadRegistrationLimits::new(country.id, &country.regulations);

        // Why each global-pool candidate was skipped today, highest-rank
        // reason per player. Drained into `global_blocked` at the end of
        // the tick; Phase C stamps it onto the player's market state.
        // Created BEFORE the emergency pass so that pass can explain its
        // own rejections through the same channel — it is the door the
        // geography complaint was actually about, and it was the one that
        // recorded nothing.
        let mut recorder = BlockReasonRecorder::for_country(country);

        // Pass 2: Match candidates to clubs with needs, using probability-based signing
        let mut signings: Vec<FreeAgentSigning> = Vec::new();

        // ── Pass 2-pre: honour staged pre-contracts ─────────────────
        // A player who agreed a pre-contract while running his deal down
        // now has an expired contract (cleared by the release sweep
        // above). Route the agreed free transfer to his future club
        // FIRST — pushed ahead of the emergency / request / clearing
        // passes so they can exclude players already claimed.
        // Pass 3 executes it through the ordinary in-country path.
        FreeAgentPass::collect_pre_contract_signings(country, date, &mut signings);

        // ── Pass 2a (NEW): Emergency squad fill ─────────────────────
        // Runs BEFORE the request-driven matcher so clubs sitting
        // under MIN_FIRST_TEAM_SQUAD don't have to wait for the
        // scouting/shortlist pipeline. Pushes into the same
        // `signings` vec so Pass 3 executes them through the existing
        // path and the request matcher starts with those players claimed.
        //
        // Depth shortfalls are NOT signed here — the pass returns them
        // as intents and they become DepthCover pipeline requests
        // below, serviced through the staged-negotiation flow like any
        // other recruitment need. Only the "cannot field a side /
        // group below minimum" rescue slots keep the direct path.
        let by_group = FreeAgentPass::group_candidates(&candidates);
        let depth_intents = FreeAgentPass::handle_free_agents_emergency_pass(
            country,
            date,
            &by_group,
            config,
            &visibility,
            &mut signings,
            global_offered_ids,
            global_rejected_ids,
            &mut recorder,
        );
        EmergencyDepthRequestPlanner::stage_requests(country, &depth_intents);

        // Peak post-season window (Jun–Aug) lifts the request-driven cap
        // so summer free-agent business isn't throttled to the off-season
        // trickle.
        let max_signings_per_day = config.max_free_agent_signings_for(date);
        let ability_slack = config.free_agent_ability_slack;
        let buyer_country_reputation = country.reputation;
        let buyer_continent_id = country.continent_id;
        // Mirrors `scan_foreign_loan_market`: same region the country sits
        // in, used as the prestige anchor for cross-region gating.
        let buyer_region = ScoutingRegion::from_country(country.continent_id, &country.code);
        let buyer_region_prestige = buyer_region.league_prestige();
        // Snapshot the emergency-pass headcount so the normal cap
        // measures only ITS own signings — otherwise an emergency
        // pass that already added 5 picks would starve every
        // request-driven match for the rest of the tick.
        let emergency_signing_count = signings.len();

        let mut state = MatchState {
            claimed: signings.iter().map(|s| s.player_id).collect(),
            signings,
            staged: FxHashSet::default(),
            recorder,
            emergency_signing_count,
            global_offered_ids,
            global_rejected_ids,
        };
        Self::match_to_clubs(
            country,
            &FreeAgentMarket {
                date,
                by_group,
                visibility: &visibility,
                registration: &registration,
                config,
                max_signings_per_day,
                ability_slack,
                buyer_country_reputation,
                buyer_continent_id,
                buyer_region_prestige,
            },
            &mut state,
        );
        let MatchState {
            mut signings,
            staged,
            mut recorder,
            ..
        } = state;
        FreeAgentPass::handle_free_agents_market_clearing_pass(
            country,
            &candidates,
            config,
            date,
            &visibility,
            &staged,
            &mut signings,
            global_offered_ids,
            global_rejected_ids,
            &mut recorder,
            market_map,
        );

        // Surface the tick's skip reasons; Phase C stamps them onto
        // the pool players' market state outside the country borrow.
        recorder.drain_into(country, &visibility, date, global_blocked);

        // Split signings: in-country (player still has a from-club row)
        // versus global pool (player lives in `sim.free_agents`, signaled

        Self::commit(country, date, signings, &candidates, ledger)
    }

    /// Passes 1 and 1b — who is actually free today.
    fn candidates<'a>(
        country: &mut Country,
        date: NaiveDate,
        world: &FreeAgentWorld<'a>,
    ) -> Vec<FreeAgentCandidate<'a>> {
        let (mut candidates, expired, renewed) =
            Self::expiring_here(country, date, world.market_map);
        Self::add_global_pool(
            country,
            world,
            &mut candidates,
            &ExpiryOutcome { expired, renewed },
            date,
        );
        candidates
    }

    /// Contracts running out or already lapsed on a roster in this country.
    /// The owning club gets one last renewal attempt before the release sweep
    /// clears anybody — real clubs do not watch a player they want walk out on
    /// expiry day without a final offer.
    fn expiring_here(
        country: &mut Country,
        date: NaiveDate,
        map: &MarketMap,
    ) -> (Vec<FreeAgentCandidate<'static>>, Vec<u32>, FxHashSet<u32>) {
        // Pass 1: Find players with expiring contracts (< 90 days) or already expired
        let mut candidates: Vec<FreeAgentCandidate<'static>> = Vec::new();
        let mut expired_player_ids: Vec<u32> = Vec::new();

        for club in &country.clubs {
            let division = LoanPipeline::club_league_reputation(country, club);
            for (_, player) in club.teams.players_by_side() {
                // Loaned-in players belong to their parent club regardless
                // of whether the local record has a `contract` field set.
                // Check in both branches so a stale None-contract on a loan
                // can't accidentally mark the player as free.
                if player.is_on_loan() {
                    continue;
                }

                let days_left = match &player.contract {
                    Some(c) => (c.expiration - date).num_days(),
                    None => 0, // already a free agent
                };

                // Loan returns settle after this pass. Keep the agreement and
                // its reservation for the next pass that can register him.
                if days_left <= 0
                    && player.pending_pre_contract().is_some_and(|agreement| {
                        ClubView::awaits_loan_departure(country, agreement, player, date)
                    })
                {
                    continue;
                }

                // Contract already expired — release player
                if days_left <= 0 && player.contract.is_some() {
                    expired_player_ids.push(player.id);
                    // Still add as candidate (will be available after release below)
                }

                // Available for free agent signing: contract expired or
                // the player has no contract at all. A player with a
                // running contract — even one expiring next week —
                // stays at his current club until it actually ends;
                // otherwise we fabricate "free transfers" of players
                // who were still under contract, which is the exact
                // move real leagues prohibit. Pre-contract agreements
                // (signed now, effective at contract end) would need
                // their own deferred-execution flow, not this path.
                if days_left <= 0 {
                    // Skip if already mid-negotiation — but a staged
                    // pre-contract also wears the `Trn` badge, and
                    // for him THIS scan is the execution path (the
                    // expiry routing honours the agreed club), so he
                    // must pass through.
                    if (player.statuses.has(PlayerStatusType::Trn)
                        || player.statuses.has(PlayerStatusType::Bid))
                        && player.pending_pre_contract().is_none()
                    {
                        continue;
                    }

                    let last_salary = player.contract.as_ref().map(|c| c.salary).unwrap_or(0);
                    let passport = map.facts(player.country_id);
                    let live_offers = FreeAgentQuote::domestic(country, player, date, map);
                    let search = JobSearch::read(player, date, &live_offers);
                    candidates.push(FreeAgentCandidate {
                        approved_destinations: &[],
                        live_offers: Cow::Owned(live_offers),
                        search,
                        experience: RecruitmentExperience::read(player, date),
                        arrival: ArrivalCandidate::observed(player, date),
                        player_id: player.id,
                        player_name: Cow::Owned(player.full_name.to_string()),
                        club_id: club.id,
                        club_name: Cow::Owned(club.name.clone()),
                        ability: AbilityEstimator::level_on(player, date),
                        // Signing decisions read the observable
                        // ceiling, never hidden biological PA.
                        potential: PotentialEstimator::observable_ceiling(player, date),
                        recent_growth: PotentialEstimator::recent_growth(player, date),
                        age: player.age(date),
                        position_group: player.position().position_group(),
                        days_to_expiry: days_left,
                        nationality_country_reputation: passport.map_or(0, |f| f.reputation),
                        nationality_region: passport.map_or_else(
                            || ScoutingRegion::from_country(country.continent_id, &country.code),
                            |f| f.region,
                        ),
                        nationality_country_code: Cow::Owned(passport.map_or_else(
                            || {
                                if player.country_id == country.id {
                                    country.code.clone()
                                } else {
                                    String::new()
                                }
                            },
                            |f| f.code.clone(),
                        )),
                        nationality_continent_id: passport.map_or(0, |f| f.continent_id),
                        nationality_country_id: player.country_id,
                        // Expiring contracts haven't entered the
                        // market yet — pressure is zero, the player
                        // is just transitioning. The new gates fall
                        // back to the original behaviour for them
                        // because `reference_reputation` matches
                        // the buyer's country rep exactly.
                        career_pressure: search.map_or(0.0, |s| s.pressure),
                        days_free: search.map_or(0, |s| s.days_on_market(date)),
                        reference_reputation: country.reputation,
                        last_salary,
                        last_country_reputation: country.reputation,
                        last_league_reputation: country.reputation,
                        world_reputation: player.player_attributes.world_reputation,
                        current_reputation: player.player_attributes.current_reputation,
                        ambition_drive: (player.attributes.ambition / 20.0).clamp(0.0, 1.0),
                        professionalism_norm: (player.attributes.professionalism / 20.0)
                            .clamp(0.0, 1.0),
                        // Expiring-contract candidates aren't on the
                        // open market yet — no accumulated pity.
                        failed_approach_streak: 0,
                        history: Default::default(),
                        is_global_pool: false,
                        // An expiring domestic contract is, by
                        // construction, a man playing right here,
                        // and the division he plays in is one he does
                        // not refuse.
                        last_country_id: country.id,
                        level_floor: player.level_floor(date, division),
                        let_go_by: 0,
                    });
                }
            }
        }

        // Final-chance renewal: before the release sweep clears expired
        // contracts, the owning club makes one synchronous renewal attempt
        // (real clubs don't watch a player they want walk out on expiry day
        // without a last offer). Accepted players carry a fresh contract and
        // leave the free-agent flow entirely; rejected ones continue into
        // the release sweep unchanged.
        let renewed_player_ids =
            FreeAgentPass::run_expiry_day_renewals(country, date, &expired_player_ids);
        candidates.retain(|c| !renewed_player_ids.contains(&c.player_id));

        (candidates, expired_player_ids, renewed_player_ids)
    }

    /// The players the rest of the world has put in its "move on a free" pool,
    /// plus the release sweep over whoever here is still expired.
    fn add_global_pool<'a>(
        country: &mut Country,
        world: &FreeAgentWorld<'a>,
        candidates: &mut Vec<FreeAgentCandidate<'a>>,
        expiry: &ExpiryOutcome,
        date: NaiveDate,
    ) {
        let global_pool = world.global_pool;
        let expired_player_ids = &expiry.expired;
        let renewed_player_ids = &expiry.renewed;

        // Pass 1b: Include the global "Move on Free" pool — players who live
        // outside any country's roster in `sim.free_agents`. Without this
        // step, manually-released players are invisible to club AI: only
        // contract-expiry candidates above would ever get signed. Use
        // club_id=0 / club_name="Free Agent" as the synthetic "from" so the
        // matching filter in Pass 2 (`c.club_id != club.id`) and the Pass 3
        // splitter (`from_club_id == 0` → defer to caller) both work.
        candidates.reserve(global_pool.len());
        for fa in global_pool {
            candidates.push(FreeAgentCandidate {
                approved_destinations: &fa.approved_destinations,
                search: fa.search,
                live_offers: Cow::Borrowed(&fa.live_offers),
                experience: fa.experience.clone(),
                arrival: fa.arrival,
                player_id: fa.player_id,
                player_name: Cow::Borrowed(&fa.player_name),
                club_id: 0,
                club_name: Cow::Borrowed("Free Agent"),
                ability: fa.ability,
                potential: fa.potential,
                recent_growth: fa.recent_growth,
                age: fa.age,
                position_group: fa.position_group,
                days_to_expiry: 0,
                nationality_country_reputation: fa.nationality_country_reputation,
                nationality_region: fa.nationality_region,
                nationality_country_code: Cow::Borrowed(&fa.nationality_country_code),
                nationality_continent_id: fa.nationality_continent_id,
                nationality_country_id: fa.nationality_country_id,
                career_pressure: fa.career_pressure,
                days_free: fa.days_free,
                reference_reputation: fa.reference_reputation,
                last_salary: fa.last_salary,
                last_country_reputation: fa.last_country_reputation,
                last_league_reputation: fa.last_league_reputation,
                world_reputation: fa.world_reputation,
                current_reputation: fa.current_reputation,
                ambition_drive: fa.ambition_drive,
                professionalism_norm: fa.professionalism_norm,
                failed_approach_streak: fa.failed_approach_streak,
                history: fa.history,
                is_global_pool: true,
                last_country_id: fa.last_country_id,
                level_floor: fa.level_floor,
                let_go_by: fa.let_go_by,
            });
        }

        // Release players with expired contracts. Players who accepted the
        // expiry-day renewal above are no longer expired — skip them, and
        // keep their shortlist/scouting interest intact (they're still
        // legitimate transfer targets under contract).
        for &player_id in expired_player_ids {
            if renewed_player_ids.contains(&player_id) {
                continue;
            }
            for club in &mut country.clubs {
                for team in &mut club.teams.teams {
                    if let Some(player) =
                        team.players.players.iter_mut().find(|p| p.id == player_id)
                    {
                        debug!(
                            "Contract expired: player {} ({}) released from {}",
                            player.full_name, player_id, club.name
                        );
                        if let Some(primary) = player.contract.as_mut() {
                            let signing_bonus = primary.take_signing_bonus();
                            if signing_bonus > 0 {
                                club.finance.signing_bonuses_due.push((
                                    player_id,
                                    date,
                                    signing_bonus,
                                ));
                            }
                        }
                        player.contract = None;
                        break;
                    }
                }
            }
            // A freshly-released player is no longer a transfer target at his
            // old club, and he cannot be on any other club's loan-out list —
            // drop shortlist, scouting, and loan-out entries everywhere.
            ApproachPass::clear_player_interest(country, player_id);
        }
    }

    /// Clubs see the same roster and pool all day. Rank their requests in
    /// parallel, then use the original club and request order for every
    /// claim, rejection and random draw.
    fn match_to_clubs(
        country: &mut Country,
        market: &FreeAgentMarket<'_>,
        state: &mut MatchState<'_>,
    ) {
        if market.max_signings_per_day == 0 {
            return;
        }
        // Only a few requests can become direct signings each day. Keep
        // several parallel jobs ready without ranking every remaining club
        // once that limit is reached. Earlier bids change only the bidder's
        // plan. Later clubs still rank against the same daily snapshot.
        const BATCH: usize = 32;
        for start in (0..country.clubs.len()).step_by(BATCH) {
            let end = (start + BATCH).min(country.clubs.len());
            let boards: Vec<_> = (start..end)
                .into_par_iter()
                .with_min_len(4)
                .filter_map(|i| Self::rank_club(country, i, &country.clubs[i], market))
                .collect();
            for (buyer, requests) in boards {
                for request in requests {
                    Self::serve_request(country, &buyer, request, market, state);
                    if state.signings.len() - state.emergency_signing_count
                        >= market.max_signings_per_day
                    {
                        return;
                    }
                }
            }
        }
    }

    fn rank_club<'a>(
        country: &Country,
        index: usize,
        club: &Club,
        market: &FreeAgentMarket<'a>,
    ) -> Option<(Bidder, Vec<RankedRequest<'a>>)> {
        let registration = market.registration;
        if club.teams.teams.is_empty() {
            return None;
        }

        let plan = &club.transfer_plan;
        if !plan.initialized {
            return None;
        }

        // Check unfulfilled transfer requests
        let mut unfulfilled = plan
            .transfer_requests
            .iter()
            .filter(|r| {
                r.status != TransferRequestStatus::Fulfilled
                    && r.status != TransferRequestStatus::Abandoned
                    && r.status != TransferRequestStatus::Negotiating
            })
            .peekable();
        unfulfilled.peek()?;

        // Pre-compute the buyer's tier anchors. Used for role
        // inference and the quality-fit band — the same numbers
        // every rolling-CA gate in the project relies on. The tier
        // anchor curves are calibrated for `overall_score()` (home /
        // national / world blend); reading raw `world` — usually the
        // lowest of the three — understated every buyer's band and
        // biased the whole pool toward `AboveMaximumAbility`.
        let main_team = club.first_team();
        let ladder = main_team?.squad_ladder();
        let buyer_club_score = main_team
            .map(|t| t.reputation.overall_score().clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let buyer_league_reputation = country
            .club_league(club.id)
            .map(|league| league.reputation)
            .unwrap_or(0);
        // Man-management is the closest analogue to "negotiator
        // skill" in the staff attribute schema. Staff skills run
        // 0..20, scaled to 0..100 here so it slots into the
        // calculator's percentage-style negotiation factor.
        let negotiator = main_team.and_then(|t| t.staffs.find_negotiator());
        let buyer_negotiator_skill = negotiator
            .map(|s| (s.staff_attributes.mental.man_management as u32 * 5).min(100) as u8)
            .unwrap_or(50);
        // The quota is a squad fact, so it is counted once per club and
        // not once per open request.
        let buyer_foreign_slots = registration.count(club);
        let buyer_benefactor = club.board.ownership.benefactor;

        let buyer = FreeAgentBuyer {
            club,
            ladder,
            fit: OnceCell::new(),
            youth: OnceCell::new(),
            club_score: buyer_club_score,
            league_reputation: buyer_league_reputation,
            negotiator_skill: buyer_negotiator_skill,
            foreign_slots: buyer_foreign_slots,
            benefactor: buyer_benefactor,
        };

        let requests = unfulfilled
            .filter(|r| ClubView::can_accept_for(club, r.youth_team()))
            .map(|r| Self::ranked_candidates(&buyer, r, market))
            .collect();
        Some((
            Bidder {
                id: club.id,
                index,
                club_score: buyer.club_score,
                league_reputation: buyer.league_reputation,
                negotiator_skill: buyer.negotiator_skill,
                negotiator_staff_id: negotiator.map(|staff| staff.id),
            },
            requests,
        ))
    }

    fn serve_request(
        country: &mut Country,
        buyer: &Bidder,
        request: RankedRequest<'_>,
        market: &FreeAgentMarket<'_>,
        state: &mut MatchState<'_>,
    ) {
        let group = request.brief.group;
        if state.recorder.commitments.occupied(buyer.id, group)
            || state
                .signings
                .iter()
                .any(|signing| signing.lands_in(buyer.id, group))
        {
            return;
        }
        for (player, reason) in request.blocked {
            if !state.claimed.contains(&player) {
                state.recorder.record(player, reason);
            }
        }
        let mut budget = ReviewBudget::new(market.config.free_agent_attempts_per_request);
        for (candidate, _, role) in request.ranked {
            if budget.exhausted() {
                break;
            }
            if state.claimed.contains(&candidate.player_id)
                || state
                    .recorder
                    .commitments
                    .contacted(buyer.id, candidate.player_id)
                || !budget.review(candidate.is_global_pool)
            {
                continue;
            }
            let outcome = Self::try_candidate(
                country,
                buyer,
                &request.brief,
                candidate,
                role,
                market,
                state,
            );
            match outcome {
                CandidateOutcome::Next => continue,
                CandidateOutcome::Refused if candidate.is_global_pool => budget.approached(),
                CandidateOutcome::Refused => (),
                CandidateOutcome::Filled => {
                    state.claimed.insert(candidate.player_id);
                    break;
                }
            }
        }
    }

    fn buyer_context<'a>(
        buyer: &'a FreeAgentBuyer<'a>,
        market: &'a FreeAgentMarket<'a>,
        request: &TransferRequest,
    ) -> RequestBuyerContext<'a> {
        let group = request.position.position_group();
        RequestBuyerContext {
            youth_place: request.youth_team().is_some_and(|team| {
                buyer
                    .youth
                    .get_or_init(|| YouthRecruitment::at(buyer.club, market.date))
                    .offers(team, group, YouthRecruitment::MIN_AGE)
            }),
            club_id: buyer.club.id,
            club_score: buyer.club_score,
            league_reputation: buyer.league_reputation,
            negotiator_skill: buyer.negotiator_skill,
            country_reputation: market.buyer_country_reputation,
            continent_id: market.buyer_continent_id,
            region_prestige: market.buyer_region_prestige,
            visibility: market.visibility,
            foreign_slots: buyer.foreign_slots,
            benefactor: buyer.benefactor,
            ladder: &buyer.ladder,
            fit: buyer.fit.get_or_init(|| {
                SquadFitSnapshot::by_group(buyer.club, market.date, *market.registration)
            })[group.index()],
        }
    }

    fn ranked_candidates<'a>(
        buyer: &FreeAgentBuyer<'_>,
        request: &TransferRequest,
        market: &FreeAgentMarket<'a>,
    ) -> RankedRequest<'a> {
        let buyer_ctx = Self::buyer_context(buyer, market, request);
        let group = request.position.position_group();
        let is_depth_request = request.is_emergency_free_agent_depth();
        let mut ranked = Vec::new();
        let group_candidates = &market.by_group[group.index()];
        let mut blocked = Vec::with_capacity(group_candidates.len());
        for &candidate in group_candidates {
            if candidate.was_let_go_by(buyer.club.id) {
                continue;
            }
            match RequestCandidateGates::evaluate(
                candidate,
                &buyer_ctx,
                request,
                group,
                is_depth_request,
                market.ability_slack,
            ) {
                Ok(role) => {
                    let priority = RequestCandidateOrdering::priority(
                        candidate, &buyer_ctx, request, group, role,
                    );
                    ranked.push((candidate, priority, role));
                }
                Err(reason) => {
                    if candidate.is_global_pool {
                        blocked.push((candidate.player_id, reason));
                    }
                }
            }
        }
        ranked.sort_by(RequestCandidateOrdering::cmp);
        let limit = market.config.free_agent_attempts_per_request;
        if limit > 0 && ranked.get(limit - 1).is_some_and(|r| r.0.is_global_pool) {
            ReviewBudget::rotate(
                &mut ranked,
                limit,
                market.date,
                buyer.club.id,
                request.id,
                |(man, score, _)| {
                    (
                        man.player_id,
                        *score,
                        man.experience.recognition(),
                        man.overlooked(),
                    )
                },
            );
        }
        RankedRequest {
            brief: RequestBrief {
                id: request.id,
                reason: request.reason.as_signing_reason_key(),
                group,
                is_depth_request,
                urgency_bonus: Self::request_urgency(request),
            },
            ranked,
            blocked,
        }
    }

    fn request_urgency(request: &TransferRequest) -> f32 {
        match request.reason {
            TransferNeedReason::SquadPadding => 10.0,
            TransferNeedReason::FormationGap => 7.0,
            TransferNeedReason::DepthCover => 5.0,
            TransferNeedReason::CheapReinforcement => 4.0,
            TransferNeedReason::QualityUpgrade => 3.0,
            _ => 2.0,
        }
    }

    fn fits_brief(
        country: &Country,
        buyer: &Bidder,
        brief: &RequestBrief,
        best: &FreeAgentCandidate,
        terms: EmergencySignedTerms,
        market: &FreeAgentMarket,
    ) -> bool {
        let club = &country.clubs[buyer.index];
        let role = terms.role;
        let Some(request) = club
            .transfer_plan
            .transfer_requests
            .iter()
            .find(|r| r.id == brief.id)
        else {
            return false;
        };
        if request.division_shortfall > 0 {
            let quote = ShirtQuote::new(
                0.0,
                terms.annual_wage,
                f64::from(terms.contract_years),
                best.age,
                best.arrival.level,
                false,
            );
            if !quote.competitive_free(country, club, request, market.date) {
                return false;
            }
        }

        if request.reason == TransferNeedReason::DevelopmentSigning {
            log::debug!(target: "recruitment_census",
                "development_case day={} buyer={} player={} request={} route=free \
                 age={} min={} max={} level={} ceiling={} growth={} role={role:?}",
                market.date, buyer.id, best.player_id, brief.id, best.age,
                request.preferred_age_min, request.preferred_age_max, best.arrival.level,
                best.potential, best.recent_growth,
            );
        }
        true
    }

    /// Roll the approach chance, then stage an offer or sign the player.
    fn try_candidate(
        country: &mut Country,
        buyer: &Bidder,
        brief: &RequestBrief,
        best: &FreeAgentCandidate<'_>,
        role: BuyerRoleFit,
        market: &FreeAgentMarket<'_>,
        state: &mut MatchState<'_>,
    ) -> CandidateOutcome {
        if !best.may_join(country, country.clubs[buyer.index].id)
            || !Self::request_roll(buyer, brief, best, market, state)
        {
            return CandidateOutcome::Next;
        }
        let pricing = FreeAgentOfferPricing::compute(
            best,
            brief.group,
            role,
            buyer.club_score,
            buyer.league_reputation,
            buyer.negotiator_skill,
            market.buyer_country_reputation,
        );
        let terms = pricing.signed_terms(best);
        let club = &country.clubs[buyer.index];
        if !Self::fits_brief(country, buyer, brief, best, terms, market) {
            return CandidateOutcome::Next;
        }
        let (personal_opening, _) = RecruitmentPitch::for_offer(
            country,
            buyer.id,
            best.player_id,
            Some(brief.id),
            &PersonalTermsOffer::default(),
            market.date,
        );
        let reason = TransferReason::key(brief.reason);
        let request = Some(brief.id);
        let place = if best.is_global_pool {
            let Some(place) =
                state
                    .recorder
                    .proposal(country, club, market.date, best, terms, &reason, request)
            else {
                return CandidateOutcome::Next;
            };
            Some(place)
        } else {
            None
        };
        if brief.is_depth_request || personal_opening {
            let action = Self::depth_offer(country, buyer, brief, best, terms, market);
            if !FreeAgentNegotiationStager::stage(
                country,
                action,
                market.date,
                state.global_offered_ids,
            ) {
                return CandidateOutcome::Next;
            }
            state.staged.insert(best.player_id);
            state.recorder.commitments.contact(buyer.id, best.player_id);
            state
                .recorder
                .commitments
                .claim(buyer.id, brief.group, None);
            return CandidateOutcome::Filled;
        }
        state.recorder.offer(buyer.id, best);
        if (best.is_global_pool || best.search.is_some())
            && let Some(outcome) = Self::answer(buyer, brief, best, pricing, market, state)
        {
            return outcome;
        }
        if !best.is_global_pool
            && best.search.is_none()
            && IntegerUtils::random(1, 1000) as f32 / 1000.0
                > best.floor_allows(buyer.league_reputation)
        {
            return CandidateOutcome::Next;
        }

        state
            .recorder
            .commitments
            .claim(buyer.id, brief.group, place);
        state.signings.push(FreeAgentSigning::for_opening(
            best,
            buyer.id,
            reason,
            terms,
            brief.group,
            request,
        ));
        CandidateOutcome::Filled
    }

    fn request_roll(
        _buyer: &Bidder,
        brief: &RequestBrief,
        best: &FreeAgentCandidate,
        market: &FreeAgentMarket,
        state: &mut MatchState,
    ) -> bool {
        let daily_chance = Self::daily_chance(best, brief.urgency_bonus, market.config);
        #[cfg(feature = "career-census")]
        if best.is_global_pool {
            PoolEvent::Review(
                best.player_id,
                _buyer.id,
                if brief.is_depth_request {
                    "depth"
                } else {
                    "request"
                },
            )
            .record();
        }
        let passed = Self::approach_roll(best, daily_chance, &mut state.recorder);
        #[cfg(feature = "career-census")]
        if !passed && best.is_global_pool {
            PoolEvent::Miss(best.player_id, _buyer.id).record();
        }
        passed
    }

    fn daily_chance(
        best: &FreeAgentCandidate<'_>,
        urgency_bonus: f32,
        config: &TransferConfig,
    ) -> f32 {
        if best.is_global_pool {
            FreeAgentMarketCalculator::daily_signing_chance(
                best.career_pressure,
                best.ability,
                urgency_bonus
                    + FreeAgentMarketCalculator::pity_bonus(best.failed_approach_streak)
                    + config.fresh_high_ability_bonus(best.days_free, best.ability),
            )
        } else {
            config.daily_signing_chance(best.ability, best.potential, best.age)
        }
    }

    fn approach_roll(
        best: &FreeAgentCandidate<'_>,
        daily_chance: f32,
        recorder: &mut BlockReasonRecorder,
    ) -> bool {
        let roll = IntegerUtils::random(1, 1000) as f32 / 10.0;
        if roll > daily_chance {
            if best.is_global_pool {
                recorder.record(best.player_id, FreeAgentBlockReason::DailyChanceRollFailed);
            }
            return false;
        }
        true
    }

    fn depth_offer(
        country: &Country,
        buyer: &Bidder,
        brief: &RequestBrief,
        best: &FreeAgentCandidate<'_>,
        terms: EmergencySignedTerms,
        market: &FreeAgentMarket<'_>,
    ) -> DepthNegotiationAction {
        let group = brief.group;
        let selling_rep = if best.is_global_pool {
            (best.reference_reputation as f32 / 10_000.0).clamp(0.0, 1.0)
        } else {
            country
                .clubs
                .iter()
                .find(|club| club.id == best.club_id)
                .and_then(|club| club.first_team())
                .map(|team| team.reputation.overall_score().clamp(0.0, 1.0))
                .unwrap_or(0.3)
        };
        let player_ambition = best.ambition_drive;
        let negotiator_staff_id = buyer.negotiator_staff_id;
        DepthNegotiationAction {
            evidence: market
                .visibility
                .observation(buyer.id, &best.experience)
                .cloned(),
            observed: best.arrival,
            player_id: best.player_id,
            player_name: best.player_name.to_string(),
            from_club_id: best.club_id,
            from_club_name: best.club_name.to_string(),
            to_club_id: buyer.id,
            request_id: brief.id,
            arrival: FreeAgentArrival {
                group,
                ability: best.ability,
                potential: best.potential,
                age: best.age,
            },
            terms,
            selling_rep,
            buying_rep: buyer.club_score,
            buying_league_reputation: buyer.league_reputation,
            negotiator_staff_id,
            player_age: best.age,
            player_ambition,
            is_global_pool: best.is_global_pool,
            level_floor: best.level_floor,
            reason: TransferReason::key(brief.reason),
        }
    }

    fn answer(
        buyer: &Bidder,
        brief: &RequestBrief,
        best: &FreeAgentCandidate,
        pricing: FreeAgentOfferPricing,
        market: &FreeAgentMarket<'_>,
        state: &mut MatchState<'_>,
    ) -> Option<CandidateOutcome> {
        let buyer_club_score = buyer.club_score;
        let buyer_league_reputation = buyer.league_reputation;
        let group = brief.group;
        let buyer_country_reputation = market.buyer_country_reputation;
        let recorder = &mut state.recorder;
        let global_offered_ids = &mut *state.global_offered_ids;
        let global_rejected_ids = &mut *state.global_rejected_ids;

        let rep_drop = FreeAgentMarketCalculator::rep_drop_allowed(
            best.career_pressure,
            best.age,
            best.ability,
        );
        let min_ca = FreeAgentMarketCalculator::min_acceptable_ca(
            buyer_club_score,
            group,
            best.career_pressure,
        );
        let max_ca = FreeAgentMarketCalculator::max_acceptable_ca(
            buyer_club_score,
            group,
            best.career_pressure,
        );
        let wage_fit =
            FreeAgentMarketCalculator::wage_score(pricing.offer_wage, pricing.reservation_wage);
        let prob = best.willingness(
            buyer.id,
            &pricing,
            FreeAgentMarketCalculator::prestige_score(
                buyer_country_reputation,
                best.reference_reputation,
                rep_drop,
            ),
            FreeAgentMarketCalculator::quality_fit_score(best.ability, min_ca, max_ca),
        ) * best.floor_allows(buyer_league_reputation);
        let acceptance_roll = IntegerUtils::random(1, 1000) as f32 / 1000.0;
        // Every roll is an "offer received" — the player
        // got a concrete approach today. Track separately
        // whether they accepted so the pool-side state can
        // bump `offers_rejected_total` only on declines.
        if best.is_global_pool {
            #[cfg(feature = "career-census")]
            pricing
                .signed_terms(best)
                .observe(best.player_id, buyer.id, "request");
            global_offered_ids.push(best.player_id);
        }
        if acceptance_roll > prob {
            if best.is_global_pool {
                #[cfg(feature = "career-census")]
                PoolEvent::Refused(best.player_id, buyer.id).record();
                global_rejected_ids.push(best.player_id);
            }
            // A clearly-underwater wage is the most
            // informative cause; otherwise it was the
            // overall composition.
            recorder.record(
                best.player_id,
                if wage_fit < 0.35 {
                    FreeAgentBlockReason::WageReservationMismatch
                } else {
                    FreeAgentBlockReason::AcceptanceRollFailed
                },
            );
            return Some(CandidateOutcome::Refused);
        }

        None
    }

    /// Pass 3 — turn every staged signing into a real move.
    fn commit(
        country: &mut Country,
        date: NaiveDate,
        signings: Vec<FreeAgentSigning>,
        candidates: &[FreeAgentCandidate<'_>],
        ledger: &mut FreeAgentLedger<'_>,
    ) -> Vec<GlobalFreeAgentSigning> {
        let mut global_signings = Vec::new();
        for signing in signings {
            if signing.from_club_id == 0 {
                let observed = candidates
                    .iter()
                    .find(|candidate| candidate.player_id == signing.player_id);
                if let Some(candidate) = observed
                    && let Some(global) =
                        Self::stage_global_signing(country, signing, candidate.arrival, date)
                {
                    global_signings.push(global);
                }
            } else {
                let observed = candidates.iter().find(|c| c.player_id == signing.player_id);
                Self::execute_domestic_signing(country, date, signing, ledger, observed);
            }
        }
        global_signings
    }

    /// Every free signing gets a negotiation record, so a move that never went
    /// through the paid pipeline still reads like one in history.
    fn record_negotiation(country: &mut Country, date: NaiveDate, signing: &FreeAgentSigning) {
        let negotiator_staff_id = country
            .clubs
            .iter()
            .find(|c| c.id == signing.to_club_id)
            .and_then(|c| c.first_team())
            .and_then(|t| t.staffs.find_negotiator().map(|s| s.id));

        let neg_id = country.transfer_market.next_negotiation_id;
        country.transfer_market.next_negotiation_id += 1;

        let mut offer = TransferOffer::new(
            CurrencyValue::new(0.0, Currency::Usd),
            signing.to_club_id,
            date,
        );
        offer.personal_terms = Some(signing.terms.for_request(&signing.reason));

        let mut negotiation = TransferNegotiation::new(
            neg_id,
            signing.player_id,
            0,
            signing.from_club_id,
            signing.to_club_id,
            offer,
            date,
            0.0,
            0.0,
            0,
            0.0,
        );
        negotiation.negotiator_staff_id = negotiator_staff_id;
        negotiation.reason = signing.reason.clone();
        negotiation.status = NegotiationStatus::Accepted;
        negotiation.phase = NegotiationPhase::MedicalAndFinalization { started: date };
        country
            .transfer_market
            .negotiations
            .insert(neg_id, negotiation);
    }

    fn stage_global_signing(
        country: &mut Country,
        signing: FreeAgentSigning,
        candidate: ArrivalCandidate,
        date: NaiveDate,
    ) -> Option<GlobalFreeAgentSigning> {
        let accepted = signing.terms.for_request(&signing.reason);
        let accepted_role = accepted.squad_status_promise;
        let mut offer = TransferOffer::new(
            CurrencyValue::new(0.0, Currency::Usd),
            signing.to_club_id,
            date,
        )
        .with_personal_terms(accepted);
        ArrivalProjection::offer_requested_team(country, &mut offer, signing.request_id);
        if let Some(mandate) = ArrivalProjection::free_mandate(
            country,
            signing.to_club_id,
            candidate,
            &signing.reason.key,
            signing.request_id,
            date,
        ) && !ArrivalProjection::supports_prospect(country, candidate, &offer, &mandate, date)
        {
            return None;
        }
        if !ArrivalProjection::prepare(country, candidate, &mut offer, false, false, date) {
            return None;
        }
        let projected = offer.personal_terms?;
        if !projected.supports_pool_role(accepted_role) {
            return None;
        }
        country.transfer_market.pool_arrivals.insert(
            (signing.to_club_id, signing.player_id),
            PoolArrival {
                upfront: projected.signing_costs(),
                youth_team: projected.agreed_youth_team(),
                nationality: candidate.nationality,
                annual_wage: signing.terms.annual_wage,
                term: ArrivalTerm::permanent(date, signing.terms.contract_years),
                playing_time: projected.playing_time.clone(),
                fills_group: signing.fills_group,
                request_id: signing.request_id,
            },
        );
        Some(GlobalFreeAgentSigning {
            agreed_terms: Some(projected),
            negotiation_id: None,
            player_id: signing.player_id,
            player_name: signing.player_name,
            buying_country_id: country.id,
            buying_club_id: signing.to_club_id,
            reason: signing.reason,
            terms: Some(signing.terms),
        })
    }

    fn execute_domestic_signing(
        country: &mut Country,
        date: NaiveDate,
        signing: FreeAgentSigning,
        ledger: &mut FreeAgentLedger<'_>,
        observed: Option<&FreeAgentCandidate<'_>>,
    ) {
        let to_club_name = country
            .clubs
            .iter()
            .find(|club| club.id == signing.to_club_id)
            .map(|club| club.name.clone())
            .unwrap_or_default();
        let is_pre_contract = CountryRoster::find(country, signing.player_id)
            .and_then(|p| p.pending_pre_contract())
            .is_some_and(|agreement| agreement.to_club_id == signing.to_club_id);
        if !is_pre_contract
            && !ClubView::can_reserve_offer_during(
                country,
                signing.to_club_id,
                signing.player_id,
                None,
                0.0,
                signing.terms.annual_wage,
                ArrivalTerm::permanent(date, signing.terms.contract_years),
                country
                    .clubs
                    .iter()
                    .find(|c| c.id == signing.to_club_id)
                    .and_then(|c| ClubView::requested_team(c, signing.request_id)),
            )
        {
            return;
        }
        let buying_league_reputation = Self::buying_league_reputation(country, signing.to_club_id);
        let mut deferred =
            Self::free_agent_transfer(&signing, country.id, buying_league_reputation);
        if !Self::project_domestic_arrival(country, &signing, &mut deferred, date) {
            return;
        }

        let choice = observed
            .filter(|_| !is_pre_contract)
            .and_then(|c| c.arrival_at(signing.to_club_id, signing.terms, date));
        if !TransferExecutor::permanent(country, &deferred, date) {
            debug!(
                "Free agent signing rejected: player {} from club {} to club {}",
                signing.player_id, signing.from_club_id, signing.to_club_id
            );
            return;
        }

        if let Some(choice) = choice {
            choice.register(country, signing.player_id, date);
        }
        DevelopmentLoanPathway::stage_after_purchase(
            country,
            signing.to_club_id,
            signing.player_id,
            deferred.personal_terms.as_ref(),
            date,
        );
        Self::record_negotiation(country, date, &signing);
        Self::record_domestic_signing(country, date, &signing, to_club_name);
        ApproachPass::clear_player_interest(country, signing.player_id);
        if let Some(group) = signing.fills_group {
            TransferPlanSync::mark_fulfilled(
                country,
                signing.to_club_id,
                group,
                signing.request_id,
            );
        }

        ledger.domestic_signed_ids.push(signing.player_id);
        ledger.summary.completed_transfers += 1;
        if is_pre_contract {
            ledger.summary.signed_pre_contract += 1;
        }

        debug!(
            "Free agent signing: player {} from club {} to club {}",
            signing.player_id, signing.from_club_id, signing.to_club_id
        );
    }

    fn buying_league_reputation(country: &Country, club_id: u32) -> u16 {
        country
            .clubs
            .iter()
            .find(|club| club.id == club_id)
            .and_then(|club| club.first_team())
            .and_then(|team| team.league_id)
            .and_then(|league_id| {
                country
                    .leagues
                    .leagues
                    .iter()
                    .find(|league| league.id == league_id)
            })
            .map(|league| league.reputation)
            .unwrap_or(0)
    }

    fn project_domestic_arrival(
        country: &Country,
        signing: &FreeAgentSigning,
        deferred: &mut DeferredTransfer,
        date: NaiveDate,
    ) -> bool {
        if let Some(player) = CountryRoster::find(country, signing.player_id) {
            let candidate = ArrivalCandidate::observed(player, date);
            let prior = player
                .pending_pre_contract()
                .filter(|a| a.to_club_id == signing.to_club_id);
            deferred.mandate = prior
                .and_then(|a| a.mandate.as_deref().copied())
                .or_else(|| {
                    ArrivalProjection::free_mandate(
                        country,
                        signing.to_club_id,
                        candidate,
                        &signing.reason.key,
                        signing.request_id,
                        date,
                    )
                });
            if let Some(agreement) = prior {
                if let Some(terms) = &mut deferred.personal_terms {
                    terms.youth_team = agreement.youth_team();
                    terms.playing_time = agreement.playing_time.clone();
                    terms.bridge = deferred.mandate.and_then(|m| m.bridge);
                }
            } else {
                let mut offer = TransferOffer::new(
                    CurrencyValue::new(0.0, Currency::Usd),
                    signing.to_club_id,
                    date,
                );
                offer.personal_terms = deferred.personal_terms.take();
                ArrivalProjection::offer_requested_team(country, &mut offer, signing.request_id);
                if !ArrivalProjection::prepare(country, candidate, &mut offer, false, false, date) {
                    return false;
                }
                if let Some(mandate) = deferred.mandate {
                    let Some(assessed) = ArrivalProjection::project_prospect(
                        country, candidate, &offer, mandate, date,
                    ) else {
                        return false;
                    };
                    deferred.mandate = Some(assessed);
                }
                deferred.personal_terms = offer.personal_terms;
            }
        }
        true
    }

    fn free_agent_transfer(
        signing: &FreeAgentSigning,
        country_id: u32,
        buying_league_reputation: u16,
    ) -> DeferredTransfer {
        DeferredTransfer {
            negotiation_id: None,
            player_id: signing.player_id,
            selling_country_id: country_id,
            selling_club_id: signing.from_club_id,
            buying_country_id: country_id,
            buying_club_id: signing.to_club_id,
            fee: 0.0,
            is_loan: false,
            agreed_annual_wage: Some(signing.terms.annual_wage),
            buying_league_reputation,
            sell_on_percentage: None,
            loan_future_fee: None,
            personal_terms: Some(signing.terms.for_request(&signing.reason)),
            offer_clauses: Vec::new(),
            mandate: None,
        }
    }

    fn record_domestic_signing(
        country: &mut Country,
        date: NaiveDate,
        signing: &FreeAgentSigning,
        to_club_name: String,
    ) {
        country.transfer_market.transfer_history.push(
            CompletedTransfer::new(
                signing.player_id,
                signing.player_name.clone(),
                signing.from_club_id,
                0,
                signing.from_club_name.clone(),
                signing.to_club_id,
                to_club_name,
                date,
                CurrencyValue::new(0.0, Currency::Usd),
                TransferType::Free,
            )
            .with_reason(signing.reason.clone())
            .with_origin_country(country.id),
        );
    }
}

#[cfg(test)]
mod released_appearance_tests {
    use super::*;
    use crate::club::player::statistics::TestDisplay;
    use crate::competitions::global::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::continent::competitions::{CompetitionStage, CompetitionTier};
    use crate::league::result::appearances::Madrid;
    use crate::transfers::market::map::{MarketCountryFacts, RegionPrestigeTable};
    use crate::transfers::pipeline::TransferNeedPriority;
    use crate::transfers::tests::kit::TestDate;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer};
    use crate::utils::random::engine::RandomEngine;
    use crate::{PlayerPositionType, SimulatorData, StaffCollection, StaffPosition, StaffStub};
    use crate::{StaffClubContract, StaffStatus};
    use rustc_hash::FxHashMap;
    use std::collections::BTreeMap;

    #[test]
    fn only_observed_wait_and_an_actual_employer_follow_a_player_into_the_pool() {
        use crate::PlayerSquadStatus;
        use crate::club::player::transfer::ReleaseContext;
        use chrono::Duration;
        let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let mut player = TestPlayer::new(700).country_id(71).build();
        let facts = FxHashMap::from_iter([(71, (3500, 7, "br".to_owned()))]);
        let imported = GlobalFreeAgentPool::summary_for_player(&mut player, date, &facts);
        assert_eq!(
            (imported.history.wait, imported.history.employer),
            (0, None)
        );
        let next = date + Duration::days(91);
        let waiting = GlobalFreeAgentPool::summary_for_player(&mut player, next, &facts);
        assert!(waiting.history.overlooked(false));
        assert!(!waiting.history.overlooked(true));
        player.on_offer_received(next);
        let offered =
            GlobalFreeAgentPool::summary_for_player(&mut player, next.succ_opt().unwrap(), &facts);
        assert_eq!(offered.history.wait, 1);
        for country in [42, 78] {
            player.clear_free_agent_state();
            player.enter_free_agent_market(ReleaseContext {
                date: next,
                last_club_id: Some(10),
                last_country_id: Some(country),
                last_country_reputation: 4000,
                last_league_reputation: 4200,
                last_salary: 12000,
                last_club_reputation_score: 0.45,
                last_squad_status: PlayerSquadStatus::FirstTeamRegular,
            });
            let fresh = GlobalFreeAgentPool::summary_for_player(&mut player, next, &facts);
            assert_eq!(
                (fresh.history.wait, fresh.history.employer),
                (0, Some(country))
            );
            assert_eq!(fresh.let_go_by, 10);
            assert_eq!(fresh.nationality_country_id, 71);
        }
    }

    #[test]
    fn a_foreign_national_available_locally_still_needs_a_foreign_slot() {
        use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer};
        let date = NaiveDate::from_ymd_opt(2028, 7, 1).unwrap();
        let mut player = TestPlayer::new(700).country_id(71).build();
        player.contract = None;
        let seller = TestClub::new(10).players(vec![player]).build();
        let buyer = TestClub::new(20).build();
        let mut country = TestCountry::new(42)
            .code("ml")
            .clubs(vec![seller, buyer])
            .build();
        country.regulations.foreign_player_limit = Some(0);
        let (candidates, _, _) =
            FreeAgentMarketPass::expiring_here(&mut country, date, &MarketMap::default());
        let candidate = candidates.iter().find(|p| p.player_id == 700).unwrap();
        assert_eq!(
            (candidate.nationality_country_id, candidate.last_country_id),
            (71, 42)
        );
        assert!(
            !candidate
                .nationality_country_code
                .eq_ignore_ascii_case("ml")
        );
        let quota =
            SquadRegistrationLimits::new(country.id, &country.regulations).count(&country.clubs[1]);
        assert!(quota.would_block(candidate.nationality_country_id));
        assert!(!quota.would_block(country.id));
    }

    #[test]
    fn first_search_after_release_keeps_the_competition_and_two_foreign_observers() {
        let _random = RandomEngine::hold_seed_for_test(17);
        RandomEngine::with_country_stream(1717, || {
            let released = NaiveDate::from_ymd_opt(2027, 4, 6).unwrap();
            let mut clubs = Vec::new();
            let mut facts = FxHashMap::default();
            for (id, code, continent) in [(1, "es", 1), (2, "jp", 4), (3, "au", 5), (4, "cm", 0)] {
                let club_id = id * 100;
                let mut club = TestClub::new(club_id)
                    .location_country_id(id)
                    .reputation(3500)
                    .balance(40_000_000)
                    .build();
                if id == 1 {
                    for (id, cup, minutes) in [
                        (70, false, &[8, 3][..]),
                        (71, true, &[8, 3][..]),
                        (72, false, &[][..]),
                    ] {
                        let mut player = Madrid::recruitment_player(
                            cup.then_some((
                                CompetitionTier::EuropaLeague,
                                CompetitionStage::QuarterFinals,
                            )),
                            minutes,
                            false,
                        );
                        player.id = id;
                        player.country_id = 1;
                        player.contract = None;
                        // Identical football and wages on every other part of the scout's sheet.
                        let matched = TestPlayer::new(id)
                            .position(PlayerPositionType::Striker)
                            .ability(95)
                            .potential(115)
                            .skills_match_ability()
                            .proven()
                            .fit()
                            .build();
                        player.skills = matched.skills;
                        player.positions = matched.positions;
                        TestDisplay::preseason(&mut player, TestDate::on(2027, 1, 1), 95);
                        player.player_attributes = matched.player_attributes;
                        club.teams.main_mut().unwrap().players.add(player);
                    }
                } else if id != 4 {
                    let mut scout = StaffStub::build();
                    scout.id = id + 50;
                    scout.contract = Some(StaffClubContract::new(
                        40_000,
                        released + chrono::Duration::days(700),
                        StaffPosition::Scout,
                        StaffStatus::Active,
                    ));
                    scout.staff_attributes.knowledge.known_regions =
                        vec![ScoutingRegion::WesternEurope];
                    club.teams.main_mut().unwrap().staffs = StaffCollection::new(vec![scout]);
                }
                facts.insert(
                    id,
                    MarketCountryFacts {
                        id,
                        code: code.into(),
                        continent_id: continent,
                        region: ScoutingRegion::from_country(continent, code),
                        reputation: 3500,
                        top_flight_reputation: 3500,
                        median_top_flight_wage: 60_000,
                    },
                );
                let mut buyers = vec![club];
                if id == 1 {
                    buyers.push(
                        TestClub::new(101)
                            .location_country_id(1)
                            .reputation(3500)
                            .balance(40_000_000)
                            .build(),
                    );
                }
                clubs.push(
                    TestCountry::new(id)
                        .continent_id(continent)
                        .code(code)
                        .reputation(3500)
                        .clubs(buyers)
                        .build(),
                );
            }
            let map = MarketMap::new(Default::default(), facts);
            let mut world = SimulatorData::new(
                released.and_hms_opt(12, 0, 0).unwrap(),
                vec![Continent::new(1, "World".into(), clubs, vec![])],
                GlobalCompetitions::new(vec![]),
            );
            world.sweep_released_to_free_agents();
            let _prestige = RegionPrestigeTable::hold_for_test(&map);
            let pool = GlobalFreeAgentPool::snapshot(&mut world, released);
            let config = TransferConfig::default();
            let foreign = FreeAgentWorld {
                global_pool: &pool,
                market_map: &map,
                config: &config,
            };
            let mut counts = [0; 3];
            let mut approaches = BTreeMap::new();
            for country in &mut world.continents[0].countries {
                let id = country.id;
                let candidates = FreeAgentMarketPass::candidates(country, released, &foreign);
                let visible =
                    FreeAgentMarketVisibility::build(id, &map, &candidates).with_clubs(country);
                for (slot, player) in [70, 71, 72].into_iter().enumerate() {
                    let man = candidates.iter().find(|c| c.player_id == player).unwrap();
                    assert_eq!((man.history.employer, man.history.wait), (Some(1), 0));
                    assert_eq!(man.experience.appearances(), if slot == 2 { 0 } else { 2 });
                    if id == 1 {
                        assert!(visible.club_sees(100, man, 0));
                        continue;
                    }
                    if visible.club_sees(id * 100, man, 0) {
                        counts[slot] += 1;
                    }
                    if slot == 1 && id != 4 {
                        let seen = visible.observation(100 * id, &man.experience).unwrap();
                        assert_eq!(
                            seen.example.context.round,
                            Some(CompetitionStage::QuarterFinals)
                        );
                        assert_eq!(seen.side_total.minutes, Some(11));
                    }
                }
                let club = country.clubs.last_mut().unwrap();
                club.transfer_plan.initialized = true;
                club.transfer_plan
                    .transfer_requests
                    .push(TransferRequest::new(
                        1,
                        PlayerPositionType::Striker,
                        TransferNeedPriority::Critical,
                        TransferNeedReason::QualityUpgrade,
                        35,
                        100,
                        2_000_000.0,
                    ));
                for offset in 0..28 {
                    let date = released + chrono::Duration::days(offset);
                    let mut offered = vec![];
                    let mut ledger = FreeAgentLedger {
                        summary: &mut TransferActivitySummary::new(),
                        domestic_signed_ids: &mut vec![],
                        global_offered_ids: &mut offered,
                        global_rejected_ids: &mut vec![],
                        global_blocked: &mut vec![],
                    };
                    RandomEngine::with_country_stream(
                        (i64::from(id) * 100 + offset) as u64,
                        || FreeAgentMarketPass::run(country, date, &foreign, &mut ledger),
                    );
                    for player in offered {
                        approaches.entry((id, player)).or_insert(offset);
                    }
                    if approaches.contains_key(&(id, 71)) {
                        break;
                    }
                }
            }
            println!(
                "released first offers (country, player) => days since release {approaches:?}"
            );
            for pid in [70, 71] {
                for foreign in [false, true] {
                    let stages = [
                        InterestStage::Watch,
                        InterestStage::Enquiry,
                        InterestStage::Offer,
                    ]
                    .map(|stage| {
                        world.continents[0]
                            .countries
                            .iter()
                            .filter(|c| (c.id != 1) == foreign)
                            .flat_map(|c| &c.clubs)
                            .filter(|c| {
                                c.transfer_plan
                                    .appearance_interest
                                    .get(&pid)
                                    .is_some_and(|rows| rows.iter().any(|r| r.stage == stage))
                            })
                            .count()
                    });
                    println!(
                        "released player={pid} foreign={foreign} distinct (watch, enquiry, offer)={stages:?}"
                    );
                }
            }
            assert!(
                approaches.contains_key(&(1, 71))
                    && approaches.contains_key(&(2, 71))
                    && approaches.contains_key(&(3, 71))
            );
            assert!(!approaches.contains_key(&(2, 70)) && !approaches.contains_key(&(4, 71)));
            assert!(counts[1] >= 2 && counts[1] > counts[0], "{counts:?}");
            assert_eq!(counts[0], counts[2]);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::staff::coach::projection::BorrowerPlayingTime;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
    use crate::{PlayerPositionType, PlayerSquadStatus};

    impl FreeAgentSigning {
        fn test_offer(role: BuyerRoleFit, wage: u32) -> Self {
            Self {
                player_id: 12,
                player_name: "New signing".into(),
                from_club_id: 1,
                from_club_name: "Seller".into(),
                to_club_id: 2,
                reason: TransferReason::key("free_agent"),
                fills_group: None,
                request_id: None,
                terms: EmergencySignedTerms {
                    pitch: None,
                    pitch_eligible: None,
                    annual_wage: wage,
                    contract_years: 2,
                    role,
                },
            }
        }
    }

    #[test]
    fn free_choice_f01() {
        use chrono::Duration;
        let date = TestDate::today();
        let willingness = |days| {
            let mut player = TestPlayer::new(12)
                .country_id(1)
                .age(34)
                .ability(115)
                .build();
            player.contract = None;
            player.ensure_free_agent_state(date - Duration::days(days), 4500);
            let mut country = TestCountry::new(1)
                .clubs(vec![TestClub::new(1).players(vec![player]).build()])
                .build();
            let (players, _, _) =
                FreeAgentMarketPass::expiring_here(&mut country, date, &MarketMap::default());
            let pricing = FreeAgentOfferPricing {
                one_year: false,
                role: BuyerRoleFit::Backup,
                reservation_wage: 25000,
                offer_wage: 21500,
            };
            players[0].willingness(2, &pricing, 0.3, 0.5)
        };
        assert_eq!(willingness(390), 1.0);
        assert!(willingness(1) < 0.6);
    }

    #[test]
    fn direct_free_signings_honour_the_wages_reserved_for_other_players() {
        let date = TestDate::today();
        let mut player = TestPlayer::new(12).country_id(1).build();
        player.contract = None;
        player.ensure_free_agent_state(TestDate::on(2022, 1, 1), 4000);
        let mut buyer = TestClub::new(2).build();
        buyer.finance.wage_budget = Some(CurrencyValue::new(10_000.0, Currency::Usd));
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(1).players(vec![player]).build(), buyer])
            .build();
        let offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), 2, date)
            .with_personal_terms(PersonalTermsOffer {
                annual_wage: Some(6_000),
                contract_years: Some(1),
                ..Default::default()
            });
        let pending = TransferNegotiation::new(1, 11, 0, 1, 2, offer, date, 0.5, 0.5, 25, 0.5);
        country.transfer_market.negotiations.insert(1, pending);
        let (candidates, _, _) =
            FreeAgentMarketPass::expiring_here(&mut country, date, &MarketMap::default());
        let mut ledger = FreeAgentLedger {
            summary: &mut TransferActivitySummary::new(),
            domestic_signed_ids: &mut Vec::new(),
            global_offered_ids: &mut Vec::new(),
            global_rejected_ids: &mut Vec::new(),
            global_blocked: &mut Vec::new(),
        };
        FreeAgentMarketPass::execute_domestic_signing(
            &mut country,
            date,
            FreeAgentSigning::test_offer(BuyerRoleFit::Backup, 4_001),
            &mut ledger,
            candidates.first(),
        );
        assert!(ledger.domestic_signed_ids.is_empty());
        assert!(country.player(12).unwrap().happiness.arrival.is_none());
        assert!(country.transfer_market.transfer_history.is_empty());
        FreeAgentMarketPass::execute_domestic_signing(
            &mut country,
            date,
            FreeAgentSigning::test_offer(BuyerRoleFit::Backup, 4_000),
            &mut ledger,
            candidates.first(),
        );
        assert_eq!(ledger.domestic_signed_ids, &[12]);
        let arrival = country
            .player(12)
            .unwrap()
            .happiness
            .arrival
            .as_ref()
            .unwrap();
        assert_eq!(
            (arrival.club, arrival.registered, arrival.initial_relief),
            (2, date, 1.0)
        );
        assert_eq!(
            country.clubs[1]
                .teams
                .main()
                .unwrap()
                .players
                .find(12)
                .unwrap()
                .roster_wage(),
            4_000
        );
    }

    #[test]
    fn a_pool_player_only_signs_if_his_accepted_role_is_available() {
        let date = TestDate::today();
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(2).build()])
            .build();
        let player = TestPlayer::new(12)
            .position(PlayerPositionType::Goalkeeper)
            .age(26)
            .ability(145)
            .skills_match_ability()
            .proven()
            .build();
        let candidate = ArrivalCandidate::observed(&player, date);
        let promised = PoolArrival {
            upfront: 0.0,
            youth_team: None,
            term: ArrivalTerm::permanent(date, 2),
            nationality: 1,
            annual_wage: 100,
            playing_time: Some(BorrowerPlayingTime {
                position: PlayerPositionType::Goalkeeper,
                position_slot: 0,
                share: 0.90,
                status: PlayerSquadStatus::FirstTeamRegular,
            }),
            fills_group: None,
            request_id: None,
        };
        country
            .transfer_market
            .pool_arrivals
            .insert((2, 11), promised);
        assert!(
            FreeAgentMarketPass::stage_global_signing(
                &mut country,
                FreeAgentSigning::test_offer(BuyerRoleFit::Starter, 200),
                candidate,
                date
            )
            .is_none()
        );
        assert!(!country.transfer_market.pool_arrivals.contains_key(&(2, 12)));
        country.transfer_market.pool_arrivals.clear();
        let signed = FreeAgentMarketPass::stage_global_signing(
            &mut country,
            FreeAgentSigning::test_offer(BuyerRoleFit::Starter, 200),
            candidate,
            date,
        )
        .unwrap();
        let row = &country.transfer_market.pool_arrivals[&(2, 12)];
        assert_eq!(
            row.playing_time.as_ref().unwrap().status,
            signed.terms.unwrap().role.promised_status().unwrap()
        );
        assert_eq!(row.annual_wage, 200);
    }
}
