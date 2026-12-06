use super::activity_intensity::{ActivityIntensity, ActivityIntensityConfig};
use super::constants::{
    FATIGUE_RATE_MULTIPLIER, MATCH_CONDITION_FLOOR, MAX_CONDITION, MAX_JADEDNESS,
    RECOVERY_RATE_MULTIPLIER,
};
use crate::r#match::{ConditionContext, MatchPlayer};
use log::trace;
use std::marker::PhantomData;

/// The per-player multipliers [`ConditionProcessor::process`] scales a
/// tick's drain by, with the inputs they were priced on. Stamina, natural
/// fitness, chronic fitness and the recovery debt carried in are fixed for
/// the match and jadedness moves only a few times, yet all five were
/// re-derived — five divisions — for every player on every tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FatigueLoad {
    key: (u32, u32, i16, u32, i16),
    stamina_factor: f32,
    fitness_factor: f32,
    chronic_mult: f32,
    debt_mult: f32,
    jaded_mult: f32,
}

impl FatigueLoad {
    /// This player's multipliers — his memo when it was priced on what he
    /// carries now, priced afresh (and remembered) otherwise.
    #[inline]
    fn of(player: &mut MatchPlayer) -> Self {
        let key = Self::key(player);
        if let Some(load) = player.fatigue_load.filter(|load| load.key == key) {
            debug_assert_eq!(load, Self::priced(player), "fatigue-load memo mismatch");
            return load;
        }
        let load = Self::priced(player);
        player.fatigue_load = Some(load);
        load
    }

    #[inline]
    fn key(player: &MatchPlayer) -> (u32, u32, i16, u32, i16) {
        (
            player.skills.physical.stamina.to_bits(),
            player.skills.physical.natural_fitness.to_bits(),
            player.player_attributes.fitness,
            player.starting_recovery_debt.to_bits(),
            player.player_attributes.jadedness,
        )
    }

    fn priced(player: &MatchPlayer) -> Self {
        let stamina_skill = player.skills.physical.stamina;
        let natural_fitness = player.skills.physical.natural_fitness;
        let chronic_fitness = player.player_attributes.fitness;
        let jadedness = player.player_attributes.jadedness;
        let recovery_debt = player.starting_recovery_debt;

        // Chronic fitness (training base) further tilts tick fatigue:
        // a player in deep season-long form tires slower than a
        // recently-returned-from-injury one with the same NF/stamina.
        // 0.90..1.15× band: peak fitness ≈ 0.90, baseline ≈ 1.15.
        let chronic_fitness01 = (chronic_fitness as f32 / 10_000.0).clamp(0.0, 1.0);

        // Recovery-debt and jadedness pile-on. A player walking into a
        // match with deep debt or chronic tiredness drains faster on
        // top of everything else — back-to-back fixtures finally cost
        // the legs the engine knew about, not just the post-match
        // bookkeeping.
        let debt01 = (recovery_debt / 1_500.0).clamp(0.0, 1.0);

        FatigueLoad {
            key: Self::key(player),
            // Stamina affects how tired the player gets (better stamina =
            // less fatigue). Range: 0.5x to 1.5x (high stamina players
            // tire 50% slower)
            stamina_factor: 1.5 - (stamina_skill / 20.0),
            // Natural fitness affects recovery and fatigue resistance
            fitness_factor: 1.3 - (natural_fitness / 20.0) * 0.6,
            chronic_mult: 1.15 - chronic_fitness01 * 0.25,
            debt_mult: 1.0 + debt01 * 0.35,
            jaded_mult: 1.0 + (jadedness as f32 / 10_000.0).clamp(0.0, 1.0) * 0.20,
        }
    }
}

/// Generic condition processor with role-specific configurations
pub struct ConditionProcessor<T: ActivityIntensityConfig> {
    intensity: ActivityIntensity,
    _phantom: PhantomData<T>,
}

impl<T: ActivityIntensityConfig> ConditionProcessor<T> {
    /// Create a new condition processor (always uses velocity-based calculation)
    pub fn new(intensity: ActivityIntensity) -> Self {
        Self {
            intensity,
            _phantom: PhantomData,
        }
    }

    /// Create a new condition processor with velocity-based intensity (deprecated, use new())
    /// Kept for backward compatibility
    pub fn with_velocity(intensity: ActivityIntensity) -> Self {
        Self::new(intensity)
    }

