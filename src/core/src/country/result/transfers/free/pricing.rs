//! Decision math for the free-agent decay model. Pure functions —
//! `Player` and `TransferConfig` already own the *state*; this module
//! owns the *formulas* that turn state + buyer context into gates,
//! wage demands, and acceptance scores.
//!
//! Bundled on a unit struct (`FreeAgentMarketCalculator`) so callers
//! see one namespace rather than free `fn`s scattered through the
//! transfer module — the project convention is "no global helpers".

use super::{EmergencySignedTerms, FreeAgentCandidate};
use crate::club::player::calculators::WageCalculator;
use crate::club::player::transfer::MarketStage;
use crate::club::team::SquadLadder;
use crate::transfers::squad::bands::TierBands;
use crate::{PlayerFieldPositionGroup, PlayerSquadStatus};

/// The role the buyer is signing the player for. Drives wage asks,
/// role-fit scoring, acceptance and any role promise — so it is read off
/// where he would actually stand in the buyer's squad, never off the
/// league baseline alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuyerRoleFit {
    KeyPlayer,
    Starter,
    Rotation,
    Backup,
    YouthProspect,
    Emergency,
}

impl BuyerRoleFit {
    pub(super) fn offers_development_minutes(self) -> bool {
        matches!(
            self,
            Self::Rotation | Self::Starter | Self::KeyPlayer | Self::YouthProspect
        )
    }

    /// The role a club can honestly offer a man arriving at `status`.
    /// `None` when he would arrive surplus — there is no role to offer.
    /// A backup below the club's first-team level is the stop-gap
    /// `Emergency` fit, which the wage chain prices lower.
    pub fn for_arrival(status: &PlayerSquadStatus, below_rotation_band: bool) -> Option<Self> {
        match status {
            PlayerSquadStatus::KeyPlayer => Some(BuyerRoleFit::KeyPlayer),
            PlayerSquadStatus::FirstTeamRegular => Some(BuyerRoleFit::Starter),
            PlayerSquadStatus::FirstTeamSquadRotation => Some(BuyerRoleFit::Rotation),
            PlayerSquadStatus::NotNeeded => None,
            _ if below_rotation_band => Some(BuyerRoleFit::Emergency),
            _ => Some(BuyerRoleFit::Backup),
        }
    }

    /// The role `ladder`'s club would offer a candidate of this ability,
    /// age and group.
    pub fn arriving(
        ladder: &SquadLadder,
        ability: u8,
        age: u8,
        group: PlayerFieldPositionGroup,
    ) -> Option<Self> {
        let status = ladder.arrival_status(ability, age, group);
        Self::for_arrival(
            &status,
            ladder.level().is_below_rotation_band(ability, group),
        )
    }

    /// The status a signing in this role is promised. Backup and below
    /// carry no promise: the player took the modest role on its merits.
    pub fn promised_status(self) -> Option<PlayerSquadStatus> {
        match self {
            BuyerRoleFit::KeyPlayer => Some(PlayerSquadStatus::KeyPlayer),
            BuyerRoleFit::Starter => Some(PlayerSquadStatus::FirstTeamRegular),
            BuyerRoleFit::Rotation => Some(PlayerSquadStatus::FirstTeamSquadRotation),
            BuyerRoleFit::YouthProspect => Some(PlayerSquadStatus::HotProspectForTheFuture),
            BuyerRoleFit::Backup | BuyerRoleFit::Emergency => None,
        }
    }

    /// The lower of two roles — a route that pitches a modest squad role
    /// never offers more than the man would hold.
    pub fn at_most(self, ceiling: BuyerRoleFit) -> BuyerRoleFit {
        if self.rank() > ceiling.rank() {
            ceiling
        } else {
            self
        }
    }

    fn rank(self) -> u8 {
        match self {
            BuyerRoleFit::KeyPlayer => 4,
            BuyerRoleFit::Starter => 3,
            BuyerRoleFit::Rotation => 2,
            BuyerRoleFit::Backup | BuyerRoleFit::YouthProspect => 1,
            BuyerRoleFit::Emergency => 0,
        }
    }
}

/// One candidate priced for one buyer: inferred role, the player's
/// reservation wage, and the buyer's role-weighted offer. Single
/// implementation of the wage chain shared by the normal request-driven
/// matcher, the urgent emergency fill, and the staged depth negotiation
/// — so role inference, the wage model, and the contract-length policy
/// cannot drift between entry points.
pub(super) struct FreeAgentOfferPricing {
    pub one_year: bool,
    pub role: BuyerRoleFit,
    pub reservation_wage: u32,
    pub offer_wage: u32,
}

impl FreeAgentOfferPricing {
    /// Price one candidate in one role at one buyer: market wage →
    /// reservation (decays with career pressure) → role-weighted offer.
    pub(super) fn compute(
        candidate: &FreeAgentCandidate,
        group: PlayerFieldPositionGroup,
        role: BuyerRoleFit,
        buyer_club_score: f32,
        buyer_league_reputation: u16,
        buyer_negotiator_skill: u8,
        buyer_country_reputation: u16,
    ) -> Self {
        let market_wage = WageCalculator::expected_annual_wage_raw(
            candidate.ability,
            candidate.current_reputation,
            group == PlayerFieldPositionGroup::Forward,
            group == PlayerFieldPositionGroup::Goalkeeper,
            candidate.age,
            buyer_club_score,
            buyer_league_reputation,
        );
        let reservation_wage = FreeAgentMarketCalculator::reservation_wage(
            market_wage,
            candidate.last_salary,
            candidate.career_pressure,
            buyer_country_reputation,
            MarketStage::from_days_free(candidate.days_free),
        );
        let offer_wage = FreeAgentMarketCalculator::offer_wage(
            market_wage,
            role,
            buyer_negotiator_skill,
            buyer_country_reputation,
            reservation_wage,
            candidate.career_pressure,
        );
        FreeAgentOfferPricing {
            one_year: false,
            role,
            reservation_wage,
            offer_wage,
        }
    }

    /// Render the priced offer into the signed-terms shape execution
    /// installs (wage + length + role promise). Contract length is
    /// stage-aware: a Fresh free agent who fits a real role lands a
    /// multi-year deal, but a Desperate / LastChance signing is the
    /// short, low-risk cover the design model calls for (6-month /
    /// 1-year deals, never a 3-year commitment to a player a year out
    /// of football).
    pub(super) fn signed_terms(&self, candidate: &FreeAgentCandidate) -> EmergencySignedTerms {
        EmergencySignedTerms {
            pitch: None,
            pitch_eligible: None,
            annual_wage: self.offer_wage,
            contract_years: if self.one_year {
                1
            } else {
                FreeAgentMarketCalculator::stage_contract_years(
                    MarketStage::from_days_free(candidate.days_free),
                    candidate.age,
                    candidate.ability,
                )
            },
            role: self.role,
        }
    }
}

