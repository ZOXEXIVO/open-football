pub mod audit;
mod choice;
pub(super) mod competition;
mod depth;
mod market;
pub mod precontract;
pub mod pricing;

use self::choice::JobSearch;
use self::depth::EmergencyDepthRequestIntent;
use self::market::FreeAgentMarketPass;
pub(crate) use self::market::{FreeAgentLedger, FreeAgentWorld};
use self::pricing::{BuyerRoleFit, FreeAgentMarketCalculator, FreeAgentOfferPricing};
use super::config::TransferConfig;
use super::execution::{
    ArrivalThreatProfile, DevelopmentLoanPathway, SquadReactionPass, TransferExecution,
    TransferExecutor,
};
use super::types::DeferredTransfer;
use crate::Club;
use crate::Player;
use crate::club::board::mandate::SigningMandate;
use crate::club::player::model::registration::EmploymentRules;
use crate::club::player::statistics::RecruitmentExperience;
use crate::club::player::statistics::RecruitmentObservation;
use crate::club::player::transfer::{
    FreeAgentBlockReason, LevelFloor, MarketStage, PreContractAgreement,
};
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::club::staff::perception::PotentialEstimator;
use crate::club::team::SquadLadder;
use crate::club::team::squad::ContractRenewalManager;
use crate::competitions::AssociationId;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::deal::offer::{ArrivalTerm, PersonalTermsOffer, PromisedSquadStatus};
use crate::transfers::deal::pitch::RecruitmentPitch;
use crate::transfers::deal::reason::TransferReason;
use crate::transfers::gate::fit::{ForeignSlotCount, SquadFitSnapshot, SquadRegistrationLimits};
use crate::transfers::market::PoolArrival;
use crate::transfers::market::region::ScoutingRegion;
use crate::transfers::pipeline::InterestStage;
use crate::transfers::pipeline::approach::ApproachPass;
use crate::transfers::pipeline::{RecruitmentHorizon, TransferRequest, TransferRequestStatus};
#[cfg(feature = "career-census")]
use crate::transfers::pool::PoolEvent;
use crate::transfers::pool::{Commitments, CoverSearch, PoolAssessment, SearchHistory};
use crate::transfers::scouting::tournament::TournamentCoverage;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::squad::needs::{
    EmergencyBuyerContext, EmergencyCandidateView, EmergencyGroupSlot, EmergencyProjectedSquad,
    EmergencySlotStrictness, EmergencySquadFillStrategy, EmergencyStrictness, FirstTeamSquadNeeds,
};
use crate::transfers::view::club::ClubView;
use crate::transfers::{
    ClubMarketKnowledge, MarketAffinity, MarketAffinityInputs, MarketLedgerUpdate, MarketMap,
    MoveKind,
};
use crate::transfers::{CompletedTransfer, TransferType};
use crate::utils::IntegerUtils;
use crate::utils::SimulationProfiler;
use crate::world::SimulatorData;
use crate::{Country, Person, PlayerFieldPositionGroup, PlayerSquadStatus, TeamInfo};
use chrono::NaiveDate;
use log::{debug, warn};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::sync::{LazyLock, Mutex};

#[cfg(test)]
use self::depth::EmergencyDepthRequestPlanner;
#[cfg(test)]
use super::types::TransferActivitySummary;
#[cfg(test)]
use crate::transfers::deal::negotiation::{
    NegotiationPhase, NegotiationStatus, TransferNegotiation,
};
use crate::transfers::deal::offer::TransferOffer;
use crate::transfers::pipeline::TransferNeedReason;

/// Country ids already reported by the unknown-nationality fallback in
/// `snapshot_global_free_agents`. The data hole is permanent for a given
/// save (the id is missing from both the world and `country_info`), so
/// warning once per id per process keeps the signal without re-emitting
/// the same line for every affected country on every daily tick.
static UNKNOWN_NATIONALITY_WARNED: LazyLock<Mutex<FxHashSet<u32>>> =
    LazyLock::new(|| Mutex::new(FxHashSet::default()));

/// Lightweight snapshot of a player in the global `sim.free_agents` pool.
/// Built before the per-country borrow so `handle_free_agents` can match
/// these players against club needs without holding a SimulatorData borrow.
///
/// Reputation and region fields mirror what `PlayerSummary` carries for
/// the regular scouting / loan pipelines. The market-state fields drive
/// the career-pressure model — without them the matcher would only see
/// nationality reputation and a Russian free agent would stay "too good
/// for Malta" forever, even after a year of unemployment.
#[derive(Clone)]
pub struct GlobalFreeAgentSummary {
    approved_destinations: Vec<(u32, u32)>,
    search: Option<JobSearch>,
    pub(super) live_offers: Vec<competition::FreeAgentQuote>,
    pub experience: RecruitmentExperience,
    pub(crate) arrival: ArrivalCandidate,
    /// The lowest division he will play in. Falls as he stays unsigned.
    pub level_floor: LevelFloor,
    /// The club that let him go, while that is still recent. 0 for nobody.
    pub let_go_by: u32,
    pub player_id: u32,
    pub player_name: String,
    pub ability: u8,
    pub potential: u8,
    pub recent_growth: f32,
    pub age: u8,
    pub position_group: PlayerFieldPositionGroup,
    /// Reputation (0–10000) of the player's nationality country.
    pub nationality_country_reputation: u16,
    /// Continent of the player's nationality. Together with
    /// `nationality_country_code` resolves a `ScoutingRegion` for the
    /// region-prestige gate (same pattern as `scan_foreign_loan_market`).
    pub nationality_continent_id: u32,
    pub nationality_country_code: String,
    /// Footballing region of his nationality, resolved once here for every
    /// buying country's region gate.
    pub nationality_region: ScoutingRegion,
    /// Nationality as an id — what the corridor cards are keyed by.
    pub nationality_country_id: u32,
    /// Career-pressure score in [0,1] computed at snapshot time. Read
    /// here rather than from the player at the call site because the
    /// matcher loop is in a per-country borrow that can't see the
    /// SimulatorData-level free-agent pool.
    pub career_pressure: f32,
    /// Days spent in the pool at snapshot time. Drives the market-
    /// clearing eligibility check without re-deriving the player's
    /// state inside the per-country borrow.
    pub days_free: i64,
    /// Player-side reference reputation used to position them on the
    /// rep-drop sliding gate. See `Player::reference_reputation`.
    pub reference_reputation: u16,
    /// Carry-overs from the player's `FreeAgentMarketState`.
    pub last_salary: u32,
    pub last_country_reputation: u16,
    pub last_league_reputation: u16,
    pub world_reputation: i16,
    pub current_reputation: i16,
    /// Professionalism normalised to [0,1] (raw attribute / 20). Feeds
    /// the soft-clearing opportunistic fit score — professional players
    /// settle for sensible squad-role deals.
    pub ambition_drive: f32,
    pub professionalism_norm: f32,
    /// Anti-RNG pity streak carried from the player's market state, so
    /// the matcher can lift a structurally-signable player's daily
    /// chance without re-reading the pool inside the country borrow.
    pub failed_approach_streak: u8,
    pub(crate) history: SearchHistory,
    /// The country he last played in, `0` when he has never been under
    /// contract anywhere the world models.
    ///
    /// Where a man PLAYED is half his geography — a Brazilian released by
    /// Porto is a Portugal-market free agent and a Brazilian released by
    /// Flamengo is not — and the free-agent funnel read only his passport
    /// before this, which is why it could not tell the two apart.
    pub last_country_id: u32,
}

/// A free-agent signing decided by `handle_free_agents` for a player who
/// lives in the global pool (not in any country's club roster). Execution
/// is deferred to the caller because removing the player from
/// `sim.free_agents` requires `&mut SimulatorData` access, which the
/// per-country handler doesn't have.
pub struct GlobalFreeAgentSigning {
    /// Complete terms as last agreed, including signing costs and the coach's commitment.
    pub(crate) agreed_terms: Option<PersonalTermsOffer>,
    pub(crate) negotiation_id: Option<u32>,
    pub player_id: u32,
    pub player_name: String,
    pub buying_country_id: u32,
    pub buying_club_id: u32,
    pub reason: TransferReason,
    /// Pre-computed annual wage + contract length + role promise. Set
    /// by the emergency pass (and any future request-driven path that
    /// stages terms upfront). `None` falls back to the calculator
    /// default at execution time, preserving the legacy "no-terms"
    /// behaviour for callers that didn't compute them.
    pub terms: Option<EmergencySignedTerms>,
}

/// Contract terms staged by the emergency pass so execution installs
/// the wage / role / contract length that was implicitly part of the
/// offer the player accepted. Without this struct the executor falls
/// back to the calculator default and the player ends up with a
/// market-rate deal even though we sold them on a short-term pitch.
///
/// Same shape for the in-country no-contract path and the global
/// pool path so both branches install the same kind of deal — keeps
/// the contract policy from drifting between the two flows.
#[derive(Debug, Clone, Copy)]
pub struct EmergencySignedTerms {
    pub pitch: Option<RecruitmentPitch>,
    pub pitch_eligible: Option<bool>,
    pub annual_wage: u32,
    pub contract_years: u8,
    pub role: BuyerRoleFit,
}

impl EmergencySignedTerms {
    #[cfg(feature = "career-census")]
    fn observe(self, player: u32, buyer: u32, route: &'static str) {
        let role = match self.role {
            BuyerRoleFit::KeyPlayer => "key",
            BuyerRoleFit::Starter => "starter",
            BuyerRoleFit::Rotation => "rotation",
            BuyerRoleFit::Backup => "backup",
            BuyerRoleFit::YouthProspect => "youth",
            BuyerRoleFit::Emergency => "emergency",
        };
        PoolEvent::Terms {
            player,
            buyer,
            route,
            role,
            wage: self.annual_wage,
            years: self.contract_years,
        }
        .record();
    }

    fn for_request(self, reason: &TransferReason) -> PersonalTermsOffer {
        let mut terms = self.to_personal_terms();
        if reason.key == TransferNeedReason::DevelopmentSigning.as_signing_reason_key() {
            terms.agent_fee = Some(self.annual_wage / 24);
            terms.signing_bonus = Some(self.annual_wage / 12);
        }
        terms
    }

    /// Render the staged terms into a `PersonalTermsOffer` so the
    /// in-country execution path and `complete_free_agent_signing`
    /// install the wage + length + role promise. Role maps to a
    /// promised squad status: Starter/KeyPlayer become explicit
    /// promises so the post-arrival role-fit tick can't downgrade
    /// them silently.
    pub fn to_personal_terms(self) -> PersonalTermsOffer {
        let squad_status_promise = self
            .role
            .promised_status()
            .as_ref()
            .and_then(PromisedSquadStatus::of_status);
        PersonalTermsOffer {
            pitch: self.pitch,
            pitch_eligible: self.pitch_eligible,
            annual_wage: Some(self.annual_wage),
            contract_years: Some(self.contract_years),
            squad_status_promise,
            ..PersonalTermsOffer::default()
        }
    }
}

/// One free-agent candidate considered by the country-local matcher.
/// Hoisted to module scope so the emergency-fill pass and the legacy
/// request-driven pass share a single candidate type — pass 1 of
/// `handle_free_agents` builds the vec once, both passes consume it.
#[allow(dead_code)]
#[derive(Clone)]
pub(super) struct FreeAgentCandidate<'a> {
    approved_destinations: &'a [(u32, u32)],
    search: Option<JobSearch>,
    live_offers: Cow<'a, [competition::FreeAgentQuote]>,
    pub experience: RecruitmentExperience,
    pub(super) arrival: ArrivalCandidate,
    pub player_id: u32,
    pub player_name: Cow<'a, str>,
    pub club_id: u32,
    pub club_name: Cow<'a, str>,
    pub ability: u8,
    pub potential: u8,
    pub recent_growth: f32,
    pub age: u8,
    pub position_group: PlayerFieldPositionGroup,
    pub days_to_expiry: i64,
    /// Reputation of the country whose realism-gate the candidate
    /// is measured against. For in-country expiring contracts that's
    /// the country we're processing (passes the filter trivially).
    /// For global-pool free agents it's the player's nationality
    /// country reputation, captured in the snapshot.
    pub nationality_country_reputation: u16,
    /// Region of the player's nationality. Same gate the loan market
    /// and personal-terms negotiation use to block moves across a
    /// clear prestige drop (e.g. SouthAmerica→WestAfrica).
    pub nationality_region: ScoutingRegion,
    /// True when the candidate's nationality country code matches
    /// the buyer country's code — drives the emergency strategy's
    /// domestic-preference tiebreaker.
    pub nationality_country_code: Cow<'a, str>,
    /// Continent id of the player's nationality — emergency strategy
    /// uses this as a softer continental fallback when the player
    /// isn't strictly domestic.
    pub nationality_continent_id: u32,
    /// Career-pressure score (0..1). Drives every sliding gate
    /// in the new decay model. In-country expiring contracts
    /// have pressure = 0 — they're not on the market yet.
    pub career_pressure: f32,
    /// Days on the market. Zero for in-country expiring contracts
    /// (they aren't free yet); for global-pool players carried over
    /// from the snapshot. Market-clearing eligibility reads it.
    pub days_free: i64,
    /// Player-side reference reputation. Pegs the buyer's
    /// rep-drop tolerance against the player's last-known
    /// market and nationality.
    pub reference_reputation: u16,
    pub last_salary: u32,
    pub last_country_reputation: u16,
    pub last_league_reputation: u16,
    pub world_reputation: i16,
    pub current_reputation: i16,
    /// Professionalism normalised to [0,1] (raw attribute / 20). Feeds
    /// the soft-clearing opportunistic fit score.
    pub ambition_drive: f32,
    pub professionalism_norm: f32,
    /// Anti-RNG pity streak carried from the player's market state
    /// (0 for in-country expiring contracts — they aren't on the
    /// market yet).
    pub failed_approach_streak: u8,
    pub(crate) history: SearchHistory,
    /// True when the candidate sits in `data.free_agents` — the
    /// global pool. The country borrow can't mutate them, so
    /// any state updates land in `global_*_ids` and are applied
    /// outside the borrow.
    pub is_global_pool: bool,
    /// Nationality as an id — what the corridor cards are keyed by.
    pub nationality_country_id: u32,
    /// The country he last played in; `0` when he never held a modelled
    /// contract. Half his geography: a Brazilian released by Porto is a
    /// Portugal-market free agent, and one released by Flamengo is not.
    pub last_country_id: u32,
    /// The lowest division he will play in. Falls as he stays unsigned.
    pub level_floor: LevelFloor,
    /// The club that let him go, while that is still recent. 0 for nobody.
    pub let_go_by: u32,
}

impl FreeAgentCandidate<'_> {
    /// How long a club's decision to let a man go stands against signing him
    /// back. A club that wanted him had a renewal to offer him.
    pub(super) const LET_GO_STANDS_DAYS: i64 = 365;

    /// Is this the club he is leaving, or one that has just let him go?
    pub(super) fn was_let_go_by(&self, club_id: u32) -> bool {
        self.club_id == club_id || self.let_go_by == club_id
    }

    fn overlooked(&self) -> bool {
        self.is_global_pool && self.history.overlooked(!self.live_offers.is_empty())
    }

    fn may_join(&self, country: &Country, buyer: u32) -> bool {
        EmploymentRules::for_code(&country.code).permits(self.age, 1)
            && (self.age >= 18
                || self.last_country_id == country.id
                || self.approved_destinations.contains(&(country.id, buyer)))
    }

    fn local_to(&self, country: u32, code: &str) -> bool {
        self.history.employer == Some(country)
            || self.nationality_country_code.eq_ignore_ascii_case(code)
    }

    /// How much of his willingness the buyer's division leaves him, 0..1.
    /// It narrows what he will take today and nothing else: the club still
    /// asked, and his floor falls for as long as nobody signs him.
    pub(super) fn floor_allows(&self, league_rep: u16) -> f32 {
        1.0 - self.level_floor.below(league_rep as f32)
    }
}

/// How visible each free agent is to ONE buying market, computed once per
/// country per tick.
///
/// Visibility is a property of the (market, player) pair, not of the club:
/// whether Turkish football has heard of a released Russian does not depend
/// on which Turkish club is asking. So it is built once at the top of
/// [`FreeAgentPass::handle_free_agents`] and read by every gate below —
/// which also keeps the corridor arithmetic out of a loop that runs
/// clubs × requests × candidates.
pub(super) struct FreeAgentMarketVisibility {
    by_player: FxHashMap<u32, MarketView>,
    observers: FxHashMap<u32, (TournamentCoverage, FxHashSet<u32>)>,
    import_capacity: f32,
}

/// One candidate as one market sees him.
#[derive(Debug, Clone, Copy)]
struct MarketView {
    /// Corridor plausibility of the place for this player, 0..1.
    affinity: f32,
    /// Whether anyone here is looking at him at all, 0..~2 — affinity
    /// narrowed by the market's familiarity and widened by his time on the
    /// market and by his name where names are bought.
    visibility: f32,
}

impl FreeAgentMarketVisibility {
    /// Floor under the market's familiarity with any source country. An
    /// agent can always get a CV in front of somebody; what he cannot do is
    /// make a league that has never signed anyone like his client treat him
    /// as a normal target.
    const REACH_FLOOR: f32 = 0.15;
    /// A league that buys names knows about names. Scales the destination's
    /// import capacity into the familiarity term so the Gulf and MLS are
    /// reachable without a corridor and Cameroon is not.
    const CAPACITY_REACH: f32 = 0.6;

