//! Market-exposure scoring for *available* players — the signed-side
//! analogue of the free-agent career-pressure model.
//!
//! The transfer pipeline already surfaces listed / requested / unhappy
//! players to plausible buyers (the "listed-star sweep" in
//! [`super::recommendations`]). What it lacked was a way to reason about
//! *how strongly* the market should be discovering a given available
//! player, *how stale* his availability has become, and *why* the market
//! has not bitten. This module supplies that, as pure, deterministic
//! scoring over observable signals so it is trivially unit-testable and
//! never reaches into the simulator world.
//!
//! Two outputs feed the pipeline:
//!   * `circulation_boost` lifts a stale, untouched player up the
//!     listed-sweep ranking so he doesn't vanish behind newer candidates.
//!   * [`MarketDiscoveryDiagnosis`] reduces the per-buyer rejection
//!     reasons into a single [`AvailabilityBlockReason`] so a quality
//!     player with no interest accumulates a coherent explanation.
//!
//! Everything here is a method on a struct (no free functions) and every
//! type is reached through a `use` at the file header (no inline paths),
//! per project convention.

use crate::club::player::transfer::AvailabilityBlockReason;
use crate::transfers::gate::TransferPlausibilityReason;
use crate::transfers::pipeline::advice::ListedRejectReason;

/// Qualitative band of an available player's position on the staleness
/// curve. Maps `days_available` onto the same kind of coarse stages the
/// free-agent [`crate::club::player::transfer::MarketStage`] uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExposureStage {
    /// Just became available — give the market a fair look before reacting.
    Fresh,
    /// Establishing — some weeks in, the market has had a first pass.
    Building,
    /// Stale — months on the market with little to show; circulate wider.
    Stale,
    /// Stranded — a very long sit; maximum circulation.
    Stranded,
}

impl ExposureStage {
    pub(crate) fn from_days(days: i64) -> Self {
        match days {
            d if d < 21 => ExposureStage::Fresh,
            d if d < 60 => ExposureStage::Building,
            d if d < 150 => ExposureStage::Stale,
            _ => ExposureStage::Stranded,
        }
    }
}

/// Observable signals describing a signed, available player and the
/// market context around him. Built by the pipeline from snapshots; kept
/// free of any `Player` borrow so [`AvailabilityExposure::compute`] stays
/// pure.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AvailabilitySignals {
    /// Days since the player first became available in the current sit.
    pub days_available: i64,
    pub is_listed: bool,
    pub is_transfer_requested: bool,
    pub is_unhappy: bool,
    pub is_loan_listed: bool,
    pub current_ability: u8,
    pub estimated_potential: u8,
    pub age: u8,
    #[allow(dead_code)]
    pub estimated_value: f64,
    /// Asking price ÷ estimated value. > 1.0 = the seller is holding out
    /// for a premium; < 1.0 = already discounted.
    pub asking_to_value_ratio: f32,
    #[allow(dead_code)]
    pub current_salary: u32,
    #[allow(dead_code)]
    pub world_reputation: i16,
    /// Player ambition, 0..1 — pushes toward wanting a move.
    pub ambition: f32,
    /// Months left on contract; <= 6 reads as a bargain pickup.
    pub contract_months_remaining: i16,
    /// Seller is carrying a negative balance — distress-sale pressure.
    pub seller_in_debt: bool,
    /// Seller has a positional surplus at the player's group.
    pub squad_surplus: bool,
    /// A genuinely capable player who is barely playing — the market
    /// should want him even if his own club is ambivalent.
    pub low_usage_despite_ability: bool,
    /// Concrete approaches in the last 30 days (monitoring / shortlist /
    /// negotiation across all clubs).
    pub recent_interest_count: u8,
    /// Consecutive circulation scans that found no taker.
    pub failed_scans: u16,
}

/// The exposure verdict — a discoverability score, the staleness stage and
/// the circulation lift the pipeline reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AvailabilityExposure {
    /// 0..100 — how strongly the market should be discovering this player.
    /// Diagnostic / ranking signal; not a gate.
    pub score: f32,
    pub stage: ExposureStage,
    /// Additive bonus folded into the listed-sweep soft score so stale,
    /// untouched players don't fall behind a churn of newer candidates.
    pub circulation_boost: f32,
}