    /// The velocity half of the metabolic curve — extracted verbatim from
    /// `process` so the memo's miss path and debug oracle share one
    /// definition. Pure in `(intensity_ratio_sq, sprint_peak)`.
    #[inline]
    fn velocity_fatigue_curve(intensity_ratio_sq: f32, sprint_peak: f32) -> f32 {
        let intensity_ratio = intensity_ratio_sq.sqrt();
        const BREAK_EVEN: f32 = 0.30;
        if intensity_ratio < BREAK_EVEN {
            // Recovery: deepest when fully stationary (−6.0 at rest),
            // easing to zero at the break-even pace.
            -6.0 * (1.0 - intensity_ratio / BREAK_EVEN)
        } else {
            let over = (intensity_ratio - BREAK_EVEN) / (1.0 - BREAK_EVEN);
            sprint_peak * over.powf(1.15)
        }
    }

    /// Process condition changes based on activity intensity and player attributes
    /// Calculation: 75% velocity-based, 25% intensity-based
    pub fn process(self, mut ctx: ConditionContext) {
        // Record the exertion this state declared so the movement
        // integrator can scale speed to match. One signal feeds both
        // fatigue and movement, so the two can never drift apart.
        ctx.player.last_activity_intensity = self.intensity;

        let load = FatigueLoad::of(ctx.player);
        let velocity_sq = ctx.player.velocity.norm_squared();
        let condition_change_f = self.condition_change(&mut ctx, &load, velocity_sq);

        Self::apply_condition_change(&mut ctx, condition_change_f, velocity_sq);
        Self::accrue_jadedness(&mut ctx);
    }