    pub(super) fn build(
        buyer_country_id: u32,
        map: &MarketMap,
        candidates: &[FreeAgentCandidate],
    ) -> Self {
        // No map at all — a fixture, or a database built before the country
        // cards existed. A missing PAIR fails to the derived prior; a missing
        // WORLD fails open, because a market with no geography loaded must
        // behave exactly as it did before geography existed rather than
        // quietly refusing every foreign signing.
        if map.is_silent() {
            return FreeAgentMarketVisibility {
                observers: FxHashMap::default(),
                by_player: FxHashMap::default(),
                import_capacity: 1.0,
            };
        }
        let import_capacity = map.import_capacity(buyer_country_id);
        let profile = map.profile(buyer_country_id);
        // The geography of a candidate depends only on WHERE he is from and
        // WHERE he last played, and the pool is thousands of players sharing
        // a few hundred such pairs. Computing it per player per country per
        // tick is the difference between a run that finishes and one that
        // does not — it is four linear scans of a forty-entry corridor list,
        // times the whole free-agent pool, times every country, every day.
        let mut geography: FxHashMap<(u32, u32), (f32, f32)> = FxHashMap::default();
        let mut by_player =
            FxHashMap::with_capacity_and_hasher(candidates.len(), Default::default());
        for candidate in candidates {
            let key = (candidate.nationality_country_id, candidate.last_country_id);
            let (affinity, reach) = *geography.entry(key).or_insert_with(|| {
                let affinity = MarketAffinity::affinity(
                    map,
                    MarketAffinityInputs {
                        buyer_country_id,
                        nationality_country_id: key.0,
                        current_country_id: key.1,
                        kind: MoveKind::Talent,
                        // The pool is priced per COUNTRY, not per club: this
                        // visibility is a market property every club in the
                        // league shares, and the country's own import
                        // capacity already carries the wage axis. The
                        // buyer-specific owner money enters on the request
                        // matcher's ranking instead.
                        benefactor: 0.0,
                    },
                );
                // A corridor only ONE card names is still a corridor here.
                // `MarketAffinity` discounts a one-sided pair, which is
                // right when the question is how plausible a MOVE is; the
                // question this layer asks is whether anyone has heard of
                // him, and a nationality whose own card names this
                // destination has been sending men there for years however
                // thin the destination's derived card happens to be.
                let export_side = 0.5
                    * map
                        .profile(key.0)
                        .export_weight(buyer_country_id)
                        .unwrap_or(0.0);
                let affinity = affinity.max(export_side);
                let is_local = key.0 == buyer_country_id || key.1 == buyer_country_id;
                let reach = if is_local {
                    1.0
                } else {
                    let from_nationality = 0.5 * profile.import_weight(key.0).unwrap_or(0.0);
                    let from_last_league = 0.5 * profile.import_weight(key.1).unwrap_or(0.0);
                    from_nationality
                        .max(from_last_league)
                        .max(FreeAgentMarketVisibility::CAPACITY_REACH * import_capacity)
                        .max(FreeAgentMarketVisibility::REACH_FLOOR)
                };
                (affinity, reach)
            });
            let visibility = FreeAgentMarketCalculator::visibility(
                affinity,
                reach,
                candidate.days_free,
                FreeAgentMarketCalculator::name_reach(candidate.reference_reputation),
                import_capacity,
            );
            by_player.insert(
                candidate.player_id,
                MarketView {
                    affinity,
                    visibility,
                },
            );
        }
        FreeAgentMarketVisibility {
            observers: FxHashMap::default(),
            by_player,
            import_capacity,
        }
    }

    /// Visibility of one candidate. `1.0` for anyone this build never saw —
    /// a caller working from a candidate list the visibility was not built
    /// from must not be silently blocked by a missing entry.
    pub(super) fn of(&self, player_id: u32) -> f32 {
        self.by_player
            .get(&player_id)
            .map(|view| view.visibility)
            .unwrap_or(1.0)
    }

    fn with_clubs(mut self, country: &Country) -> Self {
        self.observers = country
            .clubs
            .par_iter()
            .with_min_len(4)
            .map(|club| {
                let tournaments = TournamentCoverage::of(club, country);
                let watched = club
                    .transfer_plan
                    .known_players
                    .iter()
                    .map(|p| p.player_id)
                    .chain(club.transfer_plan.appearance_interest.keys().copied())
                    .collect();
                (club.id, (tournaments, watched))
            })
            .collect();
        self
    }

    fn observation<'a>(
        &self,
        club: u32,
        experience: &'a RecruitmentExperience,
    ) -> Option<&'a RecruitmentObservation> {
        self.observers
            .get(&club)
            .and_then(|(coverage, _)| coverage.observed(experience))
            .or_else(|| experience.sample())
    }

    fn club_sees(&self, club: u32, candidate: &FreeAgentCandidate, relief: u8) -> bool {
        self.is_visible_with_relief(candidate, relief)
            || self
                .observers
                .get(&club)
                .is_some_and(|(tournaments, watched)| {
                    watched.contains(&candidate.player_id)
                        || tournaments.observed(&candidate.experience).is_some()
                })
    }

    /// Corridor plausibility of this market for one candidate, 0..1. Read
    /// by rankings that want the geography without the time and name terms.
    pub(super) fn affinity_of(&self, player_id: u32) -> f32 {
        self.by_player
            .get(&player_id)
            .map(|view| view.affinity)
            .unwrap_or(1.0)
    }

    /// The buying country's capacity to import names, 0..1. Conditions the
    /// cross-continent gate's standing relief.
    pub(super) fn import_capacity(&self) -> f32 {
        self.import_capacity
    }

    /// Does this candidate clear the bar for how long he has been available?
    pub(super) fn is_visible(&self, candidate: &FreeAgentCandidate) -> bool {
        self.is_visible_with_relief(candidate, 0)
    }

    /// The same read, with the bar loosened by `stage_relief` rungs of the
    /// market ladder.
    ///
    /// The emergency pass needs this: a club that cannot field a side looks
    /// harder than one filling a rotation slot, and "harder" in this model
    /// is a stage, not a multiplier. The relief NEVER removes the bar —
    /// `LastChance` is the loosest reading there is — so the two moves the
    /// gate exists for (a Russian journeyman to a Brazilian depth slot, a
    /// Russian keeper to a Cameroonian one at routine pressure) stay closed
    /// however short the buyer's squad is.
    pub(super) fn is_visible_with_relief(
        &self,
        candidate: &FreeAgentCandidate,
        stage_relief: u8,
    ) -> bool {
        // A club can always see the players in its own league. The gate is
        // about markets hearing of each other, and a domestic expiring
        // contract is not a market question.
        if !candidate.is_global_pool {
            return true;
        }
        let stage = MarketStage::from_days_free(candidate.days_free).loosened(stage_relief);
        self.of(candidate.player_id) >= FreeAgentMarketCalculator::visibility_bar(stage)
    }
}

/// One signing decided by the country-local matcher. Drained at the
/// end of `handle_free_agents` into either the in-country execution
/// path or the deferred global-signing return vector.
pub(super) struct FreeAgentSigning {
    pub player_id: u32,
    pub player_name: String,
    pub from_club_id: u32,
    pub from_club_name: String,
    pub to_club_id: u32,
    pub reason: TransferReason,
    /// The wage, contract length and role accepted through this signing route.
    pub terms: EmergencySignedTerms,
    /// Position group the signing fills — used to mark matching
    /// transfer requests as fulfilled after the signing executes so
    /// the weekly re-evaluation doesn't re-emit them.
    pub fills_group: Option<PlayerFieldPositionGroup>,
    pub request_id: Option<u32>,
}

impl FreeAgentSigning {
    fn for_opening(
        candidate: &FreeAgentCandidate<'_>,
        buyer: u32,
        reason: TransferReason,
        terms: EmergencySignedTerms,
        group: PlayerFieldPositionGroup,
        request_id: Option<u32>,
    ) -> Self {
        Self {
            player_id: candidate.player_id,
            player_name: candidate.player_name.to_string(),
            from_club_id: candidate.club_id,
            from_club_name: candidate.club_name.to_string(),
            to_club_id: buyer,
            reason,
            terms,
            fills_group: Some(group),
            request_id,
        }
    }

    /// Whether this signing lands in `group` at `club_id`. A squad
    /// snapshot taken before today's signings cannot see him, so every
    /// door treats a pending arrival in the same group as the squad it is
    /// signing into.
    pub(super) fn lands_in(&self, club_id: u32, group: PlayerFieldPositionGroup) -> bool {
        self.to_club_id == club_id && self.fills_group == Some(group)
    }
}

/// Tier anchors for wage / role inference on the emergency path — the same
/// scale the request-driven path prices against, so an emergency deal fits
/// on the same market as the rest of the pipeline.
#[derive(Clone, Copy)]
struct EmergencyClubAnchors {
    club_score: f32,
    league_reputation: u16,
    negotiator_skill: u8,
    foreign_slots: ForeignSlotCount,
}

/// The free market: who is out of contract, and who takes them.
pub struct FreeAgentPass;

pub(super) type CandidateGroups<'a> =
    [Vec<&'a FreeAgentCandidate<'a>>; PlayerFieldPositionGroup::COUNT];

struct EmergencyClub<'a> {
    club: &'a Club,
    projected: EmergencyProjectedSquad,
    per_club_cap: usize,
    anchors: EmergencyClubAnchors,
    ladder: Option<SquadLadder>,
}

struct EmergencyFillContext<'a> {
    date: NaiveDate,
    country: &'a Country,
    by_group: &'a CandidateGroups<'a>,
    config: &'a TransferConfig,
    visibility: &'a FreeAgentMarketVisibility,
    country_cap: usize,
    buyer_country_code: String,
    buyer_country_id: u32,
    buyer_continent_id: u32,
    buyer_rep: u16,
    buyer_region_prestige: f32,
}

impl EmergencyFillContext<'_> {
    fn fill_club(
        &self,
        buyer: EmergencyClub<'_>,
        signings: &mut Vec<FreeAgentSigning>,
        global_offered_ids: &mut Vec<u32>,
        global_rejected_ids: &mut Vec<u32>,
        recorder: &mut BlockReasonRecorder,
        country_signed: &mut usize,
        depth_intents: &mut Vec<EmergencyDepthRequestIntent>,
    ) {
        let EmergencyClub {
            club,
            mut projected,
            per_club_cap,
            anchors,
            ladder,
        } = buyer;
        let mut club_signed = 0usize;
        let mut rejected_locally: FxHashSet<u32> = FxHashSet::default();
        let mut empty_groups: FxHashSet<PlayerFieldPositionGroup> = FxHashSet::default();

        while club_signed < per_club_cap && *country_signed < self.country_cap {
            if !projected.needs_more_signings(self.config.emergency_squad_size_threshold) {
                break;
            }
            let Some(slot) = EmergencySlotPlanner::next_slot(&projected, &empty_groups) else {
                break;
            };
            if slot.reason == "emergency_squad_fill_depth" {
                depth_intents.push(EmergencyDepthRequestIntent {
                    club_id: club.id,
                    group: slot.group,
                });
                break;
            }

            let urgent = projected.is_urgent();
            let strictness = EmergencySlotStrictness::from_reason(slot.reason, urgent);
            let buyer_ctx = self.buyer_context(club, anchors, urgent, strictness);

            let mut ranked = EmergencyCandidatePicker::ranked(
                self.by_group[slot.group.index()].iter().copied(),
                signings,
                &rejected_locally,
                slot,
                &buyer_ctx,
                club.id,
                self.visibility,
                recorder,
            );
            // Until this slot is filled neither the squad nor the ranking changes.
            // Reuse it after a failed budget check or a player declining terms.
            let mut filled = false;
            while let Some(best) =
                EmergencyTopClusterSelector::choose(&ranked, &buyer_ctx, slot.group)
            {
                let role = Self::arriving_role(ladder.as_ref(), best, slot);
                #[cfg(feature = "career-census")]
                if best.is_global_pool {
                    PoolEvent::Review(best.player_id, club.id, "emergency").record();
                }
                let Some(pricing) = FreeAgentPass::emergency_offer_accepted(
                    self.country,
                    self.date,
                    recorder,
                    best,
                    slot,
                    club,
                    role,
                    anchors.club_score,
                    anchors.league_reputation,
                    anchors.negotiator_skill,
                    self.buyer_rep,
                    global_offered_ids,
                    global_rejected_ids,
                    &mut rejected_locally,
                ) else {
                    ranked.retain(|(c, _)| c.player_id != best.player_id);
                    continue;
                };
                Self::record_emergency_signing(club, slot, best, pricing, signings);
                filled = true;
                break;
            }
            if !filled {
                empty_groups.insert(slot.group);
                continue;
            }
            projected.apply_signing(slot.group);
            club_signed += 1;
            *country_signed += 1;
        }
    }

    /// The buyer-side snapshot the emergency picker reads for one slot.
    fn buyer_context(
        &self,
        club: &Club,
        anchors: EmergencyClubAnchors,
        urgent: bool,
        strictness: EmergencyStrictness,
    ) -> EmergencyBuyerContext {
        EmergencyBuyerContext {
            club_id: club.id,
            country_reputation: self.buyer_rep,
            country_code: self.buyer_country_code.clone(),
            continent_id: self.buyer_continent_id,
            region_prestige: self.buyer_region_prestige,
            club_reputation_score: anchors.club_score,
            league_reputation: anchors.league_reputation,
            negotiator_skill: anchors.negotiator_skill,
            urgent,
            strictness,
            import_capacity: self.visibility.import_capacity(),
            country_id: self.buyer_country_id,
            foreign_slots_free: anchors.foreign_slots.free(),
        }
    }

    /// The role an emergency arrival is filed under for this slot.
    fn arriving_role(
        ladder: Option<&SquadLadder>,
        best: &FreeAgentCandidate<'_>,
        slot: EmergencyGroupSlot,
    ) -> BuyerRoleFit {
        ladder
            .and_then(|ladder| BuyerRoleFit::arriving(ladder, best.ability, best.age, slot.group))
            .unwrap_or(BuyerRoleFit::Emergency)
    }

    /// Book the signing and its diagnostic line.
    fn record_emergency_signing(
        club: &Club,
        slot: EmergencyGroupSlot,
        best: &FreeAgentCandidate<'_>,
        pricing: FreeAgentOfferPricing,
        signings: &mut Vec<FreeAgentSigning>,
    ) {
        signings.push(FreeAgentSigning::for_opening(
            best,
            club.id,
            TransferReason::key(slot.reason),
            pricing.signed_terms(best),
            slot.group,
            None,
        ));
        debug!(
            "Emergency squad fill: club {} → player {} ({:?}, {}, wage={})",
            club.id, best.player_id, slot.group, slot.reason, pricing.offer_wage
        );
    }
}

struct ClearingOffer {
    place: PoolArrival,
    buyer_club_id: u32,
    buyer_league_reputation: u16,
    buyer_country_reputation: u16,
    pricing: FreeAgentOfferPricing,
    rep_drop: i32,
    wage_fit: f32,
    quality_fit: f32,
}