impl AvailabilityExposure {
    /// Score the market exposure of an available player. Pure and
    /// deterministic — same signals, same verdict.
    pub(crate) fn compute(s: &AvailabilitySignals) -> AvailabilityExposure {
        let stage = ExposureStage::from_days(s.days_available);

        // ── Discoverability score (0..~100) ──
        let mut score = 0.0_f32;
        // Quality draws market attention.
        score += (s.current_ability as f32 / 200.0) * 35.0;
        // Youth upside.
        if s.age <= 23 && s.estimated_potential > s.current_ability {
            score += ((s.estimated_potential - s.current_ability) as f32).clamp(0.0, 20.0) * 0.5;
        }
        // Status urgency — a player pushing to leave is more on the market
        // than one merely loan-listed.
        score += if s.is_transfer_requested {
            12.0
        } else if s.is_listed {
            9.0
        } else if s.is_unhappy {
            7.0
        } else if s.is_loan_listed {
            5.0
        } else {
            0.0
        };
        // Staleness raises the urgency to find SOME outcome (capped ~1yr).
        let staleness = (s.days_available as f32 / 30.0).clamp(0.0, 12.0);
        score += staleness * 1.6;
        score += (s.failed_scans as f32).clamp(0.0, 12.0) * 0.8;
        // A capable player who isn't playing should move.
        if s.low_usage_despite_ability {
            score += 8.0;
        }
        // Seller-side pressure.
        if s.seller_in_debt {
            score += 4.0;
        }
        if s.squad_surplus {
            score += 4.0;
        }
        // Ambition pushes toward a move.
        score += s.ambition.clamp(0.0, 1.0) * 5.0;
        // Bargain signals lift discoverability.
        if s.contract_months_remaining > 0 && s.contract_months_remaining <= 6 {
            score += 5.0;
        }
        if s.asking_to_value_ratio < 0.95 {
            score += 3.0;
        }
        // Already being pursued — less need for the market to "discover" him.
        score -= (s.recent_interest_count as f32).clamp(0.0, 6.0) * 2.5;
        let score = score.clamp(0.0, 100.0);

        // ── Circulation boost for the listed-sweep soft score ──
        let stage_boost = match stage {
            ExposureStage::Fresh => 0.0,
            ExposureStage::Building => 2.0,
            ExposureStage::Stale => 5.0,
            ExposureStage::Stranded => 8.0,
        };
        // An untouched player gains extra lift the longer the silence runs.
        let no_interest_boost = if s.recent_interest_count == 0 {
            (s.failed_scans as f32).clamp(0.0, 6.0) * 0.6
        } else {
            0.0
        };
        let circulation_boost = (stage_boost + no_interest_boost).clamp(0.0, 12.0);

        AvailabilityExposure {
            score,
            stage,
            circulation_boost,
        }
    }
}

/// Reduces per-buyer listed-target rejections into a single, durable
/// [`AvailabilityBlockReason`]. Stateless namespace (no free functions).
pub(crate) struct MarketDiscoveryDiagnosis;

impl MarketDiscoveryDiagnosis {
    /// Map one per-buyer listed-target rejection into the player-centric
    /// block-reason taxonomy.
    pub(crate) fn from_listed_reject(reason: ListedRejectReason) -> AvailabilityBlockReason {
        match reason {
            // The player carries no availability flag from this buyer's
            // point of view — too early / not really on the market.
            ListedRejectReason::NotListed => AvailabilityBlockReason::TooEarly,
            ListedRejectReason::OutOfTierWindow => AvailabilityBlockReason::ReputationTooHigh,
            ListedRejectReason::NoSquadNeed => AvailabilityBlockReason::NoAffordableSquadNeed,
            ListedRejectReason::NotAnUpgrade => AvailabilityBlockReason::NoAffordableSquadNeed,
            // The buyer's own surplus projection said the player would be
            // excess on arrival — from the market's viewpoint that is the
            // same story as "no squad need at this club".
            ListedRejectReason::WouldBeSurplus => AvailabilityBlockReason::NoAffordableSquadNeed,
            // The buyer is out of foreigner slots. From the market's point
            // of view that is the same story: this club has no room for him.
            ListedRejectReason::WouldBeUnregistrable => {
                AvailabilityBlockReason::NoAffordableSquadNeed
            }
        }
    }