pub struct FreeAgentMarketCalculator;

impl FreeAgentMarketCalculator {
    /// Sliding country-rep tolerance. The buyer's country can be this
    /// much weaker than the player's reference reputation before the
    /// move is implausible. At pressure 0 a Russian free agent rejects
    /// Malta; by pressure 1.0 even a 4–5k rep gap is acceptable.
    pub fn rep_drop_allowed(career_pressure: f32, age: u8, ca: u8) -> i32 {
        let cp = career_pressure.clamp(0.0, 1.0);
        let age_bonus: i32 = if age < 24 {
            0
        } else if age < 31 {
            300
        } else if age < 35 {
            700
        } else {
            1200
        };
        // Quality only ever WIDENS the buyer-side tolerance. Whether a
        // star is willing to step down belongs to the player-acceptance
        // side (the prestige term in `acceptance_score`); the old −500
        // for CA ≥ 130 double-counted that reluctance as a hard country
        // gate and helped strand high-quality free agents for years —
        // from the club's perspective a strong free body is MORE
        // attractive, never less.
        let quality_bonus: i32 = if ca >= 100 {
            0
        } else if ca >= 70 {
            500
        } else {
            1000
        };
        let base = 400.0 + 2800.0 * cp;
        base.round() as i32 + age_bonus + quality_bonus
    }

    /// Market memory fades: a player's reference reputation — the
    /// prestige of the league he USED to play in — decays continuously
    /// with time out of the game, down to 55% after ~18 months. An
    /// ex-Premier-League free agent is priced (and gated) as an
    /// ex-Premier-League player in month two, but as "a good player
    /// nobody signed" by year two. Without this, the country/region
    /// gates keyed to reference reputation never widened no matter how
    /// long the player sat.
    pub fn decayed_reference_reputation(reference_reputation: u16, days_free: i64) -> u16 {
        const FULL_FADE_DAYS: f32 = 540.0;
        const MAX_FADE: f32 = 0.45;
        let fade = MAX_FADE * ((days_free.max(0) as f32) / FULL_FADE_DAYS).clamp(0.0, 1.0);
        ((reference_reputation as f32) * (1.0 - fade)).round() as u16
    }

    /// Queue-ordering score for the market-clearing tiers. Pressure
    /// still leads — the clearing pass exists for the desperate long
    /// tail — but an unsigned QUALITY player becomes increasingly
    /// conspicuous the longer he sits: real clubs jump on the market
    /// anomaly of a good free body. Ordering by raw pressure alone
    /// starved exactly those players, because `career_pressure`
    /// deliberately runs LOW for high-ability prime-age players — they
    /// sat behind thousands of journeymen and a 1-2/day country cap
    /// forever.
    pub fn clearing_queue_score(career_pressure: f32, ca: u8, days_free: i64) -> f32 {
        let quality_norm = (ca as f32 / 200.0).clamp(0.0, 1.0);
        let spotlight_ramp = ((days_free.max(0) as f32) / 90.0).clamp(0.0, 1.0);
        career_pressure + quality_norm * quality_norm * spotlight_ramp * 0.9
    }

    /// Days-free floor for clearing-tier eligibility, scaled by quality:
    /// the better the player, the sooner opportunistic buyers circle. A
    /// CA-100 journeyman waits the full floor; a CA-170 name reaches the
    /// market-clearing outlet in roughly a third of it. Continuous — no
    /// ability cliff.
    pub fn quality_scaled_min_days(min_days_free: i64, ca: u8) -> i64 {
        let quality_over = ((ca.saturating_sub(100)) as f32 / 100.0).clamp(0.0, 1.0);
        let scale = 1.0 - 0.7 * quality_over;
        ((min_days_free as f32) * scale).ceil() as i64
    }

    /// Sliding region-prestige tolerance. Player's home region can be
    /// this much more prestigious than the buyer's region before the
    /// move is blocked. At pressure 0 only neighbours pass; at 1.0
    /// almost every region is reachable.
    pub fn region_drop_allowed(career_pressure: f32, reference_reputation: u16) -> f32 {
        let cp = career_pressure.clamp(0.0, 1.0);
        // Standing widens the same tolerance, because a well-regarded
        // player's options are not confined to his own neighbourhood: the
        // leagues that recruit across regions are chasing the best names
        // available, not the most desperate ones. Keyed to pressure alone
        // this ran backwards — `career_pressure` carries a quality term
        // that SUBTRACTS for good players — so the better the free agent,
        // the narrower his reachable map became, and strong players sat
        // unsigned in their home region while journeymen circulated freely.
        0.10 + 0.55 * cp + 0.25 * Self::standing_reach(reference_reputation)
    }

    /// How far this player's name carries, 0..1, from his market standing
    /// rather than his ability. Reach is a matter of who has heard of him:
    /// reputation is what clubs and leagues abroad actually observe, and
    /// the hidden ability digit is not something any club may read.
    fn standing_reach(reference_reputation: u16) -> f32 {
        const ORDINARY: f32 = 3000.0;
        const RENOWNED: f32 = 7500.0;
        ((reference_reputation as f32 - ORDINARY) / (RENOWNED - ORDINARY)).clamp(0.0, 1.0)
    }

    /// How visible this free agent is to this buying market, 0..~2.
    ///
    /// An unemployed footballer does not appear on a global list that every
    /// club on earth reads. He signs where he is KNOWN: his home league, his
    /// last league, a corridor country of his nationality, or somewhere his
    /// agent has relationships. Time out of contract widens that map, but it
    /// widens it ALONG the corridors and toward the leagues that buy names —
    /// never toward the emptiest squad on the planet.
    ///
    /// Four multiplicative terms, each answering a different question:
    ///   * `affinity` — is this a place people like him go? (the corridor);
    ///   * `reach` — does anyone here know of him? (the market's own prior
    ///     familiarity, or an agent who works this market);
    ///   * `time_widening` — how long has he been available? (1.0 → 2.0 over
    ///     a year, slowly, because a man out of contract keeps looking);
    ///   * `name_reach` — does this league buy names, and is he one? (the
    ///     Gulf/MLS exception, conditioned on the destination's capacity so
    ///     it opens Riyadh and not Yaoundé).
    ///
    /// Multiplicative on purpose: a strong name in a market with no corridor
    /// is still not a signing there, and a strong corridor for a man nobody
    /// has heard of is still not a signing either.
    pub fn visibility(
        affinity: f32,
        market_reach: f32,
        days_free: i64,
        name_reach: f32,
        import_capacity: f32,
    ) -> f32 {
        let time_widening = 1.0 + (days_free.max(0) as f32 / 365.0).clamp(0.0, 1.0);
        let name_term = 1.0 + name_reach.clamp(0.0, 1.0) * import_capacity.clamp(0.0, 1.0);
        affinity.clamp(0.0, 1.0) * market_reach.clamp(0.0, 1.0) * time_widening * name_term
    }