impl FreeAgentPass {
    /// Both emergency cover and ordinary requests rank a single position
    /// group. Preserve the pool order within each group for equal scores.
    fn group_candidates<'a>(candidates: &'a [FreeAgentCandidate<'a>]) -> CandidateGroups<'a> {
        let mut groups = CandidateGroups::default();
        for candidate in candidates {
            groups[candidate.position_group.index()].push(candidate);
        }
        groups
    }

    /// Handle expiring contracts and free agent signings.
    ///
    /// Signing probability depends on player quality:
    ///   - Elite players (ability 140+): ~25% daily chance → signed within days
    ///   - Good players (100-140):       ~5-10% daily → signed within weeks
    ///   - Average players (60-100):     ~1-3% daily  → may take months
    ///   - Low quality (<60):            ~0.2-0.5%    → can sit 1-2 seasons
    ///
    /// This creates realistic free agent markets where low-quality players
    /// linger while stars get snapped up immediately.
    pub(crate) fn handle_free_agents(
        country: &mut Country,
        date: NaiveDate,
        world: &FreeAgentWorld<'_>,
        ledger: &mut FreeAgentLedger<'_>,
    ) -> Vec<GlobalFreeAgentSigning> {
        FreeAgentMarketPass::run(country, date, world, ledger)
    }

    /// Collect due domestic agreements before other clubs can approach these players.
    fn collect_pre_contract_signings(
        country: &mut Country,
        date: NaiveDate,
        signings: &mut Vec<FreeAgentSigning>,
    ) {
        for club in &country.clubs {
            for player in club.teams.iter().flat_map(|t| t.players.iter()) {
                let Some(agreement) = player.pending_pre_contract() else {
                    continue;
                };
                if player.contract.is_some()
                    || player.is_on_loan()
                    || ClubView::awaits_loan_departure(country, agreement, player, date)
                {
                    continue;
                }
                if let Some(signing) =
                    Self::agreed_signing(country, club, player, agreement, date, signings)
                {
                    signings.push(signing);
                }
            }
        }
    }

    fn agreed_signing(
        country: &Country,
        seller: &Club,
        player: &Player,
        agreement: &PreContractAgreement,
        date: NaiveDate,
        signings: &[FreeAgentSigning],
    ) -> Option<FreeAgentSigning> {
        if agreement.to_country_id != country.id || agreement.to_club_id == seller.id {
            return None;
        }
        let buyer = country
            .clubs
            .iter()
            .find(|c| c.id == agreement.to_club_id)?;
        let group = player.position().position_group();
        let youth = agreement.youth_team();
        // The signed obligation already reserved this arrival. New
        // recruitment and a later list decision cannot cancel it.
        if buyer.teams.is_empty()
            || signings.iter().any(|s| s.player_id == player.id)
            || youth.is_some_and(|id| {
                ClubView::youth_registration(buyer, id, player.birth_date, date).is_none()
            })
        {
            return None;
        }
        let role = match agreement.promised_status {
            Some(PlayerSquadStatus::KeyPlayer) => BuyerRoleFit::KeyPlayer,
            Some(PlayerSquadStatus::FirstTeamRegular) => BuyerRoleFit::Starter,
            Some(PlayerSquadStatus::FirstTeamSquadRotation) => BuyerRoleFit::Rotation,
            Some(PlayerSquadStatus::HotProspectForTheFuture) if youth.is_some() => {
                BuyerRoleFit::YouthProspect
            }
            _ => BuyerRoleFit::Backup,
        };
        Some(FreeAgentSigning {
            player_id: player.id,
            player_name: player.full_name.to_string(),
            from_club_id: seller.id,
            from_club_name: seller.name.clone(),
            to_club_id: buyer.id,
            reason: TransferReason::key(agreement.signing_reason.unwrap_or("pre_contract")),
            terms: EmergencySignedTerms {
                pitch: agreement.pitch,
                pitch_eligible: agreement.pitch_eligible,
                annual_wage: agreement.annual_wage,
                contract_years: agreement.contract_years,
                role,
            },
            fills_group: Some(group),
            request_id: agreement
                .request_id
                .or_else(|| agreement.pitch.map(|p| p.opening_id)),
        })
    }

    /// One synchronous last-chance renewal attempt for every player whose
    /// contract has expired today, run BEFORE the release sweep clears the
    /// contract. Returns the ids of players who accepted — the caller
    /// excludes them from both the release sweep and the free-agent
    /// candidate pool for this tick.
    fn run_expiry_day_renewals(
        country: &mut Country,
        date: NaiveDate,
        expired_player_ids: &[u32],
    ) -> FxHashSet<u32> {
        let mut renewed = FxHashSet::default();
        if expired_player_ids.is_empty() {
            return renewed;
        }
        let due: FxHashSet<_> = expired_player_ids.iter().copied().collect();
        for index in 0..country.clubs.len() {
            let club = &country.clubs[index];
            if !club
                .teams
                .iter()
                .flat_map(|t| t.players.iter())
                .any(|p| due.contains(&p.id))
            {
                continue;
            }
            let league_rep = country
                .club_league(club.id)
                .map_or(0, |league| league.reputation);
            let incoming = ClubView::incoming_payroll(country, club.id, 0) as u32;
            let commitments = ClubView::loans(country, club.id).fold(incoming, |bill, loan| {
                bill.saturating_add(loan.retained_wage)
                    .saturating_add(loan.pending_raise)
            });
            ContractRenewalManager::settle_expiries(
                &mut country.clubs[index],
                &due,
                date,
                league_rep,
                commitments,
                &mut renewed,
            );
        }
        renewed
    }

    /// Emergency squad-fill pass. Walks the country's clubs, finds any
    /// whose main team is under `MIN_FIRST_TEAM_SQUAD` (or short in
    /// any specific position group), and immediately stages free-agent
    /// signings — bypassing the request-driven matcher so an
    /// underfilled side can field a team within a tick or two instead
    /// of waiting weeks for scouting / shortlists.
    ///
    /// Pushes into the shared `signings` vec so the existing Pass 3
    /// (execution) handles the actual move. Both the in-country
    /// no-contract path and the global-pool deferred-signing path are
    /// reused — no new execution code paths.
    ///
    /// Hard caps:
    ///   - per-country: `config.emergency_max_signings_per_country_per_day`
    ///   - per-club:    `config.emergency_max_signings_per_club_per_day`
    ///     (lifted to `emergency_urgent_per_club_cap_floor` when the
    ///     projected squad sits below the playable size)
    ///
    /// Above the configured squad-size threshold the pass exits early
    /// for that club so the normal scouting / shortlist pipeline gets
    /// to fill the final slots through proper recruitment.
    ///
    /// `global_offered_ids` / `global_rejected_ids` mirror the regular
    /// matcher's side-channels: every emergency offer to a global-pool
    /// candidate pushes to `offered`, and failed acceptance rolls also
    /// push to `rejected`. Phase C consumes these to bump the player's
    /// `FreeAgentMarketState` counters.
    ///
    /// Returns the depth shortfalls the pass refused to fill directly:
    /// `emergency_squad_fill_depth` slots are routine recruitment, not
    /// rescue, so they become DepthCover pipeline requests (staged by
    /// the caller via [`EmergencyDepthRequestPlanner`]) and resolve
    /// through normal negotiations instead of instant signings.
    pub(super) fn handle_free_agents_emergency_pass(
        country: &Country,
        date: NaiveDate,
        by_group: &CandidateGroups<'_>,
        config: &TransferConfig,
        visibility: &FreeAgentMarketVisibility,
        signings: &mut Vec<FreeAgentSigning>,
        global_offered_ids: &mut Vec<u32>,
        global_rejected_ids: &mut Vec<u32>,
        recorder: &mut BlockReasonRecorder,
    ) -> Vec<EmergencyDepthRequestIntent> {
        if by_group.iter().all(Vec::is_empty) {
            return Vec::new();
        }
        let country_cap = config.emergency_max_signings_per_country_per_day;
        let base_per_club_cap = config.emergency_max_signings_per_club_per_day;
        if country_cap == 0 || base_per_club_cap == 0 {
            return Vec::new();
        }

        let ctx = EmergencyFillContext {
            date,
            country,
            by_group,
            config,
            visibility,
            country_cap,
            buyer_country_code: country.code.clone(),
            buyer_country_id: country.id,
            buyer_continent_id: country.continent_id,
            buyer_rep: country.reputation,
            buyer_region_prestige: ScoutingRegion::from_country(
                country.continent_id,
                &country.code,
            )
            .league_prestige(),
        };

        // Clubs can check eligibility and role depth independently. The
        // cap and the choice of a particular player still use club order.
        let registration = SquadRegistrationLimits::new(country.id, &country.regulations);
        let buyers: Vec<_> = country
            .clubs
            .par_iter()
            .with_min_len(4)
            .filter_map(|club| {
                Self::emergency_club(country, club, config, &registration, base_per_club_cap)
            })
            .collect();
        let mut country_signed = 0usize;
        let mut depth_intents = Vec::new();
        for buyer in buyers {
            if country_signed >= country_cap {
                break;
            }
            ctx.fill_club(
                buyer,
                signings,
                global_offered_ids,
                global_rejected_ids,
                recorder,
                &mut country_signed,
                &mut depth_intents,
            );
        }
        depth_intents
    }

    /// Market-clearing pass. Free agents past the pressure / days-free
    /// thresholds stop waiting for an explicit transfer request: each one
    /// (most desperate first) is matched against the lowest-tier club
    /// with open roster room whose quality band fits, and offered a short
    /// Backup/Emergency squad-role deal through the same wage chain and
    /// acceptance model as every other entry point.
    ///
    /// Two tiers run back to back over a single shared buyer set:
    ///   - **Soft** (≈3 months / 0.45 pressure): restricted to DOMESTIC /
    ///     same-continent candidates and gated by the opportunistic
    ///     squad-fit score, so most normal free agents resolve early
    ///     through a realistic local fit rather than waiting a full year.
    ///   - **Hard** (≈1 year / 0.75 pressure): the broad long-tail
    ///     backstop with the wider region / reputation tolerance.
    ///
    /// Hard realism gates stay on in both tiers; `MarketStage::LastChance`
    /// players (a year or more on the market) get a wider allowance: rep
    /// drop +600, region drop +0.10, cross-continent pressure floor 0.75
    /// instead of 0.85. Per-day caps (soft 1, hard 2) keep clearing
    /// gradual and the daily approach roll keeps it organic.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn handle_free_agents_market_clearing_pass(
        country: &Country,
        candidates: &[FreeAgentCandidate],
        config: &TransferConfig,
        date: NaiveDate,
        visibility: &FreeAgentMarketVisibility,
        staged_ids: &FxHashSet<u32>,
        signings: &mut Vec<FreeAgentSigning>,
        global_offered_ids: &mut Vec<u32>,
        global_rejected_ids: &mut Vec<u32>,
        recorder: &mut BlockReasonRecorder,
        market_map: &MarketMap,
    ) {
        // Build the open-capacity buyer set once (lowest tier first) and
        // share it across both clearing tiers.
        let buyers = MarketClearingBuyer::rows_for_country(country, date);
        if buyers.is_empty() {
            return;
        }

        // Per-day caps scale with the country's club count so a large
        // league clears proportionally more of its pool, and lift by one
        // in the peak window. The daily-chance bonus accelerates clearing
        // during the summer too. Small countries keep the base caps.
        let club_count = country.clubs.len();
        let peak_chance_bonus = config.peak_clearing_chance_bonus(date);

        // Soft tier first: early, domestic / same-continent only, gated
        // by the opportunistic fit score — the "a local club takes a punt
        // on a useful free body" outcome that resolves most normal free
        // agents well before the hard backstop.
        Self::run_market_clearing_tier(
            country,
            candidates,
            &buyers,
            MarketClearingTier {
                min_pressure: config.soft_market_clearing_min_pressure,
                min_days_free: config.soft_market_clearing_min_days_free,
                cap: config.soft_clearing_cap(club_count, date),
                locality_restricted: true,
                opportunistic_gate: true,
                peak_chance_bonus,
            },
            visibility,
            staged_ids,
            signings,
            global_offered_ids,
            global_rejected_ids,
            recorder,
            market_map,
            date,
        );

        // Hard tier: the long-tail backstop with broad tolerance, for
        // players the soft tier's locality restriction never reached.
        Self::run_market_clearing_tier(
            country,
            candidates,
            &buyers,
            MarketClearingTier {
                min_pressure: config.hard_market_clearing_min_pressure,
                min_days_free: config.hard_market_clearing_min_days_free,
                cap: config.hard_clearing_cap(club_count, date),
                locality_restricted: false,
                opportunistic_gate: false,
                peak_chance_bonus,
            },
            visibility,
            staged_ids,
            signings,
            global_offered_ids,
            global_rejected_ids,
            recorder,
            market_map,
            date,
        );
    }

    fn run_market_clearing_tier(
        country: &Country,
        candidates: &[FreeAgentCandidate],
        buyers: &[MarketClearingBuyer],
        tier: MarketClearingTier,
        visibility: &FreeAgentMarketVisibility,
        staged_ids: &FxHashSet<u32>,
        signings: &mut Vec<FreeAgentSigning>,
        global_offered_ids: &mut Vec<u32>,
        global_rejected_ids: &mut Vec<u32>,
        recorder: &mut BlockReasonRecorder,
        market_map: &MarketMap,
        date: NaiveDate,
    ) {
        if tier.cap == 0 {
            return;
        }
        let buyer_country_reputation = country.reputation;
        let buyer_continent_id = country.continent_id;
        let buyer_country_code = country.code.as_str();
        let buyer_region_prestige =
            ScoutingRegion::from_country(country.continent_id, &country.code).league_prestige();
        let eligible = Self::clearing_queue(
            candidates,
            &tier,
            signings,
            staged_ids,
            country.id,
            buyer_country_code,
            buyer_continent_id,
        );

        let mut cleared = 0usize;
        for candidate in eligible {
            if cleared >= tier.cap {
                break;
            }
            let daily = FreeAgentMarketCalculator::daily_signing_chance(
                candidate.career_pressure,
                candidate.ability,
                4.0 + FreeAgentMarketCalculator::pity_bonus(candidate.failed_approach_streak)
                    + tier.peak_chance_bonus,
            );
            let roll = IntegerUtils::random(1, 1000) as f32 / 10.0;
            if roll > daily {
                continue;
            }

            let Some(offer) = Self::clearing_offer(
                country,
                candidate,
                buyers,
                &tier,
                visibility,
                signings,
                recorder,
                market_map,
                date,
                buyer_country_reputation,
                buyer_continent_id,
                buyer_region_prestige,
            ) else {
                continue;
            };
            if Self::complete_clearing_signing(
                candidate,
                offer,
                signings,
                global_offered_ids,
                global_rejected_ids,
                recorder,
                &tier,
            ) {
                cleared += 1;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn clearing_offer(
        country: &Country,
        candidate: &FreeAgentCandidate<'_>,
        buyers: &[MarketClearingBuyer],
        tier: &MarketClearingTier,
        visibility: &FreeAgentMarketVisibility,
        signings: &[FreeAgentSigning],
        recorder: &mut BlockReasonRecorder,
        market_map: &MarketMap,
        date: NaiveDate,
        buyer_country_reputation: u16,
        buyer_continent_id: u32,
        buyer_region_prestige: f32,
    ) -> Option<ClearingOffer> {
        let rep_drop = Self::clearing_realism_gates(
            candidate,
            buyer_country_reputation,
            buyer_continent_id,
            buyer_region_prestige,
            visibility,
            recorder,
        )?;
        let candidate_market = ClearingMarketKnowledge {
            visibility,
            country,
            map: market_map,
            date,
            nationality_country_id: candidate.nationality_country_id,
            last_country_id: candidate.last_country_id,
        };
        let fitting = Self::clearing_buyers(
            candidate,
            buyers,
            tier,
            &candidate_market,
            signings,
            recorder,
        );
        fitting
            .into_iter()
            .find_map(|((buyer, min_ca, max_ca), _)| {
                Self::price_cover(
                    country, candidate, buyer, tier, date, min_ca, max_ca, rep_drop, recorder,
                )
            })
    }

    fn price_cover(
        country: &Country,
        candidate: &FreeAgentCandidate<'_>,
        buyer: &MarketClearingBuyer,
        tier: &MarketClearingTier,
        date: NaiveDate,
        min_ca: u8,
        max_ca: u8,
        rep_drop: i32,
        recorder: &mut BlockReasonRecorder,
    ) -> Option<ClearingOffer> {
        let buyer_country_reputation = country.reputation;
        let buyer_country_code = &country.code;
        let buyer_continent_id = country.continent_id;
        if !candidate.may_join(country, buyer.club_id) {
            return None;
        }
        let club = &country.clubs[buyer.index];
        #[cfg(feature = "career-census")]
        PoolEvent::Review(
            candidate.player_id,
            buyer.club_id,
            if tier.opportunistic_gate {
                "early"
            } else {
                "wide"
            },
        )
        .record();
        let role = buyer.clearing_role(candidate)?;
        let mut pricing = FreeAgentOfferPricing::compute(
            candidate,
            candidate.position_group,
            role,
            buyer.club_score,
            buyer.league_reputation,
            buyer.negotiator_skill,
            buyer_country_reputation,
        );
        if candidate.overlooked() {
            let years = pricing.signed_terms(candidate).contract_years;
            let room = recorder.commitments.wage_room(country, club, date, years);
            if room.is_some_and(|limit| pricing.offer_wage > limit) {
                let short = recorder.commitments.wage_room(country, club, date, 1);
                let floor =
                    FreeAgentMarketCalculator::minimum_professional_wage(country.reputation);
                let Some(wage) = CoverSearch::one_year_wage(
                    candidate.overlooked(),
                    pricing.offer_wage,
                    room,
                    short,
                    pricing.reservation_wage,
                    floor,
                ) else {
                    recorder.record(
                        candidate.player_id,
                        FreeAgentBlockReason::WageReservationMismatch,
                    );
                    return None;
                };
                pricing.offer_wage = wage;
                pricing.one_year = true;
            }
        }
        let wage_fit =
            FreeAgentMarketCalculator::wage_score(pricing.offer_wage, pricing.reservation_wage);
        let quality_fit =
            FreeAgentMarketCalculator::quality_fit_score(candidate.ability, min_ca, max_ca);
        if Self::opportunistic_gate_blocks(
            tier,
            candidate,
            buyer,
            country.id,
            buyer_country_code,
            buyer_continent_id,
            wage_fit,
            quality_fit,
            recorder,
        ) {
            return None;
        }
        let place = recorder.proposal(
            country,
            club,
            date,
            candidate,
            pricing.signed_terms(candidate),
            &TransferReason::key("free_agent_market_clearing"),
            None,
        )?;
        Some(ClearingOffer {
            place,
            buyer_club_id: buyer.club_id,
            buyer_league_reputation: buyer.league_reputation,
            buyer_country_reputation,
            pricing,
            rep_drop,
            wage_fit,
            quality_fit,
        })
    }

    fn complete_clearing_signing(
        candidate: &FreeAgentCandidate<'_>,
        offer: ClearingOffer,
        signings: &mut Vec<FreeAgentSigning>,
        global_offered_ids: &mut Vec<u32>,
        global_rejected_ids: &mut Vec<u32>,
        recorder: &mut BlockReasonRecorder,
        tier: &MarketClearingTier,
    ) -> bool {
        let prob = candidate.willingness(
            offer.buyer_club_id,
            &offer.pricing,
            FreeAgentMarketCalculator::prestige_score(
                offer.buyer_country_reputation,
                candidate.reference_reputation,
                offer.rep_drop,
            ),
            offer.quality_fit,
        ) * candidate.floor_allows(offer.buyer_league_reputation);
        recorder.offer(offer.buyer_club_id, candidate);
        #[cfg(feature = "career-census")]
        offer.pricing.signed_terms(candidate).observe(
            candidate.player_id,
            offer.buyer_club_id,
            if tier.opportunistic_gate {
                "early"
            } else {
                "wide"
            },
        );
        global_offered_ids.push(candidate.player_id);
        let acceptance_roll = IntegerUtils::random(1, 1000) as f32 / 1000.0;
        if acceptance_roll > prob {
            #[cfg(feature = "career-census")]
            PoolEvent::Refused(candidate.player_id, offer.buyer_club_id).record();
            global_rejected_ids.push(candidate.player_id);
            recorder.record(
                candidate.player_id,
                if offer.wage_fit < 0.35 {
                    FreeAgentBlockReason::WageReservationMismatch
                } else {
                    FreeAgentBlockReason::AcceptanceRollFailed
                },
            );
            return false;
        }

        recorder.commitments.claim(
            offer.buyer_club_id,
            candidate.position_group,
            Some(offer.place),
        );
        signings.push(FreeAgentSigning {
            player_id: candidate.player_id,
            player_name: candidate.player_name.to_string(),
            from_club_id: candidate.club_id,
            from_club_name: candidate.club_name.to_string(),
            to_club_id: offer.buyer_club_id,
            reason: TransferReason::key("free_agent_market_clearing"),
            terms: offer.pricing.signed_terms(candidate),
            fills_group: None,
            request_id: None,
        });
        debug!(
            "Market clearing ({} tier): club {} signs long-term free agent {} (cp={:.2}, days_free={})",
            if tier.opportunistic_gate {
                "soft"
            } else {
                "hard"
            },
            offer.buyer_club_id,
            candidate.player_id,
            candidate.career_pressure,
            candidate.days_free
        );
        true
    }

    /// Early searches reach domestic and same-continent players and anyone
    /// released by a local employer. Price the wait and experience once.
    fn clearing_queue<'c>(
        candidates: &'c [FreeAgentCandidate<'c>],
        tier: &MarketClearingTier,
        signings: &[FreeAgentSigning],
        staged_ids: &FxHashSet<u32>,
        buyer_country_id: u32,
        buyer_country_code: &str,
        buyer_continent_id: u32,
    ) -> impl ExactSizeIterator<Item = &'c FreeAgentCandidate<'c>> + use<'c> {
        let mut eligible: Vec<_> = candidates
            .iter()
            .filter(|c| c.is_global_pool)
            .filter(|c| {
                // The days-free floor shrinks with quality: a strong free
                // body reaches the opportunistic outlet in weeks, not
                // months — clubs don't wait a quarter to notice a CA-140
                // player sitting on the market.
                c.career_pressure >= tier.min_pressure
                    || c.days_free
                        >= FreeAgentMarketCalculator::quality_scaled_min_days(
                            tier.min_days_free,
                            c.ability,
                        )
            })
            .filter(|c| {
                !tier.locality_restricted
                    || c.local_to(buyer_country_id, buyer_country_code)
                    || c.nationality_continent_id == buyer_continent_id
            })
            .filter(|c| !signings.iter().any(|s| s.player_id == c.player_id))
            .filter(|c| !staged_ids.contains(&c.player_id))
            .map(|man| {
                let score = FreeAgentMarketCalculator::clearing_queue_score(
                    man.career_pressure,
                    man.ability,
                    man.days_free,
                ) + 0.045 * man.experience.recognition();
                (score, man)
            })
            .collect();
        eligible.sort_by(|(a, left), (b, right)| {
            b.partial_cmp(a)
                .unwrap_or(Ordering::Equal)
                .then_with(|| right.days_free.cmp(&left.days_free))
        });
        eligible.into_iter().map(|(_, man)| man)
    }