    /// Map a plausibility hard-reject (the realism wall a club hit on an
    /// otherwise affordable, in-tier target) into the block-reason
    /// taxonomy. Covers the country/region and step-down cases the
    /// affordability-only `from_listed_reject` can't express.
    pub(crate) fn from_plausibility(reason: TransferPlausibilityReason) -> AvailabilityBlockReason {
        match reason {
            TransferPlausibilityReason::CountryPairBlocked => {
                AvailabilityBlockReason::CountryRegionBlocked
            }
            TransferPlausibilityReason::DomesticStepDownForPrimeStarter
            | TransferPlausibilityReason::ImportantPlayerAtMuchStrongerClub
            | TransferPlausibilityReason::LoanNotCredible
            | TransferPlausibilityReason::BelowHisLevel
            // Refusing the manager is refusing the move, and from the
            // market's side it looks the same: he would not come.
            | TransferPlausibilityReason::RefusesToWorkForThatManager => {
                AvailabilityBlockReason::PlayerWontStepDown
            }
            TransferPlausibilityReason::UnaffordableWages => AvailabilityBlockReason::WageTooHigh,
            // The loan is free and he is still beyond them — the closest
            // thing the taxonomy has is the price wall, because that is
            // what it is: the asset costs more than this club's year.
            TransferPlausibilityReason::LoanBeyondBorrowerMeans => {
                AvailabilityBlockReason::AskingPriceTooHigh
            }
            TransferPlausibilityReason::UnaffordableFee => {
                AvailabilityBlockReason::AskingPriceTooHigh
            }
            TransferPlausibilityReason::PlayingOnLoan
            |TransferPlausibilityReason::ProtectedByOwner
            |TransferPlausibilityReason::ExistingCommitment
            |TransferPlausibilityReason::FutureEnquiry => AvailabilityBlockReason::TooEarly,
            TransferPlausibilityReason::RegistrationUnavailable
            |TransferPlausibilityReason::OwnRegistration
            |TransferPlausibilityReason::MissingSeller
            |TransferPlausibilityReason::RightsExpire => AvailabilityBlockReason::NoPlausibleBuyer,
            TransferPlausibilityReason::NoSportingUpside => {
                AvailabilityBlockReason::NoAffordableSquadNeed
            }
            // Nobody at this club works the market he plays in. From the
            // seller's side that is indistinguishable from no plausible
            // buyer, which is what it is.
            TransferPlausibilityReason::MarketOutsideBuyersReach => {
                AvailabilityBlockReason::NoPlausibleBuyer
            }
        }
    }

    /// Reduce a tally of per-buyer block reasons into the single dominant
    /// explanation. Picks the most frequent wall the market hit, breaking
    /// ties toward the closer-to-a-deal funnel stage (higher `rank`).
    /// `NoPlausibleBuyer` when no buyer was even in tier.
    pub(crate) fn dominant(rejects: &[AvailabilityBlockReason]) -> AvailabilityBlockReason {
        if rejects.is_empty() {
            return AvailabilityBlockReason::NoPlausibleBuyer;
        }
        let mut seen: Vec<AvailabilityBlockReason> = Vec::new();
        for r in rejects {
            if !seen.contains(r) {
                seen.push(*r);
            }
        }
        let mut best: Option<(AvailabilityBlockReason, usize)> = None;
        for cand in seen {
            let count = rejects.iter().filter(|r| **r == cand).count();
            let better = match best {
                None => true,
                Some((b, bc)) => count > bc || (count == bc && cand.rank() > b.rank()),
            };
            if better {
                best = Some((cand, count));
            }
        }
        best.map(|(r, _)| r)
            .unwrap_or(AvailabilityBlockReason::NoPlausibleBuyer)
    }
}

/// Observable signals for a (soon-)free player the opportunistic scout
/// evaluates. Covers both the genuine pool free agent (career pressure
/// above zero) and the domestic player whose contract is running down
/// (career pressure zero, `contract_months_remaining` small).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FreeAgentRecommendationSignals {
    pub current_ability: u8,
    pub estimated_potential: u8,
    pub age: u8,
    /// Months left on contract; 0 = already a free agent.
    pub contract_months_remaining: u32,
    /// Career-pressure score 0..1 — 0 for a still-contracted player.
    pub career_pressure: f32,
}

/// Buyer-side context for the opportunistic free-agent decision.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FreeAgentBuyerContext {
    pub buyer_avg_ability: u8,
    /// Club has roster room (below its registration / squad-size cap).
    pub buyer_squad_room: bool,
    /// Annual wage budget minus committed wages — a token positive value
    /// is enough to fund a depth/free signing.
    pub buyer_wage_headroom: i64,
    /// The player's position group is thin at this club (below depth).
    pub group_below_depth: bool,
}

/// Pure decision: should a plausible club file an opportunistic
/// free-agent / soon-free recommendation for this player? The wiring
/// pass supplies the buyer context and owns caps / dedup / plausibility.
/// This keeps the "natural discovery" judgement in one tested place
/// rather than as inline conditions scattered through the recommender.
pub(crate) struct OpportunisticFreeAgentScout;