    /// Visibility a candidate must clear at each stage of the decay model.
    /// A fresh free agent is only looked at by markets that know him; a man
    /// a year out of football is looked at by anyone, which is what
    /// `LastChance` means.
    ///
    /// Calibrated against two anchors, both worked from the SHIPPED cards
    /// rather than from taste:
    ///
    ///   * a released Brazilian to Turkey — Turkey's number-one import
    ///     market, Brazil's card naming Turkey back — must be visible on
    ///     day one. He reads `affinity ≈ 0.52 × reach 0.5 × time 1.0 ≈ 0.26`,
    ///     which the first cut's Fresh bar of 0.35 REFUSED. It refused the
    ///     strongest free-agent corridor in the data, and with it every
    ///     other cross-border free signing for a stage or two — the most
    ///     likely reason the first 120-day run showed no free moves at all.
    ///   * Russia → Cameroon, off every card, across an ocean, into a league
    ///     with no capacity to import a name, reads
    ///     `≈ 0.045 × 0.15 × 2.0 ≈ 0.014` at full time-widening and must
    ///     stay under the LOOSEST bar, not merely the tightest.
    ///
    /// The band between those two is where the calibration lives; `0.22`
    /// clears the first with a little room and `0.04` sits three times
    /// above the second, so neither anchor is balanced on a rounding error.
    pub fn visibility_bar(stage: MarketStage) -> f32 {
        match stage {
            MarketStage::Fresh => 0.22,
            MarketStage::Open => 0.16,
            MarketStage::Flexible => 0.11,
            MarketStage::Desperate => 0.07,
            MarketStage::LastChance => 0.04,
        }
    }

    /// How far a man's NAME carries on its own, 0..1 — the same standing
    /// curve the region gates read, exposed for the visibility model.
    pub fn name_reach(reference_reputation: u16) -> f32 {
        Self::standing_reach(reference_reputation)
    }

    /// Hard cross-continent gate. A free agent stepping down across
    /// continent boundaries into a markedly less prestigious region
    /// — Russian → Algerian, Brazilian → Vietnamese — is unrealistic
    /// at routine career pressure even when the sliding
    /// `region_drop_allowed` gate alone would let it through. Returns
    /// `true` when the move should be blocked. `min_pressure_to_cross`
    /// is the pressure floor below which the gate fires; pass `0.85`
    /// for non-urgent paths (normal matcher, Strict emergency depth),
    /// `0.75` for urgent group fills, and skip the call entirely for
    /// no-keeper desperation slots where any registered player is
    /// preferable to an empty position.
    ///
    /// `buyer_import_capacity` conditions the standing relief. The relief
    /// exists because leagues that recruit across regions chase the best
    /// names available rather than the most desperate ones — which is true
    /// of Riyadh, Los Angeles and Tokyo, and false of Yaoundé. Without the
    /// condition the gate ran backwards for exactly the players it was
    /// written for: the BETTER the free agent, the sooner he could wash up
    /// in the poorest league on another continent.
    pub fn cross_continent_blocked(
        same_continent: bool,
        player_region_prestige: f32,
        buyer_region_prestige: f32,
        career_pressure: f32,
        min_pressure_to_cross: f32,
        reference_reputation: u16,
        buyer_import_capacity: f32,
    ) -> bool {
        if same_continent {
            return false;
        }
        let drop = player_region_prestige - buyer_region_prestige;
        if drop <= 0.10 {
            return false;
        }
        // Standing lowers the bar rather than raising it, but only where the
        // destination can actually act on a name — money and an established
        // habit of importing. A league with neither gets no relief at all,
        // and the gate holds for its whole reputation range.
        let relief = 0.45
            * Self::standing_reach(reference_reputation)
            * buyer_import_capacity.clamp(0.0, 1.0);
        let floor = (min_pressure_to_cross - relief).clamp(0.15, 1.0);
        career_pressure < floor
    }

    /// Minimum CA the buyer will sign at this tier, slackened by the
    /// player's career pressure. Very pressured players will be
    /// considered well below the buyer's nominal starter standard.
    pub fn min_acceptable_ca(
        club_reputation_score: f32,
        group: PlayerFieldPositionGroup,
        career_pressure: f32,
    ) -> u8 {
        let starter = TierBands::tier_starter_ca_score(club_reputation_score, group) as i16;
        let tolerance = TierBands::tier_quality_tolerance_score(club_reputation_score);
        let slack = (4.0 + 10.0 * career_pressure.clamp(0.0, 1.0)).round() as i16;
        (starter - tolerance - slack).clamp(20, 200) as u8
    }

    /// Maximum CA the buyer will accept (above the tier ceiling we'd
    /// be talking about a star randomly slumming it at a small club).
    /// Pressure widens the band: a desperate 160-CA player can credibly
    /// land at a Continental club, but not at an Amateur side.
    pub fn max_acceptable_ca(
        club_reputation_score: f32,
        group: PlayerFieldPositionGroup,
        career_pressure: f32,
    ) -> u8 {
        let ceiling = TierBands::tier_target_ceiling_score(club_reputation_score, group) as i16;
        let overreach = (5.0 + 18.0 * career_pressure.clamp(0.0, 1.0)).round() as i16;
        (ceiling + overreach).clamp(20, 200) as u8
    }

    /// Quality fit score in [0,1]: 1.0 inside the band, falling off
    /// linearly outside. Asymmetric — being too good for the buyer
    /// decays slower than being too weak (a star slumming is rarer but
    /// still plausible at high pressure; a player below the floor is
    /// just not a realistic signing).
    pub fn quality_fit_score(ca: u8, min_acceptable: u8, max_acceptable: u8) -> f32 {
        let ca_i = ca as i16;
        let min_i = min_acceptable as i16;
        let max_i = max_acceptable as i16;
        if ca_i >= min_i && ca_i <= max_i {
            1.0
        } else if ca_i < min_i {
            (1.0 - (min_i - ca_i) as f32 / 20.0).clamp(0.0, 1.0)
        } else {
            (1.0 - (ca_i - max_i) as f32 / 35.0).clamp(0.0, 1.0)
        }
    }

    /// Floor on professional wages — below this we treat the offer as
    /// semi-pro. Scales gently with the buyer's country reputation so
    /// poor countries don't get unrealistic ask prices.
    pub fn minimum_professional_wage(buyer_country_reputation: u16) -> u32 {
        let by_country = 4_000u32 + (buyer_country_reputation as u32) * 3;
        by_country.max(2_000)
    }