    /// The country-level realism gates, widened for a player a year-plus on
    /// the market. Returns the reputation drop this candidate has earned the
    /// right to — the same number the acceptance score reads later — or
    /// nothing at all when one of the gates says he cannot land here.
    fn clearing_realism_gates(
        candidate: &FreeAgentCandidate,
        buyer_country_reputation: u16,
        buyer_continent_id: u32,
        buyer_region_prestige: f32,
        visibility: &FreeAgentMarketVisibility,
        recorder: &mut BlockReasonRecorder,
    ) -> Option<i32> {
        // A year-plus on the market unlocks the widest allowance,
        // independent of which tier is running.
        let last_chance = candidate.days_free >= 365;

        // Country-level realism gates, widened for LastChance.
        let rep_drop = FreeAgentMarketCalculator::rep_drop_allowed(
            candidate.career_pressure,
            candidate.age,
            candidate.ability,
        ) + if last_chance { 600 } else { 0 };
        if (buyer_country_reputation as i32 + rep_drop) < candidate.reference_reputation as i32 {
            recorder.record(
                candidate.player_id,
                FreeAgentBlockReason::CountryReputationGap,
            );
            return None;
        }
        let cross_floor = if last_chance { 0.75 } else { 0.85 };
        if FreeAgentMarketCalculator::cross_continent_blocked(
            candidate.nationality_continent_id == buyer_continent_id,
            candidate.nationality_region.league_prestige(),
            buyer_region_prestige,
            candidate.career_pressure,
            cross_floor,
            candidate.reference_reputation,
            visibility.import_capacity(),
        ) {
            recorder.record(
                candidate.player_id,
                FreeAgentBlockReason::CrossContinentPressureTooLow,
            );
            return None;
        }
        let region_drop = FreeAgentMarketCalculator::region_drop_allowed(
            candidate.career_pressure,
            candidate.reference_reputation,
        ) + if last_chance { 0.10 } else { 0.0 };
        if candidate.nationality_region.league_prestige() > buyer_region_prestige + region_drop {
            recorder.record(candidate.player_id, FreeAgentBlockReason::RegionPrestigeGap);
            return None;
        }
        // The clearing tiers are the backstop, not a bypass: a market
        // that has never seen anyone like him does not sign him just
        // because his contract ran out somewhere else.
        if !visibility.is_visible(candidate)
            && !visibility
                .observers
                .keys()
                .any(|id| visibility.club_sees(*id, candidate, 0))
        {
            recorder.record(candidate.player_id, FreeAgentBlockReason::MarketUnfamiliar);
            return None;
        }

        Some(rep_drop)
    }

    /// Which buyer takes him. The soft tier keeps the lowest-tier first-fit —
    /// it IS the local outlet, and a local club taking a punt is exactly the
    /// first club with room. The hard tier picks among the clubs whose band
    /// fits by visibility-weighted sampling, so "the random team that urgently
    /// needs a player" stops being the mechanism: a fitting club that knows his
    /// market gets him ahead of one that does not.
    fn clearing_buyers<'b>(
        candidate: &FreeAgentCandidate,
        buyers: &'b [MarketClearingBuyer],
        tier: &MarketClearingTier,
        candidate_market: &ClearingMarketKnowledge<'_>,
        pending: &[FreeAgentSigning],
        recorder: &mut BlockReasonRecorder,
    ) -> Vec<((&'b MarketClearingBuyer, u8, u8), f32)> {
        let mut too_good_everywhere = true;
        let mut fitting = Vec::new();
        // Clubs whose band fits but whose foreigner quota is full — the
        // difference between "nobody wants him" and "nobody can
        // register him", which is a different answer for the player.
        let mut unregistrable_fits = 0usize;
        // Clubs whose band fits but where he would land surplus — a club
        // already stocked with better men at his position.
        let mut stocked_fits = 0usize;
        for buyer in buyers {
            if candidate.was_let_go_by(buyer.club_id)
                || recorder
                    .commitments
                    .contacted(buyer.club_id, candidate.player_id)
                || recorder
                    .commitments
                    .occupied(buyer.club_id, candidate.position_group)
                || !candidate_market
                    .visibility
                    .club_sees(buyer.club_id, candidate, 0)
            {
                continue;
            }
            let min_ca = FreeAgentMarketCalculator::min_acceptable_ca(
                buyer.club_score,
                candidate.position_group,
                candidate.career_pressure,
            );
            let max_ca = FreeAgentMarketCalculator::max_acceptable_ca(
                buyer.club_score,
                candidate.position_group,
                candidate.career_pressure,
            );
            if candidate.ability <= max_ca {
                too_good_everywhere = false;
            }
            if candidate.ability >= min_ca && candidate.ability <= max_ca {
                if buyer.clearing_role(candidate).is_none()
                    || pending
                        .iter()
                        .any(|s| s.lands_in(buyer.club_id, candidate.position_group))
                {
                    stocked_fits += 1;
                    continue;
                }
                // A club with no registration slot left for a foreigner
                // is not a landing spot, however well he fits: signing
                // him produces an omitted registration, not a squad
                // member, and the surplus machinery lists him for it.
                if buyer
                    .foreign_slots
                    .would_block(candidate.nationality_country_id)
                {
                    unregistrable_fits += 1;
                    continue;
                }
                let familiarity = 0.3 + 0.7 * candidate_market.of(buyer).clamp(0.0, 1.0);
                let weight = buyer.position_depth_need(candidate.position_group) * familiarity;
                fitting.push(((buyer, min_ca, max_ca), weight));
            }
        }
        if fitting.is_empty() && unregistrable_fits > 0 {
            recorder.record(
                candidate.player_id,
                FreeAgentBlockReason::NoRegistrationSlot,
            );
        }
        if fitting.is_empty() && stocked_fits > 0 {
            recorder.record(candidate.player_id, FreeAgentBlockReason::SurplusOnArrival);
        }
        if fitting.is_empty() {
            recorder.record(
                candidate.player_id,
                if too_good_everywhere {
                    FreeAgentBlockReason::AboveMaximumAbility
                } else {
                    FreeAgentBlockReason::BelowMinimumAbility
                },
            );
        }
        CoverSearch::order(
            &mut fitting,
            candidate_market.date,
            candidate.player_id,
            || (!tier.locality_restricted).then(|| IntegerUtils::random(0, 10000) as f32 / 10000.0),
        );
        fitting
    }

    /// Soft tier only: the opportunistic squad-fit gate. A club takes a punt
    /// on a free body only when the overall fit — depth need, affordability,
    /// locality, quality, pressure, professionalism — clears the stage-scaled
    /// threshold. This is what makes the early domestic layer a *selective*
    /// outlet rather than an indiscriminate sweep.
    #[allow(clippy::too_many_arguments)]
    fn opportunistic_gate_blocks(
        tier: &MarketClearingTier,
        candidate: &FreeAgentCandidate,
        buyer: &MarketClearingBuyer,
        buyer_country_id: u32,
        buyer_country_code: &str,
        buyer_continent_id: u32,
        wage_fit: f32,
        quality_fit: f32,
        recorder: &mut BlockReasonRecorder,
    ) -> bool {
        // Soft tier only: opportunistic squad-fit gate. A club takes
        // a punt on a free body only when the overall fit — depth
        // need, affordability, locality, quality, pressure,
        // professionalism — clears the stage-scaled threshold. This
        // is what makes the early domestic layer a *selective*
        // outlet rather than an indiscriminate sweep.
        if tier.opportunistic_gate {
            let stage = MarketStage::from_days_free(candidate.days_free);
            let locality = if candidate.local_to(buyer_country_id, buyer_country_code) {
                1.0
            } else if candidate.nationality_continent_id == buyer_continent_id {
                0.6
            } else {
                0.25
            };
            let fit = FreeAgentMarketCalculator::opportunistic_fit_score(
                buyer.position_depth_need(candidate.position_group),
                wage_fit,
                locality,
                quality_fit,
                candidate.career_pressure,
                candidate.professionalism_norm,
            );
            if fit < FreeAgentMarketCalculator::opportunistic_fit_threshold(stage) {
                recorder.record(candidate.player_id, FreeAgentBlockReason::NoMatchingRequest);
                return true;
            }
        }

        false
    }

    /// Is this club in emergency territory at all, and if so, what does the
    /// market look like from its side? `None` means the ordinary scouting
    /// pipeline has it covered — the squad is full enough, the club cannot
    /// accept anybody, or it has no first team to fill.
    fn emergency_club<'a>(
        country: &Country,
        club: &'a Club,
        config: &TransferConfig,
        registration: &SquadRegistrationLimits,
        base_per_club_cap: usize,
    ) -> Option<EmergencyClub<'a>> {
        if club.teams.teams.is_empty() {
            return None;
        }
        // Reuse the same squad-cap guard the normal matcher uses
        // — emergency fill cannot push past a club's max squad
        // size. `ClubView::can_accept_player` covers that.
        if !ClubView::can_accept_player(club) {
            return None;
        }

        let needs = FirstTeamSquadNeeds::for_club(club);
        if !needs.needs_emergency_fill() {
            return None;
        }
        // Once the squad is at or above the configured threshold
        // the normal scouting pipeline takes over.
        if needs.main_team_size >= config.emergency_squad_size_threshold
            && needs.group_shortfall() == 0
        {
            return None;
        }

        // Adaptive per-club cap: a club below 11 players gets a
        // higher cap so it can become playable in this tick. Country
        // cap still applies as a final ceiling so multiple unplayable
        // clubs don't all drain the market.
        let mut projected = EmergencyProjectedSquad::from_needs(&needs);
        for talk in country.transfer_market.incoming_for(club.id, 0) {
            if let Some(arrival) = &talk.free_agent_arrival
                && talk.current_offer.youth_team().is_none()
            {
                projected.apply_signing(arrival.group);
            }
        }
        let mut per_club_cap = base_per_club_cap;
        if projected.total < config.emergency_min_playable_size {
            let gap = config
                .emergency_min_playable_size
                .saturating_sub(projected.total);
            // Lift the cap up to the urgent floor (or the gap, if
            // larger). Don't compound `base + gap` because the
            // floor already encodes the playable-size target.
            per_club_cap = per_club_cap
                .max(config.emergency_urgent_per_club_cap_floor)
                .max(gap);
        }

        // Tier anchors for wage / role inference — match the
        // request-driven path so emergency deals fit on the same
        // market scale as the rest of the pipeline (overall_score,
        // the unit the tier anchor curves are calibrated for).
        let main_team = club.first_team();
        let buyer_club_score = main_team
            .map(|t| t.reputation.overall_score().clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let buyer_league_reputation = country
            .club_league(club.id)
            .map(|league| league.reputation)
            .unwrap_or(0);
        let buyer_negotiator_skill = main_team
            .and_then(|t| t.staffs.find_negotiator())
            .map(|s| (s.staff_attributes.mental.man_management as u32 * 5).min(100) as u8)
            .unwrap_or(50);
        let buyer_foreign_slots = registration.count(club);

        Some(EmergencyClub {
            club,
            projected,
            per_club_cap,
            ladder: club.teams.main().map(|team| team.squad_ladder()),
            anchors: EmergencyClubAnchors {
                club_score: buyer_club_score,
                league_reputation: buyer_league_reputation,
                negotiator_skill: buyer_negotiator_skill,
                foreign_slots: buyer_foreign_slots,
            },
        })
    }

    /// Price the deal and put it to the player. Emergency offers are realistic
    /// short deals, priced through the same shared wage chain as the regular
    /// matcher, and the emergency uplift is applied to the PROBABILITY rather
    /// than by lowering the threshold — so an implausible offer still gets a
    /// low chance, just slightly less low.
    #[allow(clippy::too_many_arguments)]
    fn emergency_offer_accepted(
        country: &Country,
        date: NaiveDate,
        recorder: &mut BlockReasonRecorder,
        best: &FreeAgentCandidate,
        slot: EmergencyGroupSlot,
        club: &Club,
        role: BuyerRoleFit,
        buyer_club_score: f32,
        buyer_league_reputation: u16,
        buyer_negotiator_skill: u8,
        buyer_rep: u16,
        global_offered_ids: &mut Vec<u32>,
        global_rejected_ids: &mut Vec<u32>,
        rejected_locally: &mut FxHashSet<u32>,
    ) -> Option<FreeAgentOfferPricing> {
        if !best.may_join(country, club.id) {
            return None;
        }
        // Stage wage / role / terms — emergency offers are
        // realistic short deals, priced through the same
        // shared wage chain as the regular matcher and the
        // staged depth flow, then run through the acceptance
        // roll lifted by the emergency multiplier.
        let pricing = FreeAgentOfferPricing::compute(
            best,
            slot.group,
            role,
            buyer_club_score,
            buyer_league_reputation,
            buyer_negotiator_skill,
            buyer_rep,
        );

        if recorder.commitments.contacted(club.id, best.player_id) {
            rejected_locally.insert(best.player_id);
            return None;
        }
        let place = if best.is_global_pool {
            let Some(place) = recorder.proposal(
                country,
                club,
                date,
                best,
                pricing.signed_terms(best),
                &TransferReason::key(slot.reason),
                None,
            ) else {
                rejected_locally.insert(best.player_id);
                return None;
            };
            Some(place)
        } else {
            None
        };
        recorder.offer(club.id, best);

        // Acceptance: same composition as the regular matcher
        // (wage / role / prestige / quality_fit / pressure),
        // multiplied by the emergency uplift so the short-deal
        // pitch translates into a higher acceptance chance.
        // Crucially the multiplier is applied on the probability
        // — not by lowering the threshold — so an implausible
        // offer still gets a low probability, just slightly less
        // low.
        let rep_drop = FreeAgentMarketCalculator::rep_drop_allowed(
            best.career_pressure,
            best.age,
            best.ability,
        );
        let min_ca = FreeAgentMarketCalculator::min_acceptable_ca(
            buyer_club_score,
            slot.group,
            best.career_pressure,
        );
        let max_ca = FreeAgentMarketCalculator::max_acceptable_ca(
            buyer_club_score,
            slot.group,
            best.career_pressure,
        );
        let base_prob = best.willingness(
            club.id,
            &pricing,
            FreeAgentMarketCalculator::prestige_score(
                buyer_rep,
                best.reference_reputation,
                rep_drop,
            ),
            FreeAgentMarketCalculator::quality_fit_score(best.ability, min_ca, max_ca),
        );
        let prob = (base_prob
            * EmergencySquadFillStrategy::EMERGENCY_ACCEPTANCE_MULTIPLIER
            * best.floor_allows(buyer_league_reputation))
        .clamp(0.0, 1.0);

        if best.is_global_pool {
            // Global-pool offer: bump the player's `offered`
            // counter regardless of acceptance, so the 30-day
            // window stays consistent with normal matching.
            #[cfg(feature = "career-census")]
            pricing
                .signed_terms(best)
                .observe(best.player_id, club.id, "emergency");
            global_offered_ids.push(best.player_id);
        }

        let acceptance_roll = IntegerUtils::random(1, 1000) as f32 / 1000.0;
        if acceptance_roll > prob {
            if best.is_global_pool {
                #[cfg(feature = "career-census")]
                PoolEvent::Refused(best.player_id, club.id).record();
                global_rejected_ids.push(best.player_id);
            }
            debug!(
                "Emergency offer rejected: club {} → player {} ({:?}, prob={:.2})",
                club.id, best.player_id, slot.group, prob
            );
            // Skip this candidate for the rest of the pass at
            // this club — they declined once and shouldn't be
            // re-asked this tick — and try another candidate
            // for the same slot. The country / per-club caps
            // still bound the loop so a stream of rejections
            // can't run forever; once the picker exhausts the
            // pool it returns None and the outer break fires.
            rejected_locally.insert(best.player_id);
            return None;
        }

        recorder.commitments.claim(club.id, slot.group, place);
        Some(pricing)
    }
}

