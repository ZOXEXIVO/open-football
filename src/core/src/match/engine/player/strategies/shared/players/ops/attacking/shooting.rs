use crate::club::player::traits::PlayerTrait;
use crate::r#match::events::Event;
use crate::r#match::player::events::PlayerEvent;
use crate::r#match::player::strategies::players::ops::shot_skill::{
    ShotSkillInputs, ShotSkillProfile,
};
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::player::strategies::players::ops::xg::ShotType;
use crate::r#match::{MatchContext, StateProcessingContext, SteeringBehavior};
use nalgebra::Vector3;
use std::f32::consts::PI;

/// Operations for shooting decision-making
pub struct ShootingOperationsImpl<'p> {
    ctx: &'p StateProcessingContext<'p>,
}

// Realistic shooting distances at the true field scale: 840u = 105m,
// 1u = 0.125m. Real football: ~60% of shots inside the 16.5m box
// (132u), ~10% beyond 25m (200u). The previous values were written on
// a ~0.5m/unit assumption, capping ALL shooting at ~12.5m real.
// 40 m — the same absolute cap `evaluate_forward_shot_decision` uses, so
// the ops layer and the decision layer agree on where a strike stops
// being worth considering. Was 27.5 m, which cut the tail off the shot
// distribution before the per-player `StrikingRange` model ever saw it.
const MAX_SHOOTING_DISTANCE: f32 = 320.0;
const MIN_SHOOTING_DISTANCE: f32 = 1.0;
const VERY_CLOSE_RANGE_DISTANCE: f32 = 60.0; // 7.5m - anyone can shoot
const CLOSE_RANGE_DISTANCE: f32 = 100.0; // 12.5m - close range shots
const OPTIMAL_SHOOTING_DISTANCE: f32 = 90.0; // 11.25m - ideal shooting distance
const MEDIUM_RANGE_DISTANCE: f32 = 150.0; // 18.75m - medium range shots

// Shooting decision thresholds
const SHOOT_OVER_PASS_CLOSE_THRESHOLD: f32 = 60.0; // Always prefer shooting if closer than this (7.5m)
const SHOOT_OVER_PASS_MEDIUM_THRESHOLD: f32 = 100.0; // Shoot over pass for decent finishers (12.5m)
const EXCELLENT_OPPORTUNITY_CLOSE_RANGE: f32 = 110.0; // Distance for close-range excellent opportunity

// Teammate advantage thresholds (multipliers)
const TEAMMATE_ADVANTAGE_RATIO: f32 = 0.4; // Teammate must be this much closer to prevent shot

impl<'p> ShootingOperationsImpl<'p> {
    pub fn new(ctx: &'p StateProcessingContext<'p>) -> Self {
        ShootingOperationsImpl { ctx }
    }

    /// Expected-goals estimate for a shot taken right now. Mirrors the
    /// xG formula in `handle_shoot_event` so decisions use the same
    /// quality curve the post-hoc stat does. Returns 0..0.9 on a scale
    /// where 0.55 = penalty-spot chance, 0.08 = 20-yard long shot,
    /// <0.04 = hopeless spray. Used as a pre-shot gate so forwards
    /// don't burn cooldowns on low-quality attempts that real players
    /// would skip in favour of a pass.
    pub fn expected_xg(&self) -> f32 {
        let profile = self.shot_profile();
        let d = self.ctx.ball().distance_to_opponent_goal();
        profile.expected_xg(d, self.ctx.player().has_clear_shot())
    }