    /// Stage multiplier on the previous-salary anchor's weight. Career
    /// pressure already decays the anchor continuously, but time on the
    /// market matters in its own right: a player a year out of football
    /// stops anchoring on what he used to earn regardless of how the
    /// pressure formula happens to score him. The five bands implement
    /// the design model's "previous-salary weight high → mostly
    /// ignored" progression:
    ///   - Fresh:      previous salary still anchors hard
    ///   - Open:       medium
    ///   - Flexible:   low
    ///   - Desperate:  very low
    ///   - LastChance: previous salary essentially ignored
    pub fn previous_salary_stage_weight(stage: MarketStage) -> f32 {
        match stage {
            MarketStage::Fresh => 1.00,
            MarketStage::Open => 0.78,
            MarketStage::Flexible => 0.52,
            MarketStage::Desperate => 0.30,
            MarketStage::LastChance => 0.12,
        }
    }

    /// Wage the player would settle for at this buyer. Decays from
    /// previous salary toward the destination's market wage as career
    /// pressure climbs *and* as the player moves through the market
    /// stages — the stage weight ([`Self::previous_salary_stage_weight`])
    /// pulls the previous-salary anchor down faster the longer he sits,
    /// so months-free players stop holding out for their old wage even
    /// when their raw pressure score is moderate.
    pub fn reservation_wage(
        market_wage: u32,
        last_salary: u32,
        career_pressure: f32,
        buyer_country_reputation: u16,
        stage: MarketStage,
    ) -> u32 {
        let cp = career_pressure.clamp(0.0, 1.0);
        // Market-wage demand also eases through the stages so a
        // LastChance player will sign near the local professional floor
        // rather than holding the destination's full market rate.
        let stage_demand_relief = match stage {
            MarketStage::Fresh => 0.00,
            MarketStage::Open => 0.04,
            MarketStage::Flexible => 0.10,
            MarketStage::Desperate => 0.18,
            MarketStage::LastChance => 0.28,
        };
        let demand_multiplier = (1.20 - 0.55 * cp - stage_demand_relief).max(0.55);
        let stage_weight = Self::previous_salary_stage_weight(stage);
        let previous_weight = ((0.75 - 0.65 * cp) * stage_weight).clamp(0.05, 0.75);

        let previous_anchor = if last_salary > 0 {
            last_salary as f32
        } else {
            market_wage as f32 * 1.25
        };

        let from_market = market_wage as f32 * demand_multiplier;
        let from_previous = previous_anchor * previous_weight;
        let floor = Self::minimum_professional_wage(buyer_country_reputation) as f32;
        from_market.max(from_previous).max(floor) as u32
    }

    /// Buyer's offer wage. Role-weighted off the market wage, nudged by
    /// the negotiator's skill, then clamped by the country's wage
    /// floor and an upper sanity bound. The very-desperate branch lets
    /// the buyer lowball below the player's reservation.
    pub fn offer_wage(
        market_wage: u32,
        role: BuyerRoleFit,
        negotiator_skill: u8,
        buyer_country_reputation: u16,
        reservation_wage: u32,
        career_pressure: f32,
    ) -> u32 {
        let role_factor = Self::role_factor(role);
        let negotiation_factor = 0.92 + (negotiator_skill as f32 / 100.0).clamp(0.0, 0.20);
        let mut offer = (market_wage as f32) * role_factor * negotiation_factor;

        if career_pressure >= 0.75 {
            // Lowball discount kicks in only when the player has clear
            // pressure to accept. Caps at 15% below reservation.
            let floor = (reservation_wage as f32) * 0.85;
            offer = offer.max(floor);
        }

        let floor = Self::minimum_professional_wage(buyer_country_reputation) as f32;
        // Sanity ceiling never drops below the country's minimum professional
        // wage — a low-CA player whose 2.5× market wage sits below the local
        // pro-wage floor would otherwise produce floor > ceiling and panic.
        let ceiling = ((market_wage as f32) * 2.5).max(floor);
        offer.clamp(floor, ceiling) as u32
    }

    pub fn role_factor(role: BuyerRoleFit) -> f32 {
        match role {
            BuyerRoleFit::KeyPlayer => 1.15,
            BuyerRoleFit::Starter => 1.00,
            BuyerRoleFit::Rotation => 0.82,
            BuyerRoleFit::Backup | BuyerRoleFit::YouthProspect => 0.65,
            BuyerRoleFit::Emergency => 0.50,
        }
    }

    pub fn role_score(role: BuyerRoleFit) -> f32 {
        match role {
            BuyerRoleFit::KeyPlayer => 1.00,
            BuyerRoleFit::Starter => 0.85,
            BuyerRoleFit::Rotation => 0.60,
            BuyerRoleFit::Backup | BuyerRoleFit::YouthProspect => 0.35,
            BuyerRoleFit::Emergency => 0.20,
        }
    }

    /// Wage component of the acceptance score. 0 below `0.75 *
    /// reservation`, 1 at or above reservation, linear in between.
    pub fn wage_score(offer_wage: u32, reservation_wage: u32) -> f32 {
        if reservation_wage == 0 {
            return 1.0;
        }
        let ratio = (offer_wage as f32) / (reservation_wage as f32);
        ((ratio - 0.75) / 0.50).clamp(0.0, 1.0)
    }

    /// Prestige component of the acceptance score. Maps the gap between
    /// the buyer's adjusted reputation (with `rep_drop_allowed` slack)
    /// and the player's reference reputation onto [0,1]. Comfortable
    /// matches score 1.0; the buyer being borderline implausible
    /// scores near zero.
    pub fn prestige_score(
        buyer_country_reputation: u16,
        player_reference_reputation: u16,
        rep_drop_allowed: i32,
    ) -> f32 {
        let buyer = buyer_country_reputation as i32 + rep_drop_allowed;
        let gap = buyer - player_reference_reputation as i32;
        ((gap as f32) / 2500.0).clamp(0.0, 1.0)
    }

    /// Aggregate acceptance score in [0,1]. Weights mirror the design
    /// doc (wage 0.34, role 0.22, prestige 0.18, quality 0.16,
    /// pressure 0.10) — wages dominate but the smaller signals stop
    /// elite players signing with hopeless clubs just because the
    /// money's right.
    pub fn acceptance_score(
        wage_score: f32,
        role_score: f32,
        prestige_score: f32,
        quality_fit_score: f32,
        career_pressure: f32,
    ) -> f32 {
        0.34 * wage_score.clamp(0.0, 1.0)
            + 0.22 * role_score.clamp(0.0, 1.0)
            + 0.18 * prestige_score.clamp(0.0, 1.0)
            + 0.16 * quality_fit_score.clamp(0.0, 1.0)
            + 0.10 * career_pressure.clamp(0.0, 1.0)
    }

    /// Threshold the score must clear to accept. Drops as pressure
    /// rises so a desperate player accepts on weaker compositions.
    /// The 0.30 slope (was 0.22) makes a year-unemployed player
    /// accept the modest backup-role offers the market-clearing pass
    /// makes — at 0.22 those compositions sat just under the line
    /// and long sits never resolved.
    pub fn acceptance_threshold(career_pressure: f32) -> f32 {
        0.72 - 0.30 * career_pressure.clamp(0.0, 1.0)
    }