/// Parameters for one market-clearing tier ([`FreeAgentPass::run_market_clearing_tier`]).
/// The soft tier (early, local, opportunistic) and the hard tier
/// (long-tail, broad) differ only in these knobs.
struct MarketClearingTier {
    /// Career-pressure floor for tier eligibility.
    min_pressure: f32,
    /// Days-free floor for tier eligibility (either criterion qualifies).
    min_days_free: i64,
    /// Per-country per-day signing cap for this tier.
    cap: usize,
    /// Soft tier: restrict candidates to the buyer country's domestic /
    /// same-continent market.
    locality_restricted: bool,
    /// Soft tier: require the opportunistic squad-fit score to clear the
    /// stage threshold before an offer is made.
    opportunistic_gate: bool,
    /// Extra percentage points on the daily signing chance during the
    /// peak post-season window; zero off-season.
    peak_chance_bonus: f32,
}

/// Picks the next emergency slot from the running projected squad.
/// The plan always starts at GK > DEF > FWD > MID (the legacy order)
/// while any per-group minimum is unmet, then rotates depth into the
/// currently thinnest group. Returns `None` when the projection is
/// fully satisfied so the caller can break out of the loop.
struct EmergencySlotPlanner;

impl EmergencySlotPlanner {
    fn next_slot(
        projected: &EmergencyProjectedSquad,
        empty_groups: &FxHashSet<PlayerFieldPositionGroup>,
    ) -> Option<EmergencyGroupSlot> {
        use crate::transfers::squad::needs::{
            MIN_GROUP_DEFENDER, MIN_GROUP_FORWARD, MIN_GROUP_GOALKEEPER, MIN_GROUP_MIDFIELDER,
        };
        if MIN_GROUP_GOALKEEPER > projected.gk
            && !empty_groups.contains(&PlayerFieldPositionGroup::Goalkeeper)
        {
            return Some(EmergencyGroupSlot {
                group: PlayerFieldPositionGroup::Goalkeeper,
                missing: MIN_GROUP_GOALKEEPER - projected.gk,
                reason: "emergency_squad_fill_gk",
            });
        }
        if MIN_GROUP_DEFENDER > projected.def
            && !empty_groups.contains(&PlayerFieldPositionGroup::Defender)
        {
            return Some(EmergencyGroupSlot {
                group: PlayerFieldPositionGroup::Defender,
                missing: MIN_GROUP_DEFENDER - projected.def,
                reason: "emergency_squad_fill_def",
            });
        }
        if MIN_GROUP_FORWARD > projected.fwd
            && !empty_groups.contains(&PlayerFieldPositionGroup::Forward)
        {
            return Some(EmergencyGroupSlot {
                group: PlayerFieldPositionGroup::Forward,
                missing: MIN_GROUP_FORWARD - projected.fwd,
                reason: "emergency_squad_fill_fwd",
            });
        }
        if MIN_GROUP_MIDFIELDER > projected.mid
            && !empty_groups.contains(&PlayerFieldPositionGroup::Midfielder)
        {
            return Some(EmergencyGroupSlot {
                group: PlayerFieldPositionGroup::Midfielder,
                missing: MIN_GROUP_MIDFIELDER - projected.mid,
                reason: "emergency_squad_fill_mid",
            });
        }
        // Group minimums all met (or exhausted) — pick the thinnest
        // group for depth, skipping any that have no candidates left
        // this tick. The caller's outer check on `needs_more_signings`
        // already gates whether we get here at all.
        let depth_group = EmergencySlotPlanner::depth_group(projected, empty_groups)?;
        Some(EmergencyGroupSlot {
            group: depth_group,
            missing: 1,
            reason: "emergency_squad_fill_depth",
        })
    }

    /// Same logic as `EmergencyProjectedSquad::thinnest_group` but
    /// honours the empty-groups set so a dead pool doesn't deadlock
    /// the depth tail.
    fn depth_group(
        projected: &EmergencyProjectedSquad,
        empty_groups: &FxHashSet<PlayerFieldPositionGroup>,
    ) -> Option<PlayerFieldPositionGroup> {
        let fallback = projected.thinnest_group();
        if !empty_groups.contains(&fallback) {
            return Some(fallback);
        }
        // The thinnest group is dead — try the others in order of
        // shortfall, then by tie-breaker.
        let mut candidates = [
            PlayerFieldPositionGroup::Defender,
            PlayerFieldPositionGroup::Midfielder,
            PlayerFieldPositionGroup::Forward,
            PlayerFieldPositionGroup::Goalkeeper,
        ];
        candidates.sort_by_key(|g| -EmergencySlotPlanner::gap_for(projected, *g));
        candidates.into_iter().find(|g| !empty_groups.contains(g))
    }

    fn gap_for(projected: &EmergencyProjectedSquad, group: PlayerFieldPositionGroup) -> i32 {
        use crate::transfers::squad::needs::{
            MIN_GROUP_DEFENDER, MIN_GROUP_FORWARD, MIN_GROUP_GOALKEEPER, MIN_GROUP_MIDFIELDER,
        };
        match group {
            PlayerFieldPositionGroup::Goalkeeper => {
                (MIN_GROUP_GOALKEEPER as i32) - (projected.gk as i32)
            }
            PlayerFieldPositionGroup::Defender => {
                (MIN_GROUP_DEFENDER as i32) - (projected.def as i32)
            }
            PlayerFieldPositionGroup::Midfielder => {
                (MIN_GROUP_MIDFIELDER as i32) - (projected.mid as i32)
            }
            PlayerFieldPositionGroup::Forward => {
                (MIN_GROUP_FORWARD as i32) - (projected.fwd as i32)
            }
        }
    }
}

/// Hard realism filters shared with the normal free-agent matcher.
/// Wraps the gate family (quality / reputation / region) on a unit
/// struct so the picker can call `EmergencyRealismGates::passes(...)`
/// once and every check stays in lockstep with the rest of the
/// transfer pipeline. Strictness from
/// [`EmergencyBuyerContext::strictness`] decides how much slack each
/// gate gets — depth slots run at full strength, urgent group fills
/// widen the band slightly, a no-keeper GK fill widens it the most.
struct EmergencyRealismGates;

impl EmergencyRealismGates {
    /// Every gate must pass for the candidate to enter scoring. Returns the
    /// reason the candidate failed so the emergency pass can explain a long
    /// sit the same way the request matcher does.
    fn evaluate(
        candidate: &FreeAgentCandidate,
        buyer: &EmergencyBuyerContext,
        group: PlayerFieldPositionGroup,
        visibility: &FreeAgentMarketVisibility,
    ) -> Result<(), FreeAgentBlockReason> {
        if !EmergencyRealismGates::passes_quality(candidate, buyer, group) {
            // Which SIDE of the band he fell off, read off the band itself
            // rather than guessed from a threshold — the diagnosis layer
            // shows this to the player, and "too good for everyone" and
            // "not good enough for anyone" are opposite answers.
            let floor = FreeAgentMarketCalculator::min_acceptable_ca(
                buyer.club_reputation_score,
                group,
                candidate.career_pressure,
            );
            return Err(if candidate.ability < floor {
                FreeAgentBlockReason::BelowMinimumAbility
            } else {
                FreeAgentBlockReason::AboveMaximumAbility
            });
        }
        if !EmergencyRealismGates::passes_reputation(candidate, buyer) {
            return Err(FreeAgentBlockReason::CountryReputationGap);
        }
        if !EmergencyRealismGates::passes_region(candidate, buyer) {
            return Err(FreeAgentBlockReason::RegionPrestigeGap);
        }
        if !EmergencyRealismGates::passes_market(candidate, buyer, visibility) {
            return Err(FreeAgentBlockReason::MarketUnfamiliar);
        }
        if buyer.would_block_registration(candidate.nationality_country_id) {
            return Err(FreeAgentBlockReason::NoRegistrationSlot);
        }
        Ok(())
    }

    /// Has this market heard of anybody like him?
    ///
    /// The emergency pass is the "random team that urgently needs a player"
    /// of the original complaint, and it was the one door with no visibility
    /// gate at all — the corridor entered only as six points of score, which
    /// a thin pool erases. A club that cannot field a side looks HARDER, and
    /// harder here is measured in rungs of the market ladder rather than in
    /// a slackened multiplier: `Strict` (depth cover) reads the bar as
    /// written, `Standard` (an urgent group fill) reads it one stage
    /// looser, and `Flexible` (the no-keeper carve-out) two. None of the
    /// three turns it off.
    fn passes_market(
        candidate: &FreeAgentCandidate,
        buyer: &EmergencyBuyerContext,
        visibility: &FreeAgentMarketVisibility,
    ) -> bool {
        let relief = match buyer.strictness {
            EmergencyStrictness::Strict => 0,
            EmergencyStrictness::Standard => 1,
            EmergencyStrictness::Flexible => 2,
        };
        visibility.club_sees(buyer.club_id, candidate, relief)
    }

    /// Same CA band the normal global matcher uses, tuned per slot:
    /// `Flexible` (no-keeper GK) widens the floor so any registered
    /// goalkeeper qualifies; `Strict` (depth) tightens the ceiling so
    /// a buyer can't sign a star slumming under the "we needed a
    /// body" banner. Maps onto the existing
    /// `FreeAgentMarketCalculator::min_acceptable_ca` /
    /// `max_acceptable_ca` curves so the emergency band reads off the
    /// same tier-anchored math as everywhere else.
    fn passes_quality(
        candidate: &FreeAgentCandidate,
        buyer: &EmergencyBuyerContext,
        group: PlayerFieldPositionGroup,
    ) -> bool {
        let base_min = FreeAgentMarketCalculator::min_acceptable_ca(
            buyer.club_reputation_score,
            group,
            candidate.career_pressure,
        );
        let base_max = FreeAgentMarketCalculator::max_acceptable_ca(
            buyer.club_reputation_score,
            group,
            candidate.career_pressure,
        );
        let (eff_min, eff_max) = match buyer.strictness {
            EmergencyStrictness::Flexible => {
                (base_min.saturating_sub(15), base_max.saturating_add(5))
            }
            EmergencyStrictness::Standard => (base_min, base_max),
            EmergencyStrictness::Strict => {
                // Depth slots don't get the overreach band — a
                // 4500-rep buyer cannot credibly sign a CA-180 free
                // agent for emergency depth, even if pressure is high.
                (base_min, base_max.saturating_sub(5))
            }
        };
        candidate.ability >= eff_min && candidate.ability <= eff_max
    }

    /// Sliding country-rep gate, shared with the normal matcher.
    /// `Flexible` slots add an 800-point emergency bonus on top of
    /// the player-side allowance; `Standard` adds 400; `Strict`
    /// adds nothing — depth fills never get the urgent uplift.
    fn passes_reputation(candidate: &FreeAgentCandidate, buyer: &EmergencyBuyerContext) -> bool {
        let base = FreeAgentMarketCalculator::rep_drop_allowed(
            candidate.career_pressure,
            candidate.age,
            candidate.ability,
        );
        let bonus = match buyer.strictness {
            EmergencyStrictness::Flexible => 800,
            EmergencyStrictness::Standard => 400,
            EmergencyStrictness::Strict => 0,
        };
        let allowed = base + bonus;
        (buyer.country_reputation as i32 + allowed) >= candidate.reference_reputation as i32
    }

    /// Region-prestige gate, shared with the normal matcher. Same
    /// country always passes — domestic candidates skip the gate.
    /// Every strictness level fires the hard cross-continent guard,
    /// only the pressure floor differs: `Strict` 0.85, `Standard` 0.75,
    /// `Flexible` 0.65. The Flexible (no-keeper GK fill) floor is the
    /// softest carve-out we allow — a Russian veteran can land at a
    /// Cameroonian club when he is well past his peak and the team
    /// has no other keeper, but a routine mid-career Russian moving
    /// to West Africa for an emergency GK slot stays blocked. The
    /// previous "empty net beats any keeper" carve-out let routine
    /// step-downs through and was reported as unrealistic.
    fn passes_region(candidate: &FreeAgentCandidate, buyer: &EmergencyBuyerContext) -> bool {
        if !candidate.is_global_pool
            || candidate
                .nationality_country_code
                .eq_ignore_ascii_case(&buyer.country_code)
        {
            return true;
        }
        let same_continent = candidate.nationality_continent_id == buyer.continent_id;
        let cross_continent_min_pressure = match buyer.strictness {
            EmergencyStrictness::Strict => Some(0.85),
            EmergencyStrictness::Standard => Some(0.75),
            EmergencyStrictness::Flexible => Some(0.65),
        };
        if let Some(min_pressure) = cross_continent_min_pressure
            && FreeAgentMarketCalculator::cross_continent_blocked(
                same_continent,
                candidate.nationality_region.league_prestige(),
                buyer.region_prestige,
                candidate.career_pressure,
                min_pressure,
                candidate.reference_reputation,
                buyer.import_capacity,
            )
        {
            return false;
        }
        let base = FreeAgentMarketCalculator::region_drop_allowed(
            candidate.career_pressure,
            candidate.reference_reputation,
        );
        let strictness_extra = match buyer.strictness {
            EmergencyStrictness::Flexible => 0.20,
            EmergencyStrictness::Standard => 0.08,
            EmergencyStrictness::Strict => 0.0,
        };
        let continent_bonus = if same_continent { 0.05 } else { 0.0 };
        let allowed = base + strictness_extra + continent_bonus;
        candidate.nationality_region.league_prestige() <= buyer.region_prestige + allowed
    }
}

/// Pick the highest-scoring free-agent candidate for one emergency
/// slot. Returns `None` when no candidate clears the realism gates or
/// the strategy's minimum score. Sorting is delegated to
/// [`EmergencyCandidateOrdering`] so locality (domestic / in-country /
/// same-continent / pressure / rep-mismatch / ability fit) outranks
/// raw ability — the depth signing should be the realistic local
/// pick, not the strongest cross-region option.
struct EmergencyCandidatePicker;

impl EmergencyCandidatePicker {
    #[allow(clippy::too_many_arguments)]
    fn ranked<'a>(
        candidates: impl Iterator<Item = &'a FreeAgentCandidate<'a>>,
        signings: &[FreeAgentSigning],
        rejected_locally: &FxHashSet<u32>,
        slot: EmergencyGroupSlot,
        buyer_ctx: &EmergencyBuyerContext,
        buying_club_id: u32,
        visibility: &FreeAgentMarketVisibility,
        recorder: &mut BlockReasonRecorder,
    ) -> Vec<(&'a FreeAgentCandidate<'a>, f32)> {
        let mut scored: Vec<(&FreeAgentCandidate, f32)> = candidates
            .filter(|c| !c.was_let_go_by(buying_club_id))
            .filter(|c| c.position_group == slot.group)
            .filter(|c| !signings.iter().any(|s| s.player_id == c.player_id))
            .filter(|c| !rejected_locally.contains(&c.player_id))
            .filter(|c| {
                match EmergencyRealismGates::evaluate(c, buyer_ctx, slot.group, visibility) {
                    Ok(()) => true,
                    Err(reason) => {
                        if c.is_global_pool {
                            recorder.record(c.player_id, reason);
                        }
                        false
                    }
                }
            })
            .filter_map(|c| {
                let view = EmergencyCandidateView {
                    ability: c.ability,
                    age: c.age,
                    same_country_nationality: c
                        .nationality_country_code
                        .eq_ignore_ascii_case(&buyer_ctx.country_code),
                    same_continent: c.nationality_continent_id == buyer_ctx.continent_id,
                    reference_reputation: c.reference_reputation,
                    career_pressure: c.career_pressure,
                    region_prestige: c.nationality_region.league_prestige(),
                    is_global_pool: c.is_global_pool,
                    market_affinity: visibility.affinity_of(c.player_id),
                };
                EmergencySquadFillStrategy::score(&view, buyer_ctx).and_then(|score| {
                    if score < EmergencySquadFillStrategy::MIN_ACCEPTABLE_SCORE {
                        None
                    } else {
                        Some((c, score))
                    }
                })
            })
            .collect();

        scored.sort_by(|a, b| EmergencyCandidateOrdering::cmp(a, b, buyer_ctx, slot.group));
        // Don't hard-lock onto the single deterministic top: among the
        // genuinely interchangeable head of the ranking (same locality,
        // score within an epsilon) make a weighted random pick so the
        // same free agent doesn't funnel to the same club every tick.
        scored
    }
}

/// Picks one candidate from the interchangeable head of an already-sorted
/// emergency candidate list. The deterministic ordering in
/// [`EmergencyCandidateOrdering`] leaves a cluster of near-equal
/// candidates (same locality tier, score within
/// [`EmergencyTopClusterSelector::SCORE_EPSILON`]) separated only by the continuous
/// `career_pressure` tiebreak — which always crowned the same player,
/// so the same club re-signed the same free agent season after season.
///
/// This selector keeps the full calibrated preference order (anyone who
/// beats the leader on a locality key sorts ahead and is the leader; the
/// cluster never reaches below it) but, *within* that already-near-equal
/// tier, draws a weighted random pick. The weight still favours the most
/// pressured / best-fitting candidate (the signals the deterministic
/// tiebreak used) so the previous favourite stays the favourite — just
/// not a certainty. A single-member cluster returns deterministically
/// with no RNG draw, so unambiguous picks (and their tests) are
/// unchanged.
struct EmergencyTopClusterSelector;