    /// The tick's metabolic change in condition points: the velocity
    /// curve, the declared activity intensity, the match-progress ramp
    /// and the player's own load multipliers, combined.
    fn condition_change(
        &self,
        ctx: &mut ConditionContext,
        load: &FatigueLoad,
        velocity_sq: f32,
    ) -> f32 {
        let FatigueLoad {
            stamina_factor,
            fitness_factor,
            chronic_mult,
            debt_mult,
            jaded_mult,
            ..
        } = *load;

        // Calculate velocity-based fatigue (75% of total effect)
        // Use squared values to avoid sqrt — compare ratio² against threshold²
        let max_speed = ctx.player.max_speed_with_condition_cached();
        let max_speed_sq = max_speed * max_speed;

        // intensity_ratio_sq = (speed / max_speed)²
        let intensity_ratio_sq = if max_speed_sq > 0.0 {
            (velocity_sq / max_speed_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };

        #[cfg(feature = "match-logs")]
        {
            #[cfg(feature = "match-logs")]
            use crate::r#match::player::strategies::players::ops::forward_shot_decision::time_band_diag;
            use std::sync::atomic::Ordering;
            let band = if intensity_ratio_sq < 0.0025 {
                0
            } else if intensity_ratio_sq < 0.09 {
                1
            } else if intensity_ratio_sq < 0.36 {
                2
            } else if intensity_ratio_sq < 0.7225 {
                3
            } else {
                4
            };
            // Outfield only — GK condition is near-constant and would
            // drown the signal this counter exists to expose.
            if T::sprint_multiplier() > 1.4 {
                time_band_diag::VELOCITY_BAND_TICKS[band].fetch_add(1, Ordering::Relaxed);
            }
        }

        // Continuous metabolic curve (replaces the old 5-band step
        // function: -6 / -2 / +3 / +6 / +9). Below the break-even pace the
        // legs recover; above it the drain climbs smoothly toward a
        // role-dependent sprint peak, accelerating as the player nears
        // flat-out — matching how real energy cost rises steeply with
        // pace. Continuous matters now that effort + self-pacing
        // (`MovementEffort`) put players at intermediate speeds: a step
        // function would reintroduce a drain cliff at the band edges (a
        // 2%-of-max-speed change swinging fatigue by 50%). The anchor
        // points still track the old bands — jog≈+2.3, run≈+5.8,
        // sprint≈peak — so the calibrated trajectory is preserved.
        let sprint_peak: f32 = if T::sprint_multiplier() > 1.55 {
            10.0 // Forwards (highest)
        } else if T::sprint_multiplier() > 1.4 {
            9.0 // Defenders / Midfielders
        } else {
            7.0 // Goalkeepers (lowest)
        };
        // The curve's `sqrt` + `powf` run per player per processed tick,
        // yet the ratio is bit-stable across ticks whenever the player
        // holds a steady velocity (LOD-skipped ticks carry the previous
        // velocity verbatim; a settled `Arrive` reproduces it exactly).
        // Memo keyed on the exact input bits — hits return the identical
        // value (debug oracle below), misses compute the original
        // expression unchanged.
        let ratio_key = intensity_ratio_sq.to_bits();
        let peak_key = sprint_peak.to_bits();
        let memo = ctx.player.velocity_fatigue_memo;
        let velocity_fatigue = if memo.0 == ratio_key && memo.1 == peak_key {
            debug_assert_eq!(
                memo.2.to_bits(),
                Self::velocity_fatigue_curve(intensity_ratio_sq, sprint_peak).to_bits(),
                "velocity-fatigue memo mismatch"
            );
            memo.2
        } else {
            let v = Self::velocity_fatigue_curve(intensity_ratio_sq, sprint_peak);
            ctx.player.velocity_fatigue_memo = (ratio_key, peak_key, v);
            v
        };

        // Calculate intensity-based fatigue modifier (25% of total effect)
        let base_intensity_fatigue = self.intensity.base_fatigue::<T>();

        // Normalize intensity contribution to be smaller
        let intensity_fatigue = base_intensity_fatigue * 0.3;

        // Combine: 75% velocity + 25% intensity
        let combined_fatigue = velocity_fatigue * 0.75 + intensity_fatigue * 0.25;

        // Match-progress fatigue curve. Real football: every minute
        // costs more than the last — even the first half leaves legs
        // feeling heavier by the time the whistle blows. Previously
        // the curve only ramped after half-time, which meant the first
        // 45 minutes were effectively fatigue-free. New curve:
        //   minute  0 :  1.15× fatigue  /  0.95× recovery
        //   minute 45 :  1.33× fatigue  /  0.80× recovery
        //   minute 90 :  1.50× fatigue  /  0.65× recovery
        // Linear ramp from kickoff gives every phase of the match a
        // stamina cost — early pressing sides now actually tire out,
        // and late substitutes enter a genuinely fatigued field.
        let late_match_fatigue_mult = 1.15 + ctx.match_progress * 0.35;
        let late_match_recovery_mult = 0.95 - ctx.match_progress * 0.30;

        // Apply rate multiplier based on whether it's fatigue or recovery
        let rate_multiplier = if combined_fatigue < 0.0 {
            RECOVERY_RATE_MULTIPLIER
                * late_match_recovery_mult
                * (1.0 + ctx.conditions.recovery_rate)
        } else {
            FATIGUE_RATE_MULTIPLIER * late_match_fatigue_mult * (1.0 + ctx.conditions.fatigue_rate)
        };

        // Chronic / debt / jadedness multipliers only inflate FATIGUE,
        // not recovery — a player with heavy legs still recovers at a
        // normal rate when standing still (the body just doesn't get
        // any extra credit). Applying them to negative changes would
        // also cancel each other out in odd ways.
        let load_mult = if combined_fatigue > 0.0 {
            chronic_mult * debt_mult * jaded_mult
        } else {
            1.0
        };

        combined_fatigue * stamina_factor * fitness_factor * rate_multiplier * load_mult
    }

    /// Bank the tick's change and apply it once it reaches a whole point.
    fn apply_condition_change(
        ctx: &mut ConditionContext,
        condition_change_f: f32,
        velocity_sq: f32,
    ) {
        // Accumulate fractional fatigue to avoid float-to-int truncation losing small per-tick values
        ctx.player.fatigue_accumulator += condition_change_f;

        // Only apply when accumulator reaches a full integer point
        let condition_change = ctx.player.fatigue_accumulator as i16;
        if condition_change != 0 {
            ctx.player.fatigue_accumulator -= condition_change as f32;

            let old_condition = ctx.player.player_attributes.condition;

            // Apply condition change (clamped to MATCH_CONDITION_FLOOR..MAX_CONDITION)
            // In FM, condition never drops below ~30% even during the most intense match
            ctx.player.player_attributes.condition = (ctx.player.player_attributes.condition
                - condition_change)
                .clamp(MATCH_CONDITION_FLOOR, MAX_CONDITION);
            ctx.player.on_condition_changed();

            trace!(
                "Condition: player={}, vel_sq={:.3}, change={}, acc={:.3}, condition: {} -> {}",
                ctx.player.id,
                velocity_sq,
                condition_change,
                ctx.player.fatigue_accumulator,
                old_condition,
                ctx.player.player_attributes.condition
            );
        }
    }

    /// Long-term tiredness: time spent under the low-condition threshold
    /// adds jadedness.
    fn accrue_jadedness(ctx: &mut ConditionContext) {
        // If condition drops very low, slightly increase jadedness (long-term tiredness)
        let spent_interval = ctx.player.player_attributes.condition < T::low_condition_threshold()
            && ctx
                .player
                .spent_low_condition_interval(T::jadedness_interval());
        if spent_interval {
            // Increase jadedness slightly when very tired
            ctx.player.player_attributes.jadedness = (ctx.player.player_attributes.jadedness
                + T::jadedness_increment())
            .min(MAX_JADEDNESS);
        }
    }
}