    /// Sigmoid-smoothed acceptance probability. Returns the chance
    /// (0..1) that the offer is accepted given the score and
    /// threshold. Steepness 8.0 matches the design doc — strong
    /// scores accept reliably, weak ones reliably refuse, with a
    /// short transition band.
    pub fn acceptance_probability(score: f32, threshold: f32) -> f32 {
        let z = (score - threshold) * 8.0;
        1.0 / (1.0 + (-z).exp())
    }

    /// Combined priority score in [0,1] for ordering free-agent
    /// candidates against one transfer request. Replaces the legacy
    /// raw-quality `max_by_key` so a realistic, willing, affordable
    /// local journeyman outranks a stronger player who will never
    /// actually accept — the starvation pattern where one unrealistic
    /// star blocked the whole request day after day.
    ///
    /// Weights: quality fit 0.30, locality 0.20, career pressure
    /// 0.20, rep closeness 0.15, wage affordability 0.15. Quality
    /// still matters most, but the four "will this deal actually
    /// happen" signals together dominate it.
    ///
    /// `visibility` replaces the flat three-step locality this used to
    /// read. "Domestic / same continent / other" made a Serb and a Peruvian
    /// equally local to a Russian buyer, which is the whole problem in
    /// miniature: distance is not the thing, the corridor is.
    pub fn candidate_priority_score(
        quality_fit: f32,
        visibility: f32,
        rep_mismatch: i32,
        career_pressure: f32,
        wage_affordability: f32,
    ) -> f32 {
        let locality = visibility.clamp(0.0, 1.0);
        let rep_closeness = 1.0 - (rep_mismatch.unsigned_abs() as f32 / 5000.0).clamp(0.0, 1.0);
        0.30 * quality_fit.clamp(0.0, 1.0)
            + 0.20 * locality
            + 0.20 * career_pressure.clamp(0.0, 1.0)
            + 0.15 * rep_closeness
            + 0.15 * wage_affordability.clamp(0.0, 1.0)
    }

    /// Opportunistic fit score in [0,1] for a club signing a free agent
    /// *without* an explicit transfer request — the "do we want this
    /// cheap, available body?" judgement the soft market-clearing pass
    /// makes. Weights mirror the design doc: squad-depth need 0.25,
    /// wage affordability 0.20, locality 0.20, quality fit 0.15, career
    /// pressure 0.10, professionalism 0.10. All inputs are pre-clamped
    /// to [0,1] by the caller; we clamp again defensively.
    pub fn opportunistic_fit_score(
        position_depth_need: f32,
        wage_affordability: f32,
        locality: f32,
        quality_fit: f32,
        career_pressure: f32,
        professionalism: f32,
    ) -> f32 {
        0.25 * position_depth_need.clamp(0.0, 1.0)
            + 0.20 * wage_affordability.clamp(0.0, 1.0)
            + 0.20 * locality.clamp(0.0, 1.0)
            + 0.15 * quality_fit.clamp(0.0, 1.0)
            + 0.10 * career_pressure.clamp(0.0, 1.0)
            + 0.10 * professionalism.clamp(0.0, 1.0)
    }

    /// Threshold the opportunistic fit score must clear for a club to
    /// sign a free agent off its own initiative. Loosens as the player
    /// moves through the market stages — a Fresh player needs a strong
    /// fit, a LastChance player is taken on a much weaker one.
    pub fn opportunistic_fit_threshold(stage: MarketStage) -> f32 {
        match stage {
            MarketStage::Fresh | MarketStage::Open => 0.70,
            MarketStage::Flexible => 0.60,
            MarketStage::Desperate => 0.50,
            MarketStage::LastChance => 0.42,
        }
    }

    /// Short visibility boost for a recently-released player. Clubs in
    /// the same country / region notice a fresh name on the market for
    /// a while before he fades into the long tail. Additive ordering
    /// bonus only — it never bypasses the acceptance / realism gates,
    /// it just makes interested clubs look his way sooner.
    pub fn recent_release_visibility_boost(days_free: i64) -> f32 {
        if days_free <= 30 {
            0.10
        } else if days_free <= 90 {
            0.05
        } else {
            0.00
        }
    }

    /// Anti-RNG pity bonus (percentage points) added to the daily
    /// signing chance for a player who has passed every structural gate
    /// but kept losing the daily approach roll. Caps at 10 streak steps
    /// (15 percentage points) so a structurally-signable player can't be
    /// left waiting for months purely because the dice missed. The
    /// streak resets the moment an offer actually lands.
    pub fn pity_bonus(failed_approach_streak: u8) -> f32 {
        (failed_approach_streak.min(10) as f32) * 1.5
    }

    /// Stage-aware contract length for a free-agent offer. A Fresh /
    /// Open player signing into a real role lands a 2-3 year deal; a
    /// Flexible player 1-2 years; a Desperate / LastChance player the
    /// short trial-like 1-year (≈6-12 month) cover the design model
    /// prescribes, so clubs can fill depth without long-term risk.
    pub fn stage_contract_years(stage: MarketStage, age: u8, ability: u8) -> u8 {
        let young_useful = age < 26 && ability >= 70;
        let useful = ability >= 80;
        match stage {
            MarketStage::Fresh | MarketStage::Open => {
                if young_useful {
                    3
                } else if useful {
                    2
                } else {
                    1
                }
            }
            MarketStage::Flexible => {
                if young_useful {
                    2
                } else {
                    1
                }
            }
            MarketStage::Desperate | MarketStage::LastChance => 1,
        }
    }

    /// Daily signing chance percentage (clamped 0.5..35.0). Replaces the
    /// CA-band-only `TransferConfig::daily_signing_chance` for free
    /// agents because elite players still move quickly while weak
    /// players eventually move when career pressure lifts the floor.
    /// Pressure slope 10.0 (was 8.0): a fully-pressured journeyman
    /// fields an approach roughly every week instead of every
    /// fortnight, which is what lets the 12-month resolution targets
    /// hold without touching the realism gates.
    pub fn daily_signing_chance(career_pressure: f32, ca: u8, urgency_bonus: f32) -> f32 {
        let cp = career_pressure.clamp(0.0, 1.0);
        let raw = 0.5 + 10.0 * cp + 0.04 * (ca as f32) + urgency_bonus.max(0.0);
        raw.clamp(0.5, 35.0)
    }