impl EmergencyTopClusterSelector {
    /// Score window (in raw score points) within which two candidates
    /// count as interchangeable. Sized below the gap between adjacent
    /// ability/locality buckets in [`EmergencySquadFillStrategy::score`]
    /// so the cluster never merges a meaningfully weaker fit with a
    /// stronger one — only candidates the ordering already treats as a
    /// near-tie are grouped.
    const SCORE_EPSILON: f32 = 6.0;
    /// Weight gain for a fully-pressured candidate. Keeps the most
    /// desperate free agent the favourite (~4x the base weight at full
    /// pressure) without the old 100% lock.
    const W_PRESSURE: f32 = 3.0;
    /// Weight gain for a perfect ability-fit candidate. Smaller than the
    /// pressure term — fit already shaped the score that defined the
    /// cluster; this just nudges ties.
    const W_FIT: f32 = 1.5;

    /// Length of the interchangeable prefix of `scored`. The list is
    /// pre-sorted by score(desc) then the locality keys, so the cluster
    /// is a contiguous run from index 0: every member is within
    /// [`EmergencyTopClusterSelector::SCORE_EPSILON`] of the leader's score and shares the
    /// leader's three locality keys (domestic / in-country / continent).
    fn cluster_len(scored: &[(&FreeAgentCandidate, f32)], buyer: &EmergencyBuyerContext) -> usize {
        let Some((leader, leader_score)) = scored.first() else {
            return 0;
        };
        let leader_keys = EmergencyTopClusterSelector::locality_keys(leader, buyer);
        let mut len = 1;
        for (candidate, score) in scored.iter().skip(1) {
            if (score - leader_score).abs() > EmergencyTopClusterSelector::SCORE_EPSILON {
                break;
            }
            if EmergencyTopClusterSelector::locality_keys(candidate, buyer) != leader_keys {
                break;
            }
            len += 1;
        }
        len
    }

    /// The three categorical locality flags the ordering keys on, packed
    /// so two candidates compare equal only when they sit in the same
    /// locality tier relative to the buyer.
    fn locality_keys(
        candidate: &FreeAgentCandidate,
        buyer: &EmergencyBuyerContext,
    ) -> (bool, bool, bool) {
        let domestic = candidate
            .nationality_country_code
            .eq_ignore_ascii_case(&buyer.country_code);
        let in_country = !candidate.is_global_pool;
        let same_continent = candidate.nationality_continent_id == buyer.continent_id;
        (domestic, in_country, same_continent)
    }

    /// Soft version of the deterministic `career_pressure` / `ability_fit`
    /// tiebreak: every cluster member keeps a nonzero base weight so it
    /// genuinely competes, with the most pressured / best-fitting members
    /// favoured.
    fn weight(
        candidate: &FreeAgentCandidate,
        buyer: &EmergencyBuyerContext,
        group: PlayerFieldPositionGroup,
    ) -> f32 {
        let min_ca = FreeAgentMarketCalculator::min_acceptable_ca(
            buyer.club_reputation_score,
            group,
            candidate.career_pressure,
        );
        let max_ca = FreeAgentMarketCalculator::max_acceptable_ca(
            buyer.club_reputation_score,
            group,
            candidate.career_pressure,
        );
        let ability_fit =
            FreeAgentMarketCalculator::quality_fit_score(candidate.ability, min_ca, max_ca);
        1.0 + candidate.career_pressure.clamp(0.0, 1.0) * EmergencyTopClusterSelector::W_PRESSURE
            + ability_fit.clamp(0.0, 1.0) * EmergencyTopClusterSelector::W_FIT
    }

    /// Return the chosen candidate. Empty list → `None`; single-member
    /// cluster → the leader with no RNG draw; otherwise a weighted
    /// roulette pick over the cluster.
    fn choose<'a>(
        scored: &[(&'a FreeAgentCandidate<'a>, f32)],
        buyer: &EmergencyBuyerContext,
        group: PlayerFieldPositionGroup,
    ) -> Option<&'a FreeAgentCandidate<'a>> {
        let len = EmergencyTopClusterSelector::cluster_len(scored, buyer);
        if len == 0 {
            return None;
        }
        if len == 1 {
            return Some(scored[0].0);
        }
        let cluster = &scored[..len];
        let total: f32 = cluster
            .iter()
            .map(|(c, _)| Self::weight(c, buyer, group))
            .sum();
        // `total` >= len >= 2 because every weight carries a 1.0 base, so
        // the draw can't divide by zero or land outside the run.
        let roll = IntegerUtils::random(1, 1_000_000) as f32 / 1_000_000.0;
        let target = roll * total;
        let mut acc = 0.0;
        for (candidate, _) in cluster {
            acc += Self::weight(candidate, buyer, group);
            if acc >= target {
                return Some(candidate);
            }
        }
        // Float rounding fallback — return the last cluster member.
        cluster.last().map(|(c, _)| *c)
    }
}

/// Locality-aware ordering for emergency candidates. Score first so
/// genuinely unsuitable picks can't sneak through on a domestic-only
/// tiebreak, then the locality and fit criteria the user spec calls
/// out. Wrapped on a unit struct so the comparator and its key
/// stay together and the picker call site reads as one method call.
struct EmergencyCandidateOrdering;

impl EmergencyCandidateOrdering {
    /// Compare two scored candidates. Returns the ordering such that
    /// the better candidate sorts first (descending on score and the
    /// preference signals, ascending on rep mismatch).
    fn cmp(
        a: &(&FreeAgentCandidate, f32),
        b: &(&FreeAgentCandidate, f32),
        buyer: &EmergencyBuyerContext,
        group: PlayerFieldPositionGroup,
    ) -> Ordering {
        let ka = Self::key(a.0, a.1, buyer, group);
        let kb = Self::key(b.0, b.1, buyer, group);
        // Score (desc) > domestic > in-country > same-continent >
        // career pressure > smallest rep mismatch > best ability fit.
        kb.score
            .partial_cmp(&ka.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| kb.domestic.cmp(&ka.domestic))
            .then_with(|| kb.in_country.cmp(&ka.in_country))
            .then_with(|| kb.same_continent.cmp(&ka.same_continent))
            .then_with(|| {
                kb.career_pressure
                    .partial_cmp(&ka.career_pressure)
                    .unwrap_or(Ordering::Equal)
            })
            .then_with(|| ka.rep_mismatch.cmp(&kb.rep_mismatch))
            .then_with(|| {
                kb.ability_fit
                    .partial_cmp(&ka.ability_fit)
                    .unwrap_or(Ordering::Equal)
            })
    }

    fn key(
        candidate: &FreeAgentCandidate,
        score: f32,
        buyer: &EmergencyBuyerContext,
        group: PlayerFieldPositionGroup,
    ) -> EmergencyOrderingKey {
        let domestic = candidate
            .nationality_country_code
            .eq_ignore_ascii_case(&buyer.country_code);
        let in_country = !candidate.is_global_pool;
        let same_continent = candidate.nationality_continent_id == buyer.continent_id;
        let rep_mismatch =
            (candidate.reference_reputation as i32 - buyer.country_reputation as i32).abs();
        let min_ca = FreeAgentMarketCalculator::min_acceptable_ca(
            buyer.club_reputation_score,
            group,
            candidate.career_pressure,
        );
        let max_ca = FreeAgentMarketCalculator::max_acceptable_ca(
            buyer.club_reputation_score,
            group,
            candidate.career_pressure,
        );
        let ability_fit =
            FreeAgentMarketCalculator::quality_fit_score(candidate.ability, min_ca, max_ca);
        EmergencyOrderingKey {
            score: score + 0.045 * candidate.experience.recognition(),
            domestic,
            in_country,
            same_continent,
            career_pressure: candidate.career_pressure,
            rep_mismatch,
            ability_fit,
        }
    }
}

/// Packed sort key for the locality-aware ordering. Held by value so
/// the picker's `sort_by` closure can compare two keys without
/// re-running the per-field math twice per comparison.
struct EmergencyOrderingKey {
    score: f32,
    domestic: bool,
    in_country: bool,
    same_continent: bool,
    career_pressure: f32,
    rep_mismatch: i32,
    ability_fit: f32,
}

/// Reconcile a completed free signing with the brief that produced the offer.
/// An emergency arrival can cover stand-alone immediate vacancies in the same group.
struct TransferPlanSync;

impl TransferPlanSync {
    fn mark_fulfilled(
        country: &mut Country,
        club_id: u32,
        group: PlayerFieldPositionGroup,
        request_id: Option<u32>,
    ) {
        if let Some(club) = country.clubs.iter_mut().find(|c| c.id == club_id) {
            for request in club.transfer_plan.transfer_requests.iter_mut() {
                if request.position.position_group() != group
                    || !request_id.map_or_else(
                        || request.horizon() == RecruitmentHorizon::Immediate,
                        |id| id == request.id,
                    )
                {
                    continue;
                }
                if request.status == TransferRequestStatus::Fulfilled
                    || request.status == TransferRequestStatus::Abandoned
                {
                    continue;
                }
                // A Negotiating request is owned by a live pursuit — the
                // resolver stamps it at resolution. Stamping it Fulfilled
                // here made the in-flight deal invisible to the plan: the
                // negotiation still completed and the club ended up with
                // two signings for one need.
                if request.status == TransferRequestStatus::Negotiating {
                    continue;
                }
                request.status = TransferRequestStatus::Fulfilled;
            }
        }
    }
}

/// Buyer-side anchors for one club evaluating free-agent candidates
/// against a transfer request. Bundles the tier / locality fields the
/// gates, ordering, and offer pricing all read so the request loop
/// passes one context instead of seven scalars.
struct RequestBuyerContext<'a> {
    youth_place: bool,
    club_id: u32,
    club_score: f32,
    league_reputation: u16,
    negotiator_skill: u8,
    country_reputation: u16,
    continent_id: u32,
    region_prestige: f32,
    /// Per-candidate visibility of this market, built once for the whole
    /// country — see [`FreeAgentMarketVisibility`].
    visibility: &'a FreeAgentMarketVisibility,
    /// The club's room under its league's foreigner quota. Counted once per
    /// club, not per request: the quota is a squad fact.
    foreign_slots: ForeignSlotCount,
    /// The buying club's owner funding, 0..1. Ordering only — a rich club
    /// in a mid league hears about a name before its neighbours do, and
    /// that is the whole of what money buys on this path. It never opens a
    /// gate (memory `loan_market_argmax_predictability`: gates read truth,
    /// rankings read belief).
    benefactor: f32,
    /// Where a newcomer would stand in the buyer's main squad.
    ladder: &'a SquadLadder,
    /// The recruitment fit rule every paid path applies, for the
    /// request's position group.
    fit: SquadFitSnapshot,
}

/// Hard-filter classifier for the request-driven matcher: the request's
/// own terms, the squad-fit rule, and the sliding career-pressure gates
/// (country rep, cross-continent, region prestige), returning the
/// specific block reason so skipped global-pool candidates stay
/// explainable in diagnosis.
struct RequestCandidateGates;

impl RequestCandidateGates {
    /// `Ok` carries the role he would be offered — the one his arrival
    /// projection gives him in the buyer's squad.
    fn evaluate(
        candidate: &FreeAgentCandidate,
        buyer: &RequestBuyerContext<'_>,
        request: &TransferRequest,
        group: PlayerFieldPositionGroup,
        is_depth_request: bool,
        zero_fee_slack: u8,
    ) -> Result<BuyerRoleFit, FreeAgentBlockReason> {
        // The request's own terms bind. Career pressure widens what the
        // player will accept (the rep / region / continent gates below);
        // it never lowers what the club asked for — a free "upgrade" who
        // does not improve on the incumbent is how a club ends up with
        // eight goalkeepers.
        if !request.admits(candidate.ability, zero_fee_slack) {
            return Err(FreeAgentBlockReason::BelowMinimumAbility);
        }
        let max_ca = FreeAgentMarketCalculator::max_acceptable_ca(
            buyer.club_score,
            group,
            candidate.career_pressure,
        );
        // Depth fills run the strict band: no star-overreach above the
        // buyer's tier ceiling — same trim the Strict emergency gate
        // applies.
        let max_ca = if is_depth_request {
            max_ca.saturating_sub(5)
        } else {
            max_ca
        };
        if candidate.ability > max_ca {
            return Err(FreeAgentBlockReason::AboveMaximumAbility);
        }
        // No signing lands surplus: the fit rule every paid path applies,
        // then the role his arrival would give him. A side too thin to
        // field takes who it can get.
        let role = if request.youth_team().is_some() {
            if !buyer.youth_place {
                return Err(FreeAgentBlockReason::NoDevelopmentRole);
            }
            BuyerRoleFit::YouthProspect
        } else {
            if !buyer.fit.is_emergency()
                && buyer.fit.surplus_for(
                    request.horizon(),
                    candidate.ability,
                    candidate.potential,
                    0.5,
                )
            {
                return Err(FreeAgentBlockReason::SurplusOnArrival);
            }
            BuyerRoleFit::arriving(buyer.ladder, candidate.ability, candidate.age, group)
                .ok_or(FreeAgentBlockReason::SurplusOnArrival)?
        };
        if !request.supports_development(
            candidate.age,
            candidate.arrival.level,
            candidate.potential,
            candidate.recent_growth,
            role.offers_development_minutes(),
        ) {
            return Err(FreeAgentBlockReason::NoDevelopmentRole);
        }
        // Sliding country-rep gate.
        let rep_drop = FreeAgentMarketCalculator::rep_drop_allowed(
            candidate.career_pressure,
            candidate.age,
            candidate.ability,
        );
        if (buyer.country_reputation as i32 + rep_drop) < candidate.reference_reputation as i32 {
            return Err(FreeAgentBlockReason::CountryReputationGap);
        }
        // Hard cross-continent gate — mirrors the Strict emergency-
        // depth cut-off so the request-driven path can't bypass it.
        if candidate.is_global_pool
            && FreeAgentMarketCalculator::cross_continent_blocked(
                candidate.nationality_continent_id == buyer.continent_id,
                candidate.nationality_region.league_prestige(),
                buyer.region_prestige,
                candidate.career_pressure,
                0.85,
                candidate.reference_reputation,
                buyer.visibility.import_capacity(),
            )
        {
            return Err(FreeAgentBlockReason::CrossContinentPressureTooLow);
        }
        // Sliding region-prestige gate. At pressure 0 this collapses
        // to the legacy 0.20 threshold; at pressure 1.0 it widens to
        // 0.65.
        let region_drop = FreeAgentMarketCalculator::region_drop_allowed(
            candidate.career_pressure,
            candidate.reference_reputation,
        );
        if candidate.is_global_pool
            && candidate.nationality_region.league_prestige() > buyer.region_prestige + region_drop
        {
            return Err(FreeAgentBlockReason::RegionPrestigeGap);
        }
        // Does this market have any reason to be looking at him at all? The
        // three gates above ask whether the move is a plausible STEP; this
        // one asks whether the two sides have ever heard of each other.
        // Widens with time on the market, along the corridors.
        if !buyer.visibility.club_sees(buyer.club_id, candidate, 0) {
            return Err(FreeAgentBlockReason::MarketUnfamiliar);
        }
        // And could he be registered if he signed? The paid paths count
        // their foreigner slots before bidding; this door did not. A named
        // youth place sits outside the senior registration list.
        if request.youth_team().is_none()
            && buyer
                .foreign_slots
                .would_block(candidate.nationality_country_id)
        {
            return Err(FreeAgentBlockReason::NoRegistrationSlot);
        }
        Ok(role)
    }
}

/// Combined-score ordering for the request-driven matcher. Wraps the
/// priority computation and the comparator so the matcher call site
/// reads as two method calls (`priority`, then `sort_by(cmp)`).
struct RequestCandidateOrdering;

impl RequestCandidateOrdering {
    /// Priority score in [0,1] — see
    /// `FreeAgentMarketCalculator::candidate_priority_score`.
    fn priority(
        candidate: &FreeAgentCandidate,
        buyer: &RequestBuyerContext<'_>,
        request: &TransferRequest,
        group: PlayerFieldPositionGroup,
        role: BuyerRoleFit,
    ) -> f32 {
        let min_ca = FreeAgentMarketCalculator::min_acceptable_ca(
            buyer.club_score,
            group,
            candidate.career_pressure,
        );
        let max_ca = FreeAgentMarketCalculator::max_acceptable_ca(
            buyer.club_score,
            group,
            candidate.career_pressure,
        );
        let quality_fit =
            FreeAgentMarketCalculator::quality_fit_score(candidate.ability, min_ca, max_ca);
        let rep_mismatch = candidate.reference_reputation as i32 - buyer.country_reputation as i32;
        let pricing = FreeAgentOfferPricing::compute(
            candidate,
            group,
            role,
            buyer.club_score,
            buyer.league_reputation,
            buyer.negotiator_skill,
            buyer.country_reputation,
        );
        let wage_affordability =
            FreeAgentMarketCalculator::wage_score(pricing.offer_wage, pricing.reservation_wage);
        let base = FreeAgentMarketCalculator::candidate_priority_score(
            quality_fit,
            buyer.visibility.of(candidate.player_id),
            rep_mismatch,
            candidate.career_pressure,
            wage_affordability,
        );
        // Recently-released players get a short ordering bump so clubs
        // notice a fresh name before he fades into the long tail. Pool
        // players only — an in-country expiring contract (days_free 0)
        // isn't a "newly released into the market" signal. Ordering
        // only; it never relaxes the acceptance / realism gates.
        let fresh_release = if candidate.is_global_pool {
            FreeAgentMarketCalculator::recent_release_visibility_boost(candidate.days_free)
        } else {
            0.0
        };
        base * request.age_preference(candidate.age)
            + 0.045 * candidate.experience.recognition()
            + fresh_release
            + RequestCandidateOrdering::owner_money_nudge(buyer, candidate)
    }