    /// Build the unified `ShotSkillProfile` for the current player /
    /// shot context. Used by the pre-shot decision gates and by the
    /// in-flight event dispatcher (which builds the profile from raw
    /// inputs because it has no `StateProcessingContext`).
    pub fn shot_profile(&self) -> ShotSkillProfile {
        let player = self.ctx.player;
        let distance = self.ctx.ball().distance_to_opponent_goal();
        let minute = sc::minute_from_ms(self.ctx.context.total_match_time);
        let condition_pct = (player.player_attributes.condition as f32 / 10_000.0).clamp(0.0, 1.0);

        // Pressure counts (5u and 10u).
        let mut pressure_5u: u32 = 0;
        let mut pressure_10u: u32 = 0;
        for (_id, dist) in self.ctx.tick_context.grid.opponents(player.id, 10.0) {
            if dist <= 5.0 {
                pressure_5u += 1;
            }
            pressure_10u += 1;
        }

        let gk_distance = self
            .ctx
            .players()
            .opponents()
            .goalkeeper()
            .next()
            .map(|gk| (gk.position - player.position).magnitude());

        let is_sprinting_or_recent_sprint = self.ctx.in_state_time as f32 > 30.0;

        let inputs = ShotSkillInputs {
            distance,
            minute,
            condition_pct,
            pressure_count_5u: pressure_5u,
            pressure_count_10u: pressure_10u,
            shot_clarity: self.ctx.player().shot_clarity(),
            has_clear_shot: self.ctx.player().has_clear_shot(),
            gk_distance,
            is_sprinting_or_recent_sprint,
            // The man standing over the dead ball is taking that set piece
            // — same rule the event builder classifies by, so the pre-shot
            // gate and the in-flight resolution agree.
            //
            // Deliberately never `Header` here. This profile is what the
            // pre-shot GATES read, and `expected_xg(d, true)` at a gate
            // is the LOCATION value — "is a chance available from here" —
            // not a prediction of the strike that follows. Classifying
            // the gate as a header would cut headed chance SUPPLY (a
            // separate, opposite problem: headers are 2.8% of shots
            // against a real 15-18%), which is not what the strike model
            // is for. The event builder classifies the shot that is
            // actually taken.
            shot_type: (self.ctx.tick_context.ball.set_piece_kicker == Some(self.ctx.player.id))
                .then(|| ShotType::from_restart(self.ctx.tick_context.ball.pass_origin_restart))
                .flatten()
                .unwrap_or(ShotType::FootOpenPlay),
        };

        ShotSkillProfile::from_player(player, &inputs)
    }

    /// Check if player is in shooting range (skill-aware)
    pub fn in_shooting_range(&self) -> bool {
        let distance_to_goal = self.ctx.ball().distance_to_opponent_goal();
        let skills = &self.ctx.player.skills;
        let shooting_skill = skills.technical.finishing / 20.0;
        let long_shot_skill = skills.technical.long_shots / 20.0;

        // Very close range - most players should shoot
        if distance_to_goal <= VERY_CLOSE_RANGE_DISTANCE {
            return shooting_skill >= 0.3; // finishing >= 6
        }

        // Close range shots — need decent finishing ability
        if distance_to_goal <= CLOSE_RANGE_DISTANCE {
            return shooting_skill >= 0.5; // finishing >= 10
        }

        // Medium range shots - requires good finishing
        if distance_to_goal <= OPTIMAL_SHOOTING_DISTANCE {
            return shooting_skill >= 0.6; // finishing >= 12
        }

        // Medium-long range shots — need good long shot ability
        if distance_to_goal <= MEDIUM_RANGE_DISTANCE {
            return long_shot_skill >= 0.65 && shooting_skill >= 0.55;
        }

        // Long range shots — elite players only
        if distance_to_goal <= MAX_SHOOTING_DISTANCE {
            return long_shot_skill >= 0.75 && shooting_skill >= 0.6;
        }

        false
    }

    /// Check for excellent shooting opportunity (clear sight, good distance, no pressure)
    pub fn has_excellent_opportunity(&self) -> bool {
        let distance = self.ctx.ball().distance_to_opponent_goal();
        let clear_shot = self.ctx.player().has_clear_shot();

        // Very close to goal - excellent opportunity if any space
        if distance <= EXCELLENT_OPPORTUNITY_CLOSE_RANGE {
            let low_pressure = !self.ctx.players().opponents().exists(5.0);
            return clear_shot && low_pressure;
        }

        // Medium to optimal range - need good angle too
        if distance > MIN_SHOOTING_DISTANCE && distance <= MEDIUM_RANGE_DISTANCE {
            let low_pressure = !self.ctx.players().opponents().exists(10.0);
            let good_angle = self.has_good_angle();

            return clear_shot && low_pressure && good_angle;
        }

        false
    }

    /// Check shooting angle quality
    pub fn has_good_angle(&self) -> bool {
        let goal_angle = self.ctx.player().goal_angle();
        // Good angle is less than 45 degrees off center
        goal_angle < PI / 4.0
    }