    /// Per-month retirement probability after 12 months of unemployment.
    /// Caller passes the count of months *beyond* twelve (so a player
    /// 14 months free has months_after_12 = 2). Always 0 below the
    /// threshold — that gate lives at the call site so the formula
    /// here stays a pure curve.
    pub fn retirement_probability_per_month(
        months_after_12: u32,
        age: u8,
        ca: u8,
        world_reputation: i16,
    ) -> f32 {
        let base = 0.02 * (months_after_12 as f32);
        let age_factor = if age < 28 {
            0.00
        } else if age < 32 {
            0.01
        } else if age < 35 {
            0.05
        } else {
            0.12
        };
        let quality_factor = if ca < 50 {
            0.10
        } else if ca < 70 {
            0.06
        } else {
            0.00
        };
        let rep_factor = (world_reputation.max(0) as f32 / 10_000.0) * 0.08;
        // Old + low-quality stacks to ~0.34/month by 18 months free,
        // so that cohort usually resolves inside the 18-24 month
        // window; the deterministic bound below is the backstop, not
        // the common path.
        (base + age_factor + quality_factor - rep_factor).clamp(0.0, 0.40)
    }

    /// Hard upper bound, in months of unemployment, after which a
    /// free agent retires deterministically — the backstop that
    /// guarantees no player sits in the pool for multiple seasons
    /// just because the monthly probability rolls kept missing.
    ///
    /// `observable_ceiling` is the staff-free potential proxy
    /// (`PotentialEstimator::observable_ceiling`), never the hidden
    /// biological PA — the bound is a market judgement, and the
    /// market only sees observable promise.
    ///
    ///   - young with visible growth room: 48 months (they keep
    ///     training and hoping; the market-clearing pass normally
    ///     resolves them long before this)
    ///   - renowned veterans (world rep ≥ 6000): 42 months — still
    ///     names, clubs keep calling, but they too eventually stop
    ///   - baseline: 36 months
    ///   - old (33+) or low-quality (CA < 60): −6 months each,
    ///     floored at 24
    pub fn deterministic_retirement_months(
        age: u8,
        ca: u8,
        observable_ceiling: u8,
        world_reputation: i16,
    ) -> u32 {
        if age < 24 && observable_ceiling >= ca.saturating_add(15) {
            return 48;
        }
        if world_reputation >= 6000 {
            return 42;
        }
        let mut months: i32 = 36;
        if age >= 33 {
            months -= 6;
        }
        if ca < 60 {
            months -= 6;
        }
        months.max(24) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two anchors the visibility bars are calibrated against, worked
    /// from the shipped Turkey and Brazil cards rather than from taste.
    ///
    /// These are the numbers § B5 of `docs/transfer_geography_polish_prompt.md`
    /// argues about, and they belong in a test rather than in a comment:
    /// moving any of the four terms in `visibility` or any of the five bars
    /// has to answer to both of them.
    #[test]
    fn the_strongest_free_corridor_is_visible_on_day_one() {
        // A released Brazilian to Turkey. Turkey's card names Brazil as its
        // number-one import market (weight 1.0); Brazil's card names Turkey
        // back at 8/30. Geometric mean ≈ 0.52; reach 0.5 from the import
        // side; day 0, so no time widening and (as an ordinary journeyman)
        // no name term.
        let visible = FreeAgentMarketCalculator::visibility(0.52, 0.5, 0, 0.0, 0.58);
        assert!(
            visible >= FreeAgentMarketCalculator::visibility_bar(MarketStage::Fresh),
            "Brazil → Turkey reads {visible} against a Fresh bar of {} — the strongest \
             free-agent corridor in the shipped data must not be refused on day one",
            FreeAgentMarketCalculator::visibility_bar(MarketStage::Fresh),
        );
    }

    #[test]
    fn a_pair_no_card_names_stays_invisible_at_every_stage() {
        // Russia → Cameroon: off every card, across an ocean, no shared
        // language, into a league with no capacity to import a name.
        // Derived affinity at the floor, reach at its own floor, and a full
        // year of time widening — the most generous reading there is.
        let visible = FreeAgentMarketCalculator::visibility(0.045, 0.15, 365, 0.0, 0.06);
        let loosest = FreeAgentMarketCalculator::visibility_bar(MarketStage::LastChance);
        assert!(
            visible < loosest,
            "Russia → Cameroon reads {visible} against the LastChance bar {loosest}"
        );
    }

    #[test]
    fn the_visibility_bars_only_ever_loosen() {
        let ladder = [
            MarketStage::Fresh,
            MarketStage::Open,
            MarketStage::Flexible,
            MarketStage::Desperate,
            MarketStage::LastChance,
        ];
        for pair in ladder.windows(2) {
            let (tighter, looser) = (
                FreeAgentMarketCalculator::visibility_bar(pair[0]),
                FreeAgentMarketCalculator::visibility_bar(pair[1]),
            );
            assert!(
                looser < tighter,
                "{:?} ({looser}) must sit below {:?} ({tighter})",
                pair[1],
                pair[0]
            );
        }
        assert!(FreeAgentMarketCalculator::visibility_bar(MarketStage::LastChance) > 0.0);
    }

    #[test]
    fn rep_drop_widens_with_pressure_and_age() {
        // Young 130 CA freshly free: tight tolerance.
        let fresh = FreeAgentMarketCalculator::rep_drop_allowed(0.0, 23, 130);
        // Old 60 CA at full pressure: very wide tolerance.
        let desperate = FreeAgentMarketCalculator::rep_drop_allowed(1.0, 38, 60);
        assert!(
            desperate > fresh + 4000,
            "fresh={fresh} desperate={desperate}"
        );
    }

    #[test]
    fn region_drop_increases_with_pressure() {
        let low = FreeAgentMarketCalculator::region_drop_allowed(0.0, 3000);
        let high = FreeAgentMarketCalculator::region_drop_allowed(1.0, 3000);
        assert!(high > low + 0.40);
    }

    #[test]
    fn cross_continent_blocks_russian_to_algerian_at_low_pressure() {
        // EasternEurope prestige 0.50 → NorthAfrica prestige 0.25,
        // cross-continent, mid pressure. Must block.
        assert!(FreeAgentMarketCalculator::cross_continent_blocked(
            false, 0.50, 0.25, 0.4, 0.85, 3000, 0.3,
        ));
    }

    #[test]
    fn cross_continent_passes_russian_to_algerian_at_very_high_pressure() {
        // Same step-down but the player is on the verge of retiring
        // — gate unlocks.
        assert!(!FreeAgentMarketCalculator::cross_continent_blocked(
            false, 0.50, 0.25, 0.90, 0.85, 3000, 0.3,
        ));
    }

    #[test]
    fn cross_continent_allows_small_drop() {
        // EasternEurope 0.50 → MiddleEastEurope 0.40 is only a 0.10
        // step. Cross-continent but small drop — always allowed.
        assert!(!FreeAgentMarketCalculator::cross_continent_blocked(
            false, 0.50, 0.40, 0.0, 0.85, 3000, 0.3,
        ));
    }

    #[test]
    fn cross_continent_does_not_block_same_continent() {
        // Big prestige drop but same continent (e.g. WesternEurope
        // 1.00 → EasternEurope 0.50) — gate stays silent.
        assert!(!FreeAgentMarketCalculator::cross_continent_blocked(
            true, 1.00, 0.50, 0.0, 0.85, 3000, 0.3,
        ));
    }

    #[test]
    fn reservation_wage_decays_with_pressure() {
        let market = 200_000u32;
        let last = 500_000u32;
        let fresh = FreeAgentMarketCalculator::reservation_wage(
            market,
            last,
            0.0,
            5000,
            MarketStage::Fresh,
        );
        let desperate = FreeAgentMarketCalculator::reservation_wage(
            market,
            last,
            1.0,
            5000,
            MarketStage::Desperate,
        );
        assert!(
            desperate < fresh,
            "fresh={fresh} desperate={desperate} — pressure should decay demand"
        );
    }

    #[test]
    fn reservation_wage_respects_country_floor() {
        let market = 1_000u32; // unrealistically low
        let last = 0u32;
        let res = FreeAgentMarketCalculator::reservation_wage(
            market,
            last,
            1.0,
            6000,
            MarketStage::LastChance,
        );
        assert!(res >= FreeAgentMarketCalculator::minimum_professional_wage(6000));
    }

    #[test]
    fn reservation_wage_drops_across_stages_at_equal_pressure() {
        // Same high previous salary and the SAME career pressure: time
        // on the market alone (the stage) must keep pulling the wage
        // demand down. This is the lever that stops a months-free player
        // from holding out for his old salary even when his pressure
        // score plateaus.
        let market = 150_000u32;
        let last = 800_000u32;
        let cp = 0.45;
        let fresh =
            FreeAgentMarketCalculator::reservation_wage(market, last, cp, 5000, MarketStage::Fresh);
        let flexible = FreeAgentMarketCalculator::reservation_wage(
            market,
            last,
            cp,
            5000,
            MarketStage::Flexible,
        );
        let last_chance = FreeAgentMarketCalculator::reservation_wage(
            market,
            last,
            cp,
            5000,
            MarketStage::LastChance,
        );
        assert!(
            fresh > flexible && flexible > last_chance,
            "fresh={fresh} flexible={flexible} last_chance={last_chance} — \
             later stages must lower demand at equal pressure"
        );
    }

    #[test]
    fn opportunistic_fit_threshold_loosens_with_stage() {
        let fresh = FreeAgentMarketCalculator::opportunistic_fit_threshold(MarketStage::Fresh);
        let desperate =
            FreeAgentMarketCalculator::opportunistic_fit_threshold(MarketStage::Desperate);
        let last_chance =
            FreeAgentMarketCalculator::opportunistic_fit_threshold(MarketStage::LastChance);
        assert!(fresh > desperate && desperate > last_chance);
        assert!((last_chance - 0.42).abs() < f32::EPSILON);
    }

    #[test]
    fn opportunistic_fit_score_weights_sum_sensibly() {
        // A perfect score on every axis is exactly 1.0.
        let perfect =
            FreeAgentMarketCalculator::opportunistic_fit_score(1.0, 1.0, 1.0, 1.0, 1.0, 1.0);
        assert!((perfect - 1.0).abs() < 1e-6, "perfect={perfect}");
        // Depth need is the single biggest lever (0.25).
        let depth_only =
            FreeAgentMarketCalculator::opportunistic_fit_score(1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert!((depth_only - 0.25).abs() < 1e-6, "depth_only={depth_only}");
    }

    #[test]
    fn recent_release_visibility_boost_fades_with_days() {
        assert!(
            (FreeAgentMarketCalculator::recent_release_visibility_boost(10) - 0.10).abs() < 1e-6
        );
        assert!(
            (FreeAgentMarketCalculator::recent_release_visibility_boost(60) - 0.05).abs() < 1e-6
        );
        assert!(
            (FreeAgentMarketCalculator::recent_release_visibility_boost(200) - 0.0).abs() < 1e-6
        );
    }

    #[test]
    fn pity_bonus_accumulates_then_caps() {
        assert!((FreeAgentMarketCalculator::pity_bonus(0) - 0.0).abs() < 1e-6);
        assert!((FreeAgentMarketCalculator::pity_bonus(4) - 6.0).abs() < 1e-6);
        // Caps at 10 streak steps → 15 points.
        assert!((FreeAgentMarketCalculator::pity_bonus(50) - 15.0).abs() < 1e-6);
    }

    #[test]
    fn fresh_high_rep_rejects_big_drop_then_accepts_after_pressure_builds() {
        // A big name (reference reputation 6000) just released. A buyer
        // country 2000 points below his level (4000) is a real step-down.
        // A strong CA-135 player carries a quality penalty in the gate —
        // he resists drops harder — so this is the realistic mid-size gap
        // that fresh rejects but a months-free version accepts, not an
        // implausible 3000-point chasm he'd never cross.
        let reference = 6000i32;
        let buyer = 4000i32;
        // Fresh (cp 0.05, prime age 27, strong CA 135): the rep gate
        // blocks the step-down — he holds out for his level.
        let fresh_drop = FreeAgentMarketCalculator::rep_drop_allowed(0.05, 27, 135);
        assert!(
            buyer + fresh_drop < reference,
            "a fresh big name must reject a 2000-point reputation drop (drop={fresh_drop})"
        );
        // After months on the market (cp 0.85): the same move clears, so
        // the player who refused early now accepts a wider range.
        let desperate_drop = FreeAgentMarketCalculator::rep_drop_allowed(0.85, 28, 135);
        assert!(
            buyer + desperate_drop >= reference,
            "after pressure builds the same step-down must clear (drop={desperate_drop})"
        );
    }

    #[test]
    fn daily_chance_rises_with_pity_bonus() {
        // Same player, same pressure / CA: a long failed-approach streak
        // must lift the daily signing chance (anti-RNG-starvation).
        let no_streak = FreeAgentMarketCalculator::daily_signing_chance(
            0.4,
            80,
            FreeAgentMarketCalculator::pity_bonus(0),
        );
        let long_streak = FreeAgentMarketCalculator::daily_signing_chance(
            0.4,
            80,
            FreeAgentMarketCalculator::pity_bonus(8),
        );
        assert!(
            long_streak > no_streak,
            "pity streak must raise the daily chance (no_streak={no_streak}, long={long_streak})"
        );
    }

    #[test]
    fn stage_contract_years_shortens_for_desperate_players() {
        // Fresh young useful player → long deal.
        assert_eq!(
            FreeAgentMarketCalculator::stage_contract_years(MarketStage::Fresh, 22, 110),
            3
        );
        // Desperate / LastChance → short cover regardless of profile.
        assert_eq!(
            FreeAgentMarketCalculator::stage_contract_years(MarketStage::Desperate, 22, 110),
            1
        );
        assert_eq!(
            FreeAgentMarketCalculator::stage_contract_years(MarketStage::LastChance, 30, 95),
            1
        );
    }

    #[test]
    fn quality_fit_in_band_is_one() {
        let s = FreeAgentMarketCalculator::quality_fit_score(120, 100, 140);
        assert!((s - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn quality_fit_below_band_decays_linearly() {
        let s = FreeAgentMarketCalculator::quality_fit_score(80, 100, 140);
        // 100-80 = 20, 1 - 20/20 = 0
        assert!(s <= 0.01, "s={s}");
    }

    #[test]
    fn acceptance_threshold_drops_with_pressure() {
        let lo = FreeAgentMarketCalculator::acceptance_threshold(1.0);
        let hi = FreeAgentMarketCalculator::acceptance_threshold(0.0);
        assert!(lo < hi - 0.20);
    }

    #[test]
    fn acceptance_probability_is_monotonic_in_score() {
        let t = 0.6;
        let a = FreeAgentMarketCalculator::acceptance_probability(0.4, t);
        let b = FreeAgentMarketCalculator::acceptance_probability(0.7, t);
        assert!(b > a);
    }

    #[test]
    fn daily_chance_floor_is_positive() {
        let c = FreeAgentMarketCalculator::daily_signing_chance(0.0, 30, 0.0);
        assert!(c >= 0.5);
    }

    #[test]
    fn daily_chance_max_is_clamped() {
        let c = FreeAgentMarketCalculator::daily_signing_chance(1.0, 200, 50.0);
        assert!(c <= 35.0);
    }

    #[test]
    fn retirement_probability_zero_under_twelve_months_calls_with_zero() {
        // Caller passes 0 below the gate; our curve respects that.
        let p = FreeAgentMarketCalculator::retirement_probability_per_month(0, 30, 80, 1000);
        assert!(p < 0.05);
    }

    #[test]
    fn retirement_probability_lifts_for_old_low_quality_player() {
        let young_strong =
            FreeAgentMarketCalculator::retirement_probability_per_month(6, 26, 120, 5000);
        let old_weak = FreeAgentMarketCalculator::retirement_probability_per_month(6, 36, 50, 0);
        assert!(old_weak > young_strong);
    }

    #[test]
    fn high_pressure_low_ca_player_can_sign_below_previous_reputation_tier() {
        // 34yo CA-55 journeyman a year on the market: a buyer country
        // 3000 points below his reference market must clear the rep
        // gate at his pressure...
        let desperate_drop = FreeAgentMarketCalculator::rep_drop_allowed(0.9, 34, 55);
        assert!(
            1500 + desperate_drop >= 4500,
            "desperate journeyman must reach 3000-point step-downs, drop={desperate_drop}"
        );
        // ...while the same gap stays closed for a fresh prime-age
        // quality player — pressure, not time alone, opens doors.
        let fresh_drop = FreeAgentMarketCalculator::rep_drop_allowed(0.05, 27, 110);
        assert!(
            1500 + fresh_drop < 4500,
            "fresh quality player must not step down 3000 points, drop={fresh_drop}"
        );
    }

    #[test]
    fn deterministic_retirement_bound_orders_cohorts_sensibly() {
        // Old + low quality resolves fastest.
        assert_eq!(
            FreeAgentMarketCalculator::deterministic_retirement_months(36, 50, 50, 0),
            24
        );
        // Baseline journeyman.
        assert_eq!(
            FreeAgentMarketCalculator::deterministic_retirement_months(29, 80, 85, 2000),
            36
        );
        // Renowned veterans wait longer but still resolve.
        assert_eq!(
            FreeAgentMarketCalculator::deterministic_retirement_months(33, 120, 120, 8000),
            42
        );
        // Young with visible growth room gets the longest leash.
        assert_eq!(
            FreeAgentMarketCalculator::deterministic_retirement_months(21, 70, 120, 1000),
            48
        );
    }

    #[test]
    fn candidate_priority_prefers_signable_local_over_raw_quality() {
        // The starvation case: a perfectly-fitting but unaffordable,
        // pressure-free foreigner versus a domestic journeyman under
        // real pressure with an affordable wage ask. The journeyman
        // must rank first even with a slightly worse quality fit.
        let unrealistic_star = FreeAgentMarketCalculator::candidate_priority_score(
            1.0,  // quality fit
            0.35, // visibility — a foreign market that barely knows him
            1200, // rep mismatch
            0.0,  // career pressure
            0.0,  // wage affordability
        );
        let signable_local =
            FreeAgentMarketCalculator::candidate_priority_score(1.0, 1.0, 1500, 0.7, 0.8);
        assert!(
            signable_local > unrealistic_star,
            "local={signable_local} star={unrealistic_star}"
        );
    }

    #[test]
    fn offer_wage_does_not_panic_when_country_floor_exceeds_market_ceiling() {
        // Low-ability player whose computed market wage is below the buyer
        // country's minimum professional wage. Pre-fix this hit
        // `f32::clamp(floor, ceiling)` with floor > ceiling and panicked.
        let offer = FreeAgentMarketCalculator::offer_wage(
            4_329, // market_wage — 2.5× = 10_822.5
            BuyerRoleFit::Backup,
            10,
            4_768, // buyer_country_reputation → floor 18_304
            5_000,
            0.5,
        );
        assert!(offer >= 4_000);
    }

    #[test]
    fn the_role_offered_is_the_role_he_would_hold() {
        assert_eq!(
            BuyerRoleFit::for_arrival(&PlayerSquadStatus::KeyPlayer, false),
            Some(BuyerRoleFit::KeyPlayer)
        );
        assert_eq!(
            BuyerRoleFit::for_arrival(&PlayerSquadStatus::FirstTeamRegular, false),
            Some(BuyerRoleFit::Starter)
        );
        assert_eq!(
            BuyerRoleFit::for_arrival(&PlayerSquadStatus::MainBackupPlayer, false),
            Some(BuyerRoleFit::Backup)
        );
        assert_eq!(
            BuyerRoleFit::for_arrival(&PlayerSquadStatus::MainBackupPlayer, true),
            Some(BuyerRoleFit::Emergency),
            "a backup below the club's first-team level is a stop-gap"
        );
        assert_eq!(
            BuyerRoleFit::for_arrival(&PlayerSquadStatus::NotNeeded, false),
            None,
            "a man who would arrive surplus is offered nothing"
        );
        assert_eq!(BuyerRoleFit::Backup.promised_status(), None);
        assert_eq!(
            BuyerRoleFit::Starter.promised_status(),
            Some(PlayerSquadStatus::FirstTeamRegular)
        );
        assert_eq!(
            BuyerRoleFit::Starter.at_most(BuyerRoleFit::Backup),
            BuyerRoleFit::Backup
        );
        assert_eq!(
            BuyerRoleFit::Emergency.at_most(BuyerRoleFit::Backup),
            BuyerRoleFit::Emergency
        );
    }
}