    /// Ordering weight for the buying club's owner money, 0..
    /// [`RequestCandidateOrdering::OWNER_MONEY_WEIGHT`].
    ///
    /// The country-grain visibility layer prices a market, and every club in
    /// a league shares it. What it cannot say is that one of those clubs is
    /// funded by an owner and its neighbours are not — so the state-backed
    /// side of a mid league got to a released name in exactly the same
    /// order as the side living on gate receipts. This is the whole of the
    /// per-club money term on this path: it reorders, and reordering is
    /// what being first to the phone actually is.
    ///
    /// Domestic candidates are excluded: owner money is what reaches ACROSS
    /// a market, and a club needs no cheque to hear about a man in its own
    /// league.
    fn owner_money_nudge(buyer: &RequestBuyerContext<'_>, candidate: &FreeAgentCandidate) -> f32 {
        if candidate.nationality_country_id == 0 || !candidate.is_global_pool {
            return 0.0;
        }
        RequestCandidateOrdering::OWNER_MONEY_WEIGHT * buyer.benefactor.clamp(0.0, 1.0)
    }

    /// Small on purpose. The priority score runs 0..1 and this sits an
    /// order of magnitude under the quality-fit term, so a fully funded
    /// club moves up the queue among candidates it already rates and never
    /// past one it does not.
    const OWNER_MONEY_WEIGHT: f32 = 0.03;

    /// Descending on priority; raw quality as the tiebreak so equal-
    /// priority candidates keep the legacy strongest-first order.
    fn cmp(
        a: &(&FreeAgentCandidate, f32, BuyerRoleFit),
        b: &(&FreeAgentCandidate, f32, BuyerRoleFit),
    ) -> Ordering {
        b.1.partial_cmp(&a.1)
            .unwrap_or(Ordering::Equal)
            .then_with(|| {
                let qa = a.0.ability as u16 + a.0.potential as u16;
                let qb = b.0.ability as u16 + b.0.potential as u16;
                qb.cmp(&qa)
            })
    }
}

/// Per-tick collector of skip reasons for global-pool candidates.
/// Keeps the highest-ranked (closest-to-signing) reason per player;
/// drained into the `global_blocked` side-channel so Phase C can stamp
/// `FreeAgentMarketState::last_block` outside the country borrow.
pub(super) struct BlockReasonRecorder {
    commitments: Commitments,
    reasons: FxHashMap<u32, FreeAgentBlockReason>,
    offered: Vec<(u32, u32, RecruitmentExperience)>,
}

impl BlockReasonRecorder {
    pub(super) fn new() -> Self {
        BlockReasonRecorder {
            commitments: Commitments::default(),
            reasons: FxHashMap::default(),
            offered: Vec::new(),
        }
    }

    fn for_country(country: &Country) -> Self {
        Self {
            commitments: Commitments::read(country),
            ..Self::new()
        }
    }

    fn proposal(
        &mut self,
        country: &Country,
        club: &Club,
        date: NaiveDate,
        man: &FreeAgentCandidate,
        terms: EmergencySignedTerms,
        reason: &TransferReason,
        request: Option<u32>,
    ) -> Option<PoolArrival> {
        match self.commitments.check(
            country,
            club,
            date,
            man.arrival,
            terms.for_request(reason),
            &reason.key,
            request,
        ) {
            Ok(place) => Some(place),
            Err(block) => {
                self.record(man.player_id, block);
                None
            }
        }
    }

    pub(super) fn record(&mut self, player_id: u32, reason: FreeAgentBlockReason) {
        self.reasons
            .entry(player_id)
            .and_modify(|existing| {
                if reason.rank() > existing.rank() {
                    *existing = reason;
                }
            })
            .or_insert(reason);
    }

    fn offer(&mut self, club: u32, candidate: &FreeAgentCandidate) {
        self.commitments.contact(club, candidate.player_id);
        self.offered
            .push((club, candidate.player_id, candidate.experience.clone()));
    }

    pub(super) fn drain_into(
        self,
        country: &mut Country,
        visibility: &FreeAgentMarketVisibility,
        date: NaiveDate,
        out: &mut Vec<(u32, FreeAgentBlockReason)>,
    ) {
        out.extend(self.reasons);
        for (club, player, experience) in self.offered {
            if let Some(buyer) = country.clubs.iter_mut().find(|c| c.id == club) {
                buyer.transfer_plan.record_appearance_interest(
                    player,
                    date,
                    InterestStage::Offer,
                    visibility.observation(club, &experience),
                );
            }
        }
    }
}

/// One open-capacity buyer row for the market-clearing pass. Cached
/// per club so the per-candidate buyer scan is field reads, not
/// repeated league / staff lookups. Group head-counts let the soft
/// (opportunistic) tier weigh how badly the club needs the candidate's
/// position before taking a punt on a free body.
struct MarketClearingBuyer {
    index: usize,
    coverage: FxHashMap<u32, u8>,
    club_id: u32,
    club_score: f32,
    league_reputation: u16,
    negotiator_skill: u8,
    gk: u8,
    def: u8,
    mid: u8,
    fwd: u8,
    /// Room left under the league's foreigner quota. The clearing tiers
    /// are the market's backstop, not an exemption from registration.
    foreign_slots: ForeignSlotCount,
    /// Where a newcomer would stand in the main squad.
    ladder: SquadLadder,
    /// The recruitment fit rule, per position group.
    fit: [SquadFitSnapshot; PlayerFieldPositionGroup::COUNT],
}

/// How well the clubs of one country know the market a single clearing
/// candidate comes out of.
///
/// The buyer snapshot already contains the staff's knowledge. Read only
/// the relevant markets here.
struct ClearingMarketKnowledge<'a> {
    visibility: &'a FreeAgentMarketVisibility,
    country: &'a Country,
    map: &'a MarketMap,
    date: NaiveDate,
    nationality_country_id: u32,
    /// The league he last played in, `0` when he never held a modelled
    /// contract.
    last_country_id: u32,
}

impl ClearingMarketKnowledge<'_> {
    /// 0..1 — the better of what this club knows of his passport and of
    /// the league that released him. The maximum rather than a blend, for
    /// the same reason [`ClubMarketKnowledge::knowledge`] takes one: they
    /// are two ways of knowing the same man, not two halves of knowing him.
    fn of(&self, buyer: &MarketClearingBuyer) -> f32 {
        if self.map.is_silent() {
            return 1.0;
        }
        let club = &self.country.clubs[buyer.index];
        let coverage = &buyer.coverage;
        let mut best = 0.0f32;
        for source in [self.nationality_country_id, self.last_country_id] {
            if source == 0 {
                continue;
            }
            let level = coverage.get(&source).copied().unwrap_or(0);
            best = best.max(ClubMarketKnowledge::knowledge(
                self.map,
                self.country.id,
                &club.market_ledger,
                level,
                source,
                self.date,
            ));
        }
        best
    }
}

impl MarketClearingBuyer {
    /// Build the buyer rows for every club in `country` with open
    /// roster room, sorted lowest-tier first — the realistic landing
    /// spot for a long-unemployed journeyman is the small club that can
    /// use a cheap body, not the strongest club that happens to have
    /// space.
    fn rows_for_country(country: &Country, date: NaiveDate) -> Vec<MarketClearingBuyer> {
        let registration = SquadRegistrationLimits::new(country.id, &country.regulations);
        let mut buyers: Vec<MarketClearingBuyer> = country
            .clubs
            .par_iter()
            .enumerate()
            .filter(|(_, club)| !club.teams.teams.is_empty() && ClubView::can_accept_player(club))
            .filter_map(|(index, club)| {
                let main_team = club.first_team()?;
                // overall_score — the unit the tier anchor curves expect.
                let club_score = main_team.reputation.overall_score().clamp(0.0, 1.0);
                let league_reputation = country
                    .club_league(club.id)
                    .map(|league| league.reputation)
                    .unwrap_or(0);
                let negotiator_skill = main_team
                    .staffs
                    .find_negotiator()
                    .map(|s| (s.staff_attributes.mental.man_management as u32 * 5).min(100) as u8)
                    .unwrap_or(50);
                let (mut gk, mut def, mut mid, mut fwd) = (0u8, 0u8, 0u8, 0u8);
                for player in &main_team.players.players {
                    match player.position().position_group() {
                        PlayerFieldPositionGroup::Goalkeeper => gk = gk.saturating_add(1),
                        PlayerFieldPositionGroup::Defender => def = def.saturating_add(1),
                        PlayerFieldPositionGroup::Midfielder => mid = mid.saturating_add(1),
                        PlayerFieldPositionGroup::Forward => fwd = fwd.saturating_add(1),
                    }
                }
                let fit = SquadFitSnapshot::by_group(club, date, registration);
                let mut coverage: FxHashMap<u32, u8> = FxHashMap::default();
                for staff in club.teams.iter().flat_map(|t| t.staffs.iter()) {
                    for known in &staff.staff_attributes.knowledge.known_countries {
                        let slot = coverage.entry(known.country_id).or_insert(0);
                        *slot = (*slot).max(known.level);
                    }
                }
                Some(MarketClearingBuyer {
                    index,
                    coverage,
                    club_id: club.id,
                    club_score,
                    league_reputation,
                    negotiator_skill,
                    gk,
                    def,
                    mid,
                    fwd,
                    foreign_slots: registration.count(club),
                    ladder: main_team.squad_ladder(),
                    fit,
                })
            })
            .collect();
        buyers.sort_by(|a, b| {
            a.club_score
                .partial_cmp(&b.club_score)
                .unwrap_or(Ordering::Equal)
        });
        buyers
    }

    /// The role this club can offer a long-unemployed man: the one his
    /// arrival would give him, never above a squad role — the clearing
    /// pitch is a short, modest deal. `None` when he would land surplus.
    fn clearing_role(&self, candidate: &FreeAgentCandidate) -> Option<BuyerRoleFit> {
        let group = candidate.position_group;
        let fit = self.fit[group.index()];
        if !fit.is_emergency()
            && fit.would_be_surplus(candidate.ability, candidate.potential, candidate.age)
        {
            return None;
        }
        BuyerRoleFit::arriving(&self.ladder, candidate.ability, candidate.age, group)
            .map(|role| role.at_most(BuyerRoleFit::Backup))
    }

    /// Current head-count in `group` for this buyer.
    fn group_count(&self, group: PlayerFieldPositionGroup) -> u8 {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => self.gk,
            PlayerFieldPositionGroup::Defender => self.def,
            PlayerFieldPositionGroup::Midfielder => self.mid,
            PlayerFieldPositionGroup::Forward => self.fwd,
        }
    }

    /// How badly the buyer needs another body in `group`, in [0,1].
    /// Thin groups score high; well-stocked ones score low. Measured
    /// against the group's real minimum viable depth (2 keepers, 7
    /// defenders, 7 midfielders, 4 forwards — the same floors the
    /// squad-needs analysis uses), not absolute head-counts: with the
    /// old 0-3 buckets every outfield group at a normal club read
    /// "fully stocked" (0.15) because real squads carry 7+ per line, so
    /// the largest term of the opportunistic fit score was a constant
    /// and the soft clearing tier could hardly ever fire. Feeds the
    /// opportunistic fit score's depth term.
    fn position_depth_need(&self, group: PlayerFieldPositionGroup) -> f32 {
        let min_viable: i16 = match group {
            PlayerFieldPositionGroup::Goalkeeper => 2,
            PlayerFieldPositionGroup::Defender => 7,
            PlayerFieldPositionGroup::Midfielder => 7,
            PlayerFieldPositionGroup::Forward => 4,
        };
        let have = self.group_count(group) as i16;
        match have - min_viable {
            i16::MIN..=-1 => 1.0, // below the viable floor — a real hole
            0 => 0.6,             // at the bare floor — one injury from a hole
            1 => 0.35,            // floor + 1 — useful cover still welcome
            _ => 0.15,            // genuinely stocked
        }
    }
}

/// Snapshot of the buying side captured *before* we take a mutable borrow
/// on `SimulatorData` to remove the player from the global pool. Holds
/// everything `Player::complete_free_agent_signing` needs to install the
/// contract, seed the signing plan, and push the destination career row.
struct BuyingClubSnapshot {
    to_info: TeamInfo,
    league_reputation: u16,
}

struct SigningClaim {
    reserved: Option<PoolArrival>,
}

struct PoolRegistration {
    terms: Option<PersonalTermsOffer>,
    mandate: Option<SigningMandate>,
    origin_country_id: u32,
}

struct SigningDecision {
    claim: SigningClaim,
    registration: Option<PoolRegistration>,
}

/// The world free-agent pool, as the transfer tick reads and writes it.
///
/// Snapshotting it, resolving a buyer against it and executing a signing
/// out of it are one subject: the pool lives on `SimulatorData`, so every
/// one of them has to reach past the country borrow the rest of the pass
/// works inside.
pub struct GlobalFreeAgentPool;

impl GlobalFreeAgentPool {
    /// Build a snapshot of `sim.free_agents` so per-country handlers can match
    /// these players against club needs. Mutating: each free agent gets
    /// `ensure_free_agent_state` called so the career-pressure score we
    /// surface here is read from the player's own durable state. The
    /// snapshot itself holds no Player reference — the simulator can
    /// continue to mutate the pool while signings are being decided.
    pub(crate) fn snapshot(
        data: &mut SimulatorData,
        date: NaiveDate,
    ) -> Vec<GlobalFreeAgentSummary> {
        let nationality_cache = Self::nationality_cache(data);
        let live_offers = competition::FreeAgentQuote::in_world(data, date);
        data.free_agents
            .par_iter_mut()
            .map(|player| {
                let mut summary = Self::summary_for_player(player, date, &nationality_cache);
                if let Some(offers) = live_offers.get(&player.id) {
                    summary.search = JobSearch::read(player, date, offers);
                    summary.live_offers.clone_from(offers);
                }
                summary
            })
            .collect()
    }

    fn nationality_cache(data: &SimulatorData) -> FxHashMap<u32, (u16, u32, String)> {
        let unique_country_ids: FxHashSet<u32> = data
            .free_agents
            .iter()
            .map(|player| player.country_id)
            .collect();
        unique_country_ids
            .into_par_iter()
            .map(|country_id| {
                let resolved = data
                    .country(country_id)
                    .map(|country| {
                        (
                            country.reputation,
                            country.continent_id,
                            country.code.clone(),
                        )
                    })
                    .or_else(|| {
                        data.country_info.get(&country_id).map(|country| {
                            (
                                country.reputation,
                                country.continent_id,
                                country.code.clone(),
                            )
                        })
                    })
                    .unwrap_or_else(|| {
                        let first_report = UNKNOWN_NATIONALITY_WARNED
                            .lock()
                            .map(|mut seen| seen.insert(country_id))
                            .unwrap_or(true);
                        if first_report {
                            warn!(
                                "free-agent snapshot: unknown nationality country {country_id} — \
                                 affected players are blocked from every buyer until \
                                 retirement resolves them"
                            );
                        } else {
                            debug!("free-agent snapshot: unknown nationality country {country_id}");
                        }
                        (u16::MAX, 1, "gb".to_string())
                    });
                (country_id, resolved)
            })
            .collect()
    }

    fn summary_for_player(
        player: &mut Player,
        date: NaiveDate,
        nationality_cache: &FxHashMap<u32, (u16, u32, String)>,
    ) -> GlobalFreeAgentSummary {
        let (nationality_rep, nationality_continent_id, nationality_country_code) =
            nationality_cache
                .get(&player.country_id)
                .cloned()
                .unwrap_or_else(|| (u16::MAX, 1, "gb".to_string()));
        player.ensure_free_agent_state(date, nationality_rep);
        if nationality_rep == u16::MAX {
            player.on_market_blocked(date, FreeAgentBlockReason::UnknownNationality);
        }

        let career_pressure = player.career_pressure(date);
        let (
            last_salary,
            last_country_reputation,
            last_league_reputation,
            days_free,
            last_country_id,
        ) = Self::market_state_facts(player, date, nationality_rep);
        let reference_reputation = FreeAgentMarketCalculator::decayed_reference_reputation(
            player.reference_reputation(nationality_rep),
            days_free,
        );
        let failed_approach_streak = player
            .free_agent_state()
            .map(|state| state.failed_approach_streak)
            .unwrap_or(0);
        let let_go_by = player
            .free_agent_state()
            .and_then(|state| state.last_club_id)
            .filter(|_| days_free <= FreeAgentCandidate::LET_GO_STANDS_DAYS)
            .unwrap_or(0);

        let arrival = PoolAssessment::read(player, date);
        GlobalFreeAgentSummary {
            approved_destinations: player
                .playing_record
                .approvals
                .iter()
                .filter_map(|row| {
                    let AssociationId::Domestic(id) = row.association else {
                        return None;
                    };
                    player
                        .playing_record
                        .approved(row.club_id, row.association, date)
                        .then_some((id, row.club_id))
                })
                .collect(),
            search: JobSearch::read(player, date, &[]),
            live_offers: Vec::new(),
            experience: RecruitmentExperience::read(player, date),
            arrival,
            level_floor: player.free_agent_floor(date, career_pressure),
            let_go_by,
            player_id: player.id,
            player_name: player.full_name.to_string(),
            ability: arrival.level,
            potential: PotentialEstimator::observable_ceiling(player, date),
            recent_growth: PotentialEstimator::recent_growth(player, date),
            age: player.registration_age(date),
            position_group: player.position().position_group(),
            nationality_country_reputation: nationality_rep,
            nationality_continent_id,
            nationality_region: ScoutingRegion::from_country(
                nationality_continent_id,
                &nationality_country_code,
            ),
            nationality_country_code,
            nationality_country_id: player.country_id,
            career_pressure,
            days_free,
            reference_reputation,
            last_salary,
            last_country_reputation,
            last_league_reputation,
            world_reputation: player.player_attributes.world_reputation,
            current_reputation: player.player_attributes.current_reputation,
            ambition_drive: (player.attributes.ambition / 20.0).clamp(0.0, 1.0),
            professionalism_norm: (player.attributes.professionalism / 20.0).clamp(0.0, 1.0),
            failed_approach_streak,
            history: player
                .free_agent_state()
                .map(|s| SearchHistory::read(s, date))
                .unwrap_or_default(),
            last_country_id,
        }
    }