    /// Determine if should shoot instead of looking for pass
    pub fn should_shoot_over_pass(&self) -> bool {
        let distance = self.ctx.ball().distance_to_opponent_goal();
        let has_clear_shot = self.ctx.player().has_clear_shot();
        let skills = &self.ctx.player.skills;
        let confidence = skills.mental.composure / 20.0;
        let finishing = skills.technical.finishing / 20.0;
        let long_shots = skills.technical.long_shots / 20.0;
        let teamwork = skills.mental.teamwork / 20.0;

        // Must have clear shot for any shooting decision
        if !has_clear_shot {
            return false;
        }

        // Signature moves (PPMs): two hard-override traits that reshape the
        // whole decision tree. Only apply in realistic ranges so a 100m
        // "shoots from distance" shot still gets filtered out.
        let player = self.ctx.player;
        let prefers_shot = player.has_trait(PlayerTrait::ShootsFromDistance);
        let prefers_pass = player.has_trait(PlayerTrait::LooksForPassRatherThanAttemptShot);

        // Single scan: count opponents within 8 units (reused below)
        let opponents_within_8 = self
            .ctx
            .tick_context
            .grid
            .opponents(self.ctx.player.id, 8.0)
            .count();

        // Check if heavily marked — prefer pass if 2+ opponents very close
        // (a pass-first trait makes players even less willing to shoot here)
        let heavy_marking_threshold = if prefers_pass { 1 } else { 2 };
        if opponents_within_8 >= heavy_marking_threshold && distance > VERY_CLOSE_RANGE_DISTANCE {
            return false;
        }

        // Very close range - almost always shoot (even pass-first players)
        if distance <= VERY_CLOSE_RANGE_DISTANCE {
            return true;
        }

        // Pass-first players need an extra-clean opportunity before shooting
        // anywhere outside the box.
        let finishing_close_threshold = if prefers_pass { 0.55 } else { 0.4 };
        let finishing_medium_threshold = if prefers_pass { 0.65 } else { 0.5 };

        // Close range - shoot if any finishing ability
        if distance <= SHOOT_OVER_PASS_CLOSE_THRESHOLD && finishing > finishing_close_threshold {
            return true;
        }

        // Check if teammates are in MUCH better positions first
        let opponent_goal_pos = self.ctx.player().opponent_goal_position();
        let better_positioned_teammate = self.ctx.players().teammates().nearby(100.0).any(|t| {
            let t_dist = (t.position - opponent_goal_pos).magnitude();
            t_dist < distance * TEAMMATE_ADVANTAGE_RATIO
        });

        // High teamwork players defer to better-positioned teammates.
        // "Looks for pass" reinforces this; "Shoots from distance" ignores it.
        if better_positioned_teammate && !prefers_shot {
            let deference_threshold = if prefers_pass { 0.45 } else { 0.6 };
            if teamwork > deference_threshold {
                return false;
            }
        }

        // Medium range - shoot if decent skills
        if distance <= SHOOT_OVER_PASS_MEDIUM_THRESHOLD && finishing > finishing_medium_threshold {
            return true;
        }

        // Optimal distance with reasonable ability
        if distance <= OPTIMAL_SHOOTING_DISTANCE && (confidence + finishing) / 2.0 > 0.55 {
            return true;
        }

        // Medium-long range with good long shot skills and no heavy pressure.
        // "Shoots from distance" players lower the long-shot bar significantly
        // and accept a bit more pressure — this is where the PPM most changes
        // match feel (Robben, Lampard, Steven Gerrard-style hits).
        if distance <= MEDIUM_RANGE_DISTANCE
            && ((prefers_shot && long_shots > 0.35 && finishing > 0.35 && opponents_within_8 <= 1)
                || (long_shots > 0.5 && finishing > 0.45 && opponents_within_8 == 0))
        {
            return true;
        }

        // "Shoots from distance" opens the door for genuine long-range attempts
        // in the 80-100 unit bracket if the player has real ability.
        if prefers_shot
            && distance <= MAX_SHOOTING_DISTANCE
            && long_shots > 0.6
            && opponents_within_8 == 0
        {
            return true;
        }

        false
    }