impl OpportunisticFreeAgentScout {
    pub(crate) fn should_recommend(
        fa: &FreeAgentRecommendationSignals,
        buyer: &FreeAgentBuyerContext,
    ) -> bool {
        // Need somewhere to register him and something to pay him.
        if !buyer.buyer_squad_room || buyer.buyer_wage_headroom <= 0 {
            return false;
        }
        // Usefulness: depth-relevant for this club, a genuine prospect, or
        // plugging a thin group. A clearly sub-standard player is left to
        // sit (low-quality free agents may remain unsigned — by design).
        let depth_relevant = fa.current_ability + 12 >= buyer.buyer_avg_ability;
        let prospect = fa.age <= 21 && fa.estimated_potential >= buyer.buyer_avg_ability;
        let fills_gap =
            buyer.group_below_depth && fa.current_ability + 18 >= buyer.buyer_avg_ability;
        if !(depth_relevant || prospect || fills_gap) {
            return false;
        }
        // Reputation discipline without hardcoded tiers: a player well
        // above the club's level won't drop in on a free unless he's been
        // unemployed long enough to be flexible (rising career pressure).
        let well_above = fa.current_ability > buyer.buyer_avg_ability + 25;
        if well_above && fa.career_pressure < 0.5 {
            return false;
        }
        // Soon-free or already-free only — a player years from the end of
        // his deal isn't a free-agent target.
        fa.contract_months_remaining == 0 || fa.contract_months_remaining <= 6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Baseline signals for a mid-quality, just-listed player. Tests tweak
    /// individual axes off this. Wrapped in a unit struct (no free fns).
    struct ExposureFixtures;

    impl ExposureFixtures {
        fn fresh_listed() -> AvailabilitySignals {
            AvailabilitySignals {
                days_available: 5,
                is_listed: true,
                is_transfer_requested: false,
                is_unhappy: false,
                is_loan_listed: false,
                current_ability: 120,
                estimated_potential: 125,
                age: 27,
                estimated_value: 5_000_000.0,
                asking_to_value_ratio: 1.0,
                current_salary: 400_000,
                world_reputation: 4000,
                ambition: 0.5,
                contract_months_remaining: 30,
                seller_in_debt: false,
                squad_surplus: false,
                low_usage_despite_ability: false,
                recent_interest_count: 0,
                failed_scans: 0,
            }
        }
    }

    #[test]
    fn stage_thresholds() {
        assert_eq!(ExposureStage::from_days(0), ExposureStage::Fresh);
        assert_eq!(ExposureStage::from_days(20), ExposureStage::Fresh);
        assert_eq!(ExposureStage::from_days(21), ExposureStage::Building);
        assert_eq!(ExposureStage::from_days(59), ExposureStage::Building);
        assert_eq!(ExposureStage::from_days(60), ExposureStage::Stale);
        assert_eq!(ExposureStage::from_days(149), ExposureStage::Stale);
        assert_eq!(ExposureStage::from_days(150), ExposureStage::Stranded);
    }

    #[test]
    fn circulation_boost_grows_with_staleness() {
        // A stale, requested player gets wider circulation over time —
        // the spec's "stale requested player gets wider circulation".
        let mut fresh = ExposureFixtures::fresh_listed();
        fresh.is_transfer_requested = true;
        fresh.is_listed = false;

        let mut stale = fresh;
        stale.days_available = 100;
        stale.failed_scans = 6;

        let mut stranded = fresh;
        stranded.days_available = 300;
        stranded.failed_scans = 10;

        let fb = AvailabilityExposure::compute(&fresh).circulation_boost;
        let sb = AvailabilityExposure::compute(&stale).circulation_boost;
        let xb = AvailabilityExposure::compute(&stranded).circulation_boost;
        assert!(fb < sb, "stale must out-circulate fresh: {fb} !< {sb}");
        assert!(sb < xb, "stranded must out-circulate stale: {sb} !< {xb}");
    }

    #[test]
    fn recent_interest_suppresses_exposure() {
        // A player several clubs are already chasing needs less "market
        // discovery" help than an identical, untouched one.
        let untouched = ExposureFixtures::fresh_listed();
        let mut pursued = untouched;
        pursued.recent_interest_count = 4;
        assert!(
            AvailabilityExposure::compute(&pursued).score
                < AvailabilityExposure::compute(&untouched).score
        );
    }

    #[test]
    fn quality_and_idle_quality_raise_score() {
        let base = ExposureFixtures::fresh_listed();
        let mut idle_star = base;
        idle_star.current_ability = 150;
        idle_star.low_usage_despite_ability = true;
        assert!(
            AvailabilityExposure::compute(&idle_star).score
                > AvailabilityExposure::compute(&base).score
        );
    }

    #[test]
    fn diagnosis_maps_reject_reasons() {
        assert_eq!(
            MarketDiscoveryDiagnosis::from_listed_reject(ListedRejectReason::NoSquadNeed),
            AvailabilityBlockReason::NoAffordableSquadNeed
        );
    }

    #[test]
    fn dominant_picks_most_frequent_then_higher_rank() {
        // Empty tally → no plausible buyer at all.
        assert_eq!(
            MarketDiscoveryDiagnosis::dominant(&[]),
            AvailabilityBlockReason::NoPlausibleBuyer
        );
        // Most frequent wins.
        let tally = [
            AvailabilityBlockReason::AskingPriceTooHigh,
            AvailabilityBlockReason::AskingPriceTooHigh,
            AvailabilityBlockReason::WageTooHigh,
        ];
        assert_eq!(
            MarketDiscoveryDiagnosis::dominant(&tally),
            AvailabilityBlockReason::AskingPriceTooHigh
        );
        // Tie broken toward the closer-to-a-deal funnel stage (higher rank):
        // WageTooHigh (rank 6) beats ReputationTooHigh (rank 3).
        let tied = [
            AvailabilityBlockReason::ReputationTooHigh,
            AvailabilityBlockReason::WageTooHigh,
        ];
        assert_eq!(
            MarketDiscoveryDiagnosis::dominant(&tied),
            AvailabilityBlockReason::WageTooHigh
        );
    }

    #[test]
    fn opportunistic_scout_recommends_useful_affordable_free_agent() {
        // A useful, affordable soon-free player at a club with room — the
        // spec's "useful free agent without a request becomes a rec".
        let fa = FreeAgentRecommendationSignals {
            current_ability: 95,
            estimated_potential: 100,
            age: 27,
            contract_months_remaining: 4,
            career_pressure: 0.0,
        };
        let buyer = FreeAgentBuyerContext {
            buyer_avg_ability: 96,
            buyer_squad_room: true,
            buyer_wage_headroom: 500_000,
            group_below_depth: true,
        };
        assert!(OpportunisticFreeAgentScout::should_recommend(&fa, &buyer));
    }

    #[test]
    fn opportunistic_scout_skips_low_quality_free_agent() {
        // A clearly sub-standard free agent is left unsigned (low-quality
        // free agents may remain unsigned — by design).
        let fa = FreeAgentRecommendationSignals {
            current_ability: 55,
            estimated_potential: 58,
            age: 30,
            contract_months_remaining: 0,
            career_pressure: 0.4,
        };
        let buyer = FreeAgentBuyerContext {
            buyer_avg_ability: 100,
            buyer_squad_room: true,
            buyer_wage_headroom: 1_000_000,
            group_below_depth: false,
        };
        assert!(!OpportunisticFreeAgentScout::should_recommend(&fa, &buyer));
    }

    #[test]
    fn opportunistic_scout_skips_when_no_room_or_no_wage() {
        let fa = FreeAgentRecommendationSignals {
            current_ability: 100,
            estimated_potential: 105,
            age: 26,
            contract_months_remaining: 0,
            career_pressure: 0.5,
        };
        let no_room = FreeAgentBuyerContext {
            buyer_avg_ability: 100,
            buyer_squad_room: false,
            buyer_wage_headroom: 1_000_000,
            group_below_depth: true,
        };
        let no_wage = FreeAgentBuyerContext {
            buyer_avg_ability: 100,
            buyer_squad_room: true,
            buyer_wage_headroom: -1,
            group_below_depth: true,
        };
        assert!(!OpportunisticFreeAgentScout::should_recommend(
            &fa, &no_room
        ));
        assert!(!OpportunisticFreeAgentScout::should_recommend(
            &fa, &no_wage
        ));
    }

    #[test]
    fn opportunistic_scout_blocks_star_drop_without_pressure() {
        // A player well above the club's level won't drop in on a free
        // unless he's been unemployed long enough to be flexible.
        let star = FreeAgentRecommendationSignals {
            current_ability: 140,
            estimated_potential: 145,
            age: 29,
            contract_months_remaining: 0,
            career_pressure: 0.2,
        };
        let small_club = FreeAgentBuyerContext {
            buyer_avg_ability: 100,
            buyer_squad_room: true,
            buyer_wage_headroom: 5_000_000,
            group_below_depth: true,
        };
        assert!(!OpportunisticFreeAgentScout::should_recommend(
            &star,
            &small_club
        ));
        // Same player after a long unemployment (high pressure) becomes a
        // plausible, flexible target.
        let mut desperate = star;
        desperate.career_pressure = 0.7;
        assert!(OpportunisticFreeAgentScout::should_recommend(
            &desperate,
            &small_club
        ));
    }
}