    fn market_state_facts(
        player: &Player,
        date: NaiveDate,
        nationality_rep: u16,
    ) -> (u32, u16, u16, i64, u32) {
        player
            .free_agent_state()
            .map(|state| {
                (
                    state.last_salary,
                    state.last_country_reputation,
                    state.last_league_reputation,
                    date.signed_duration_since(state.free_since)
                        .num_days()
                        .max(0),
                    state.last_country_id.unwrap_or(player.country_id),
                )
            })
            .unwrap_or((
                0,
                nationality_rep,
                ((nationality_rep as f32) * 0.75) as u16,
                0,
                player.country_id,
            ))
    }

    /// Resolve the buying club's `TeamInfo` and league reputation from a
    /// read-only borrow. Returns `None` if the country/club/main team chain
    /// is incomplete.
    fn buying_club(
        data: &SimulatorData,
        buying_country_id: u32,
        buying_club_id: u32,
    ) -> Option<BuyingClubSnapshot> {
        let country = data.country(buying_country_id)?;
        let club = country.clubs.iter().find(|c| c.id == buying_club_id)?;
        let main_team = club.first_team()?;
        let (league_name, league_slug, league_reputation) = country
            .club_league(buying_club_id)
            .map(|league| (league.name.clone(), league.slug.clone(), league.reputation))
            .unwrap_or_default();
        Some(BuyingClubSnapshot {
            to_info: TeamInfo {
                name: club.name.clone(),
                slug: main_team.slug.clone(),
                reputation: main_team.reputation.world,
                league_name,
                league_slug,
            },
            league_reputation,
        })
    }

    /// Execute a deferred global free-agent signing produced by
    /// `handle_free_agents`. Returns true if the player was placed at the
    /// buying club. The global offer comparison chooses in the player's order of
    /// preference, then this registration consumes the deal and its reservation.
    ///
    /// The "Free Agent" string survives only on the country-level
    /// `CompletedTransfer` log written below, where it is the correct label.
    pub(crate) fn execute_signing(
        data: &mut SimulatorData,
        signing: &GlobalFreeAgentSigning,
        date: NaiveDate,
        offers: &[competition::FreeAgentQuote],
    ) -> bool {
        let Some(claim) = Self::claim(data, signing) else {
            return false;
        };
        let decision = Self::assess_claim(data, signing, date, claim);
        Self::finish_claim(data, signing, date, offers, decision)
    }

    fn claim(data: &mut SimulatorData, signing: &GlobalFreeAgentSigning) -> Option<SigningClaim> {
        let buyer = signing.buying_club_id;
        let country = signing.buying_country_id;
        let id = signing.player_id;
        if let Some(talk) = signing.negotiation_id
            && !TransferExecutor::claim_registration(data, country, buyer, id, talk)
        {
            return None;
        }
        let reserved = data
            .country_mut(country)
            .and_then(|c| c.transfer_market.pool_arrivals.remove(&(buyer, id)));
        Some(SigningClaim { reserved })
    }

    fn assess_claim(
        data: &SimulatorData,
        signing: &GlobalFreeAgentSigning,
        date: NaiveDate,
        claim: SigningClaim,
    ) -> SigningDecision {
        let registration = Self::registration(
            data,
            signing,
            date,
            claim.reserved.is_some() || signing.negotiation_id.is_some(),
            claim.reserved.as_ref().and_then(|r| r.request_id),
        );
        SigningDecision {
            claim,
            registration,
        }
    }

    fn finish_claim(
        data: &mut SimulatorData,
        signing: &GlobalFreeAgentSigning,
        date: NaiveDate,
        offers: &[competition::FreeAgentQuote],
        decision: SigningDecision,
    ) -> bool {
        let buyer = signing.buying_club_id;
        let country = signing.buying_country_id;
        let id = signing.player_id;
        let reserved = decision.claim.reserved;
        let choice = signing.accepted_job(data, date, offers);
        let signed = decision
            .registration
            .is_some_and(|registration| Self::register(data, signing, date, registration));
        #[cfg(feature = "career-census")]
        PoolEvent::Settlement(id, buyer, signed).record();
        if let Some(destination) = data.country_mut(country) {
            if signed && let Some(choice) = choice {
                choice.register(destination, id, date);
            }
            if signed
                && let Some(arrival) = reserved
                && let Some(group) = arrival.fills_group
            {
                TransferPlanSync::mark_fulfilled(destination, buyer, group, arrival.request_id);
            }
            if !signed && let Some(talk_id) = signing.negotiation_id {
                if let Some(talk) = destination.transfer_market.negotiations.get_mut(&talk_id) {
                    talk.reject();
                }
                ApproachPass::on_negotiation_resolved(destination, buyer, id, false);
                if data.free_agents.slot_of(id).is_some()
                    && let Some(destination) = data.country_mut(country)
                {
                    destination
                        .transfer_market
                        .reopen_after_failed_execution(id, 0);
                }
            }
        }
        signed
    }

    fn has_registration_room(
        data: &SimulatorData,
        signing: &GlobalFreeAgentSigning,
        player: &Player,
        date: NaiveDate,
        reserved: bool,
    ) -> bool {
        let passport = player.country_id;
        data.country(signing.buying_country_id)
            .is_some_and(|country| {
                let youth = signing
                    .agreed_terms
                    .as_ref()
                    .and_then(PersonalTermsOffer::agreed_youth_team);
                let Some(buyer) = country
                    .clubs
                    .iter()
                    .find(|c| c.id == signing.buying_club_id)
                else {
                    return false;
                };
                if youth.is_some_and(|id| {
                    ClubView::youth_registration(buyer, id, player.birth_date, date).is_none()
                }) {
                    return false;
                }
                if !reserved {
                    return ClubView::can_reserve_offer_during(
                        country,
                        signing.buying_club_id,
                        signing.player_id,
                        Some(passport),
                        0.0,
                        0,
                        ArrivalTerm {
                            start: date,
                            end: None,
                        },
                        youth,
                    );
                }
                ClubView::can_accept_for(buyer, youth)
                    && (youth.is_some()
                        || !SquadRegistrationLimits::new(country.id, &country.regulations)
                            .count(buyer)
                            .would_block(passport))
            })
    }

    fn registration(
        data: &SimulatorData,
        signing: &GlobalFreeAgentSigning,
        date: NaiveDate,
        reserved: bool,
        request: Option<u32>,
    ) -> Option<PoolRegistration> {
        // Pre-check 1: is the player still in the global pool? Where he came
        // FROM is read now, before the signing clears his market state. A
        // pool signing writes `from_club_id: 0`, so this is the only record
        // the world keeps of which league released him — and the free-agent
        // corridor is a real corridor: a released man signs where he is known.
        let player = data.free_agents.find(signing.player_id)?;
        let origin_country_id = player
            .free_agent_state()
            .and_then(|state| state.last_country_id)
            .unwrap_or(0);

        // Pre-check 2: the buying club can still accept a player.
        if !Self::has_registration_room(data, signing, player, date, reserved) {
            return None;
        }

        // Staged emergency terms (wage, length, role promise) go in with
        // the contract, so the role the club pitched him is the one his
        // plan is formed from.
        let terms = signing.personal_terms();
        if let Some(agreed) = &terms
            && !data
                .country(signing.buying_country_id)
                .is_some_and(|country| {
                    ArrivalProjection::still_offered_from_pool(
                        country,
                        signing.buying_club_id,
                        agreed,
                        date,
                        signing.player_id,
                    )
                })
        {
            return None;
        }
        let candidate = PoolAssessment::read(player, date);
        let mandate = data.country(signing.buying_country_id).and_then(|c| {
            let talk = signing
                .negotiation_id
                .and_then(|id| c.transfer_market.negotiations.get(&id));
            talk.and_then(|n| n.mandate).or_else(|| {
                ArrivalProjection::free_mandate(
                    c,
                    signing.buying_club_id,
                    candidate,
                    &signing.reason.key,
                    request.or_else(|| talk.and_then(|n| n.shortlist_request_id)),
                    date,
                )
            })
        });
        let mandate = match (mandate, data.country(signing.buying_country_id)) {
            (Some(proposed), Some(country)) if terms.is_some() => {
                let mut offer = TransferOffer::new(
                    CurrencyValue::new(0.0, Currency::Usd),
                    signing.buying_club_id,
                    date,
                );
                offer.personal_terms = terms.clone();
                Some(ArrivalProjection::project_prospect(
                    country, candidate, &offer, proposed, date,
                )?)
            }
            (other, _) => other,
        };
        Some(PoolRegistration {
            terms,
            mandate,
            origin_country_id,
        })
    }

    fn register(
        data: &mut SimulatorData,
        signing: &GlobalFreeAgentSigning,
        date: NaiveDate,
        registration: PoolRegistration,
    ) -> bool {
        // Earlier registrations swap-remove from the pool. A read-only
        // decision must never carry a player slot across that boundary.
        let Some(player_idx) = data.free_agents.slot_of(signing.player_id) else {
            return false;
        };
        let player = &data.free_agents[player_idx];
        let origin = player
            .free_agent_state()
            .and_then(|state| state.last_country_id);
        if !player.cleared_to_register(
            origin,
            signing.buying_country_id,
            signing.buying_club_id,
            date,
        ) {
            return false;
        }
        let PoolRegistration {
            terms,
            mandate,
            origin_country_id,
        } = registration;
        let _scope = SimulationProfiler::stage_scope("Register free agents", 4);
        if !Self::complete_signing(
            data,
            player_idx,
            signing.buying_country_id,
            signing.buying_club_id,
            terms.as_ref(),
            mandate,
            date,
        ) {
            return false;
        }

        // Country-level market log (separate from the player's career history
        // populated by `complete_free_agent_signing`).
        if let Some(buying_country) = data.country_mut(signing.buying_country_id) {
            let buying_club_name = buying_country
                .clubs
                .iter()
                .find(|c| c.id == signing.buying_club_id)
                .map(|c| c.name.clone())
                .unwrap_or_default();
            buying_country.transfer_market.transfer_history.push(
                CompletedTransfer::new(
                    signing.player_id,
                    signing.player_name.clone(),
                    0,
                    0,
                    "Free Agent".to_string(),
                    signing.buying_club_id,
                    buying_club_name,
                    date,
                    CurrencyValue::new(0.0, Currency::Usd),
                    TransferType::Free,
                )
                .with_reason(signing.reason.clone())
                .with_origin_country(origin_country_id),
            );
        }

        true
    }

    /// As with a permanent move from a club, the editor grants international
    /// clearance for this signing. Contract rules still apply at completion.
    pub fn editor_signing(
        data: &mut SimulatorData,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) -> bool {
        let Some(player_idx) = data.free_agents.slot_of(transfer.player_id) else {
            return false;
        };
        let signed = Self::complete_signing(
            data,
            player_idx,
            transfer.buying_country_id,
            transfer.buying_club_id,
            transfer.personal_terms.as_ref(),
            transfer.mandate,
            date,
        );
        if signed {
            ApproachPass::cleanup_player_transfer_interest(data, transfer.player_id);
        }
        signed
    }

    fn signing_rules(
        data: &SimulatorData,
        slot: usize,
        country: u32,
        terms: Option<&PersonalTermsOffer>,
        day: NaiveDate,
    ) -> Option<EmploymentRules> {
        let rules = EmploymentRules::for_code(&data.country(country)?.code);
        let player = &data.free_agents[slot];
        let years = terms.and_then(|t| t.contract_years).unwrap_or(3);
        rules
            .permits(player.registration_age(day), years)
            .then_some(rules)
    }

    fn register_free_signing(
        club: &mut Club,
        player: Player,
        terms: Option<&PersonalTermsOffer>,
        date: NaiveDate,
    ) {
        let agent = terms.and_then(|t| t.agent_fee).unwrap_or(0);
        club.finance.adjust_cash(-f64::from(agent));
        club.finance.development.acquire(
            player.id,
            date,
            player.mandate().copied(),
            Some(0),
            i64::from(agent),
        );
        TransferExecution::register_signing(club, player, terms, date);
    }

    /// Take a player out of the global pool and sign him into the buying
    /// club, whoever decided he goes there.
    ///
    /// The signing flows through `Player::complete_free_agent_signing` — the
    /// no-source-club mirror of `complete_transfer`. Career history goes
    /// through `record_free_agent_signing`, which only pushes the destination
    /// row, so games the player accumulated at their previous club stay
    /// attributed to that club rather than to a synthetic "Free Agent" entry.
    fn complete_signing(
        data: &mut SimulatorData,
        player_idx: usize,
        buying_country_id: u32,
        buying_club_id: u32,
        terms: Option<&PersonalTermsOffer>,
        mandate: Option<SigningMandate>,
        date: NaiveDate,
    ) -> bool {
        // Capture the destination snapshot while we hold the read borrow;
        // we'll need it after we mutate the pool.
        let Some(snapshot) =
            GlobalFreeAgentPool::buying_club(data, buying_country_id, buying_club_id)
        else {
            return false;
        };

        let Some(rules) = Self::signing_rules(data, player_idx, buying_country_id, terms, date)
        else {
            return false;
        };
        let mut player = data.free_agents.swap_remove(player_idx);
        player.playing_record.employment = rules;
        let player_id = player.id;
        let origin_country_id = player
            .free_agent_state()
            .and_then(|state| state.last_country_id)
            .unwrap_or(0);

        player.register_free_signing(
            &snapshot.to_info,
            date,
            buying_club_id,
            snapshot.league_reputation,
            terms,
            mandate,
        );

        player.record_registration(buying_club_id, buying_country_id, date);

        // Now place the player at the buying club. Re-borrow mutably; the
        // snapshot above guarantees the country/club lookup will succeed,
        // but we still bail safely if they don't (and restore the player to
        // the pool).
        let buying_country = match data.country_mut(buying_country_id) {
            Some(c) => c,
            None => {
                data.free_agents.push(player);
                return false;
            }
        };

        let buying_club_idx = match buying_country
            .clubs
            .iter()
            .position(|c| c.id == buying_club_id)
        {
            Some(i) => i,
            None => {
                let _ = buying_country;
                data.free_agents.push(player);
                return false;
            }
        };

        // Reception ingredients — captured before `player` moves into the
        // roster and before the club goes mutably borrowed.
        let arrival_country_id = player.country_id;
        let club_country_id = buying_country.id;
        let club_country_code = buying_country.code.clone();
        let arrival_threat = ArrivalThreatProfile::from_player(&player, date);

        // Main team by TYPE — `teams[0]` is not guaranteed to be the Main
        // squad, and the contract/history identity above was already keyed
        // to it. The historical first-team insert rostered
        // pool signings on whatever squad happened to sit first.
        // Through the coach-aware door, not the bare one: a free signing is
        // a man walking into a dressing room like any other, and the manager
        // is entitled to have an opinion about him — including the opinion
        // he already formed somewhere else.
        Self::register_free_signing(
            &mut buying_country.clubs[buying_club_idx],
            player,
            terms,
            date,
        );

        // A pool signing is business in a market, exactly like a paid one: the
        // four paid executors write the ledger and this door did not, so a club
        // that signed three released Colombians learned nothing about Colombia
        // and its knowledge of the market never moved.
        MarketLedgerUpdate::on_signing(
            &mut buying_country.clubs[buying_club_idx],
            club_country_id,
            origin_country_id,
            arrival_country_id,
            date,
        );

        // A pool signing walks into a dressing room like any other arrival —
        // this path used to install him with no compatriot / competition /
        // investment reaction at all.
        SquadReactionPass::arrival_reception(
            &mut buying_country.clubs[buying_club_idx],
            player_id,
            arrival_country_id,
            club_country_id,
            &club_country_code,
            &arrival_threat,
            0.0,
            date,
        );

        DevelopmentLoanPathway::stage_after_purchase(
            buying_country,
            buying_club_id,
            player_id,
            terms,
            date,
        );
        SimulationProfiler::stage("Free agent interest", 5, || {
            ApproachPass::clear_player_interest(buying_country, player_id)
        });

        // Stale interest in OTHER countries — monitoring or shortlist rows
        // that survived the local clear — is swept by the caller. That sweep
        // walks the whole world and costs the same whether it strips one
        // player or a hundred, so firing it per signing made the drain
        // O(signings x world); the caller batches every id it just placed and
        // sweeps once, before it initiates any foreign negotiation.

        // Monthly diagnostics flow counter — a player just left the global
        // pool for a club, which a later point-in-time scan can't recover.
        data.free_agent_flow.signed_from_global_pool = data
            .free_agent_flow
            .signed_from_global_pool
            .saturating_add(1);

        debug!(
            "Free agent signing (global pool): player {} → club {} in country {}",
            player_id, buying_club_id, buying_country_id
        );

        true
    }
}

#[cfg(test)]
mod tests;