    /// Check if in close range for finishing
    pub fn in_close_range(&self) -> bool {
        let distance = self.ctx.ball().distance_to_opponent_goal();
        (MIN_SHOOTING_DISTANCE..=CLOSE_RANGE_DISTANCE).contains(&distance)
    }

    /// Check if in optimal shooting distance
    pub fn in_optimal_range(&self) -> bool {
        let distance = self.ctx.ball().distance_to_opponent_goal();
        (MIN_SHOOTING_DISTANCE..=OPTIMAL_SHOOTING_DISTANCE).contains(&distance)
    }

    /// Get shooting confidence factor (0.0 - 1.0).
    /// Routes the per-distance shooting composite (close / medium / long)
    /// through the same fatigue + composure curve that drives `expected_xg`
    /// and `ShotQualityEvaluator::skill_factor`.
    pub fn shooting_confidence(&self) -> f32 {
        let distance = self.ctx.ball().distance_to_opponent_goal();
        let minute = sc::minute_from_ms(self.ctx.context.total_match_time);
        let skill_factor = if distance > 100.0 {
            sc::long_shot(self.ctx.player, minute)
        } else if distance > 30.0 {
            sc::shooting_medium(self.ctx.player, minute)
        } else {
            sc::shooting_close(self.ctx.player, minute)
        };

        let distance_factor = self.distance_factor();
        let pressure_factor = self.pressure_factor();

        let base = (skill_factor * distance_factor * pressure_factor).clamp(0.0, 1.0);

        // Trait-flavoured final adjustments
        let player = self.ctx.player;
        let distance = self.ctx.ball().distance_to_opponent_goal();
        let mut adjusted = base;
        if player.has_trait(PlayerTrait::PlacesShots) && distance <= OPTIMAL_SHOOTING_DISTANCE {
            adjusted += 0.05;
        }
        if player.has_trait(PlayerTrait::PowersShots) {
            adjusted += 0.03;
        }
        if player.has_trait(PlayerTrait::ShootsFromDistance) && distance > OPTIMAL_SHOOTING_DISTANCE
        {
            adjusted += 0.08;
        }
        adjusted.clamp(0.0, 1.0)
    }

    /// Get distance factor for shooting confidence (1.0 = optimal, 0.0 = too far/close)
    fn distance_factor(&self) -> f32 {
        let distance = self.ctx.ball().distance_to_opponent_goal();

        if distance < MIN_SHOOTING_DISTANCE {
            return 0.3; // Too close, awkward angle
        }

        if distance <= OPTIMAL_SHOOTING_DISTANCE {
            // Anywhere inside the ideal band a striker is fully
            // confident — the previous linear ramp INVERTED reality
            // (a 2.5m tap-in read as low-confidence, an 11m strike as
            // peak).
            return 1.0;
        }

        if distance <= MAX_SHOOTING_DISTANCE {
            // Beyond optimal - linear decrease
            let beyond_optimal = distance - OPTIMAL_SHOOTING_DISTANCE;
            let range = MAX_SHOOTING_DISTANCE - OPTIMAL_SHOOTING_DISTANCE;
            return 1.0 - (beyond_optimal / range);
        }

        0.0 // Too far
    }

    /// Get pressure factor for shooting confidence (1.0 = no pressure, 0.0 = extreme pressure)
    fn pressure_factor(&self) -> f32 {
        // Single scan at max distance, bucket by distance
        let mut close_opponents = 0;
        let mut medium_opponents = 0;
        for (_id, dist) in self
            .ctx
            .tick_context
            .grid
            .opponents(self.ctx.player.id, 10.0)
        {
            if dist <= 5.0 {
                close_opponents += 1;
            }
            medium_opponents += 1;
        }

        if close_opponents >= 2 {
            return 0.3;
        } else if close_opponents == 1 {
            return 0.6;
        } else if medium_opponents >= 2 {
            return 0.8;
        }

        1.0
    }
}

/// **The header a contest has given a man**, played by where he meets it —
/// the same rule whatever his role, because the man who wins a cross is the
/// one who plays it.
pub struct WonHeader;

impl WonHeader {
    /// Headed range, 15 m: the contest resolves where a delivery descends
    /// through heading height, 12-16 m out, and a header from there is a
    /// real if low-value attempt — the shot pipeline prices it.
    const HEADED_RANGE: f32 = 120.0;

    /// At goal from inside headed range, on the odds of his heading and
    /// jumping — set higher from a corner, which is a jump at a ball aimed
    /// at his head.
    pub fn at_goal(ctx: &StateProcessingContext) -> bool {
        if ctx.ball().distance_to_opponent_goal() > Self::HEADED_RANGE {
            return false;
        }
        let heading = ctx.player.skills.technical.heading / 20.0;
        let jumping = ctx.player.skills.physical.jumping / 20.0;
        let (base, floor) = if ctx.ball().is_team_attacking_corner() {
            (0.62, 0.55)
        } else {
            (0.34, 0.28)
        };
        let p = (base + (heading + jumping) * 0.5 * 0.30).clamp(floor, 0.95);
        ctx.context.rng.unit_f32() < p
    }

    /// Where he goes to meet the header he has won: the spot its delivery
    /// comes down through heading height, which is where a head reaches it.
    /// The ground under the ball's landing is where a boot would, and running
    /// to it backs him away from a ball he can only head. With nothing on
    /// its way to him, or `OF_CROSS_HEAD_ARRIVAL=off`, it is that landing.
    pub fn meeting_point(ctx: &StateProcessingContext) -> Vector3<f32> {
        let ball = &ctx.tick_context.ball;
        let at = ball
            .aerial_delivery_target
            .filter(|_| {
                !MatchContext::cross_head_arrival_off()
                    && ball.aerial_delivery_winner == Some(ctx.player.id)
            })
            .unwrap_or(ctx.tick_context.positions.ball.landing_position);
        Vector3::new(at.x, at.y, 0.0)
    }

    /// The approach every heading state uses: arrive at the meeting point
    /// with a short settling distance, so the jump starts on balance.
    pub fn arrive(ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        Some(
            SteeringBehavior::Arrive {
                target: Self::meeting_point(ctx),
                slowing_distance: 3.0,
            }
            .calculate(ctx.player)
            .velocity,
        )
    }

    /// A header that is not an attempt at goal: a clearance in his own
    /// third, a knock-down anywhere else.
    pub fn glance(ctx: &StateProcessingContext) -> Event {
        let contact = Self::glanced_contact(ctx);
        Event::PlayerEvent(if Self::in_own_third(ctx) {
            PlayerEvent::ClearBall(ctx.player.id, contact)
        } else {
            PlayerEvent::KnockDown(ctx.player.id, contact)
        })
    }

    pub fn in_own_third(ctx: &StateProcessingContext) -> bool {
        let field_width = ctx.context.field_size.width as f32;
        let ball_x = ctx.tick_context.positions.ball.position.x;
        ctx.player
            .side
            .is_some_and(|side| (ball_x - side.own_goal_x(field_width)).abs() <= field_width / 3.0)
    }

    /// Where a header that is not an attempt goes — the glance, the
    /// flick-on, the ball headed across the face and away.
    ///
    /// Direction is sideways-and-on rather than back toward the crosser,
    /// which is what a contact you didn't quite get over actually does,
    /// and it takes the ball out of the six-yard box. A better header of
    /// the ball keeps more control over even his poor contacts, so the
    /// glance travels less far and stays more playable.
    fn glanced_contact(ctx: &StateProcessingContext) -> Vector3<f32> {
        let heading = (ctx.player.skills.technical.heading / 20.0).clamp(0.0, 1.0);
        let forward_x = ctx.player.side.map_or(1.0, |side| side.forward_dir_x());
        let field_height = ctx.context.field_size.height as f32;
        // Glance toward the nearer touchline — away from the goalmouth.
        let away_y = if ctx.player.position.y >= field_height / 2.0 {
            1.0
        } else {
            -1.0
        };
        // A clean striker of the ball glances it 8-10 m; a poor one skews
        // it further and higher.
        let power = 1.5 - heading * 0.4;
        let lift = 0.10 - heading * 0.03;
        Vector3::new(
            -forward_x * power * 0.35 + ctx.context.rng.jitter(0.0, 0.2),
            away_y * power,
            lift.max(0.03),
        )
    }
}
