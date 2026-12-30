use super::Monitor;
use crate::r#match::engine::ball::ball::contest::body::KeeperBody;
use crate::r#match::engine::ball::ball::frame::GoalFrame;
use crate::r#match::engine::ball::ball::motion::SpinModel;
use crate::r#match::engine::ball::ball::{
    AerialReach, KICKABLE_DISTANCE, KeeperResult, MAX_OWNER_TRACK_DISTANCE, PlayerReach, RunOff,
};
use crate::r#match::goalkeepers::states::shared::KeeperAerialClaim;
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::player::state::PlayerState;
use crate::r#match::shared_states::ChallengeKind;
use crate::r#match::{Ball, MatchContext, MatchField, MatchPlayer};
use nalgebra::Vector3;

#[derive(Default, Clone, Copy)]
pub(super) struct Flight {
    pub(super) at: Vector3<f32>,
    velocity: Vector3<f32>,
    spin: Vector3<f32>,
    owner: Option<u32>,
    carried: bool,
    hands: bool,
    pub(super) stopped: bool,
    touch: (u64, Option<u32>),
    release: (u64, Option<u32>),
    keepers: usize,
    shot: bool,
    delivery: Option<u32>,
}

impl Flight {
    pub(super) fn at(b: &Ball) -> Self {
        Self {
            at: b.position,
            velocity: b.velocity,
            spin: b.spin,
            owner: b.current_owner,
            carried: b.is_carried(),
            hands: b.held_in_hands,
            stopped: b.in_net.is_some() || b.awaiting_restart.is_some(),
            touch: (b.last_touch_tick, b.last_touch_player_id),
            release: (b.last_release_tick, b.last_release_player_id),
            keepers: b.keeper_contacts.len(),
            shot: b.cached_shot_target.is_some(),
            delivery: b.aerial_delivery.map(|d| d.winner_id),
        }
    }

    fn actor(self, end: Self) -> Option<u32> {
        if self.release != end.release && end.release.1.is_some() {
            return end.release.1;
        }
        if self.touch != end.touch && end.touch.1.is_some() {
            return end.touch.1;
        }
        // A headed clearance changes the velocity during the ball pass.
        // Its event records the touch after both the player and ball move.
        if self.delivery.is_some() && end.delivery.is_none() && end.owner.is_none() {
            return self.delivery;
        }
        end.owner.or(self.owner)
    }
}

impl Monitor {
    pub(super) fn check_lifecycle(&mut self, b: &Ball) {
        if let Err(rule) = b.check_invariants() {
            self.fail(rule, || {
                format!(
                    "owner={:?} carry={:?} origin={:?} awaiting={} target={:?} previous={:?}",
                    b.current_owner,
                    b.carry_owner,
                    b.pass_origin_restart,
                    b.awaiting_restart.is_some(),
                    b.pass_target_player_id,
                    b.previous_owner
                )
            });
        }
    }

    pub(super) fn check_ball(&mut self, field: &MatchField) {
        let b = &field.ball;
        let speed = Ball::flight_speed(b.velocity) * 12.5;
        let (left, right, top, bottom) = RunOff::ball_bounds(840., 545.);
        self.peak = self.peak.max(b.position.z);
        self.fastest = self.fastest.max(speed);
        if !(left..=right).contains(&b.position.x)
            || !(top..=bottom).contains(&b.position.y)
            || !(0.0..=45.0).contains(&b.position.z)
            || !(0.0..=45.01).contains(&speed)
            || !(0.0..=SpinModel::MAX_SPIN + 1e-5).contains(&b.spin.norm())
        {
            self.fail("ball bounds", || {
                format!(
                    "at={:?} speed={speed} spin={:?} owner={:?} restart={:?}",
                    b.position,
                    b.spin,
                    b.current_owner,
                    b.awaiting_restart.is_some()
                )
            });
        }
        #[cfg(feature = "match-logs")]
        if !b.settled_vz.is_finite() || !b.last_step.iter().all(|v| v.is_finite()) {
            self.fail("ball diagnostics", || {
                format!("step={:?} vz={}", b.last_step, b.settled_vz)
            });
        }
        if !b.pending_pass_error.is_finite()
            || b.pending_pass_error < 0.
            || !(0.0..=1.0).contains(&b.last_shot_xgot)
            || [
                Some(b.start_position),
                Some(b.cached_landing_position),
                Some(b.stall_anchor_pos),
                Some(b.throw_in_spot),
                Some(b.carry_start_position),
                Some(b.last_release_position),
                b.last_boundary_position,
                b.pending_pass_origin,
                b.pending_pass_target,
                b.pending_pass_aim,
                b.pending_restart_station.map(|s| s.1),
                b.pending_set_piece_teleport.map(|s| s.1),
            ]
            .into_iter()
            .flatten()
            .any(|point| !point.iter().all(|v| v.is_finite()))
        {
            self.fail("ball metadata", || {
                format!(
                    "pass error={} xgot={} landing={:?}",
                    b.pending_pass_error, b.last_shot_xgot, b.cached_landing_position
                )
            });
        }
        if let Some(shot) = b.cached_shot_target
            && (b.current_owner.is_some()
                || !shot.goal_line_y.is_finite()
                || !shot.goal_line_z.is_finite()
                || !shot.shooter_threat.is_finite()
                || !shot
                    .struck_from
                    .iter()
                    .chain(shot.seen_from.iter())
                    .all(|v| v.is_finite()))
        {
            self.fail("shot forecast", || format!("{shot:?}"));
        }
        let owner = b.current_owner.and_then(|id| field.get_player(id));
        if (b.current_owner.is_some() && owner.is_none_or(|p| p.off_pitch))
            || (b.held_in_hands
                && (b.throw_in_taker.is_none() || b.throw_in_taker != b.current_owner)
                && owner.is_none_or(|p| !p.tactical_position.current_position.is_goalkeeper()))
        {
            let before = self.flight.owner;
            self.fail("owner", || {
                format!("id={:?} hands={} since={} throw={:?} prev={:?} restart={} at={:?} v={:?} last={:?} anchor={} held before dispatch={before:?}", b.current_owner, b.held_in_hands, b.hands_since_tick, b.throw_in_taker,b.previous_owner,b.awaiting_restart.is_some(),b.position,b.velocity,b.last_touch_player_id,b.stall_anchor_tick)
            });
        }
    }

    /// Advance a separate, unowned ball from exactly the same state. This
    /// includes spin, drag, turf impacts and the swept post/crossbar test.
    /// No player update or game event can affect this reference trajectory.
    fn follows_physics(&mut self, end: Flight, ctx: &MatchContext, moving: bool) -> bool {
        let start = self.flight;
        let b = &mut self.expected;
        b.position = start.at;
        b.velocity = start.velocity;
        b.spin = start.spin;
        if moving {
            b.update_velocity();
            b.apply_movement();
            if b.position != end.at || b.velocity != end.velocity {
                if b.check_goal_frame(&ctx.goal_positions).is_some() && b.velocity == end.velocity {
                    self.frame += 1;
                }
            } else if start.at.z == 0. && start.velocity.z < 0. {
                self.turf += 1;
            }
        }
        let clears_spin = !moving && start.touch != end.touch && end.spin == Vector3::zeros();
        b.position == end.at && b.velocity == end.velocity && (b.spin == end.spin || clears_spin)
    }

    pub(super) fn check_flight(&mut self, field: &MatchField, ctx: &MatchContext, moving: bool) {
        let b = &field.ball;
        let start = self.flight;
        let end = Flight::at(b);
        if start.stopped
            || end.stopped
            || ctx.goal_celebration.is_some()
            || ctx.substitution_break.is_some()
        {
            return;
        }
        if start.carried && end.carried && start.owner == end.owner && start.hands == end.hands {
            // A dribble can slow from friction between touches. It can
            // only turn or accelerate again at the player's feet.
            let before = start.velocity.xy();
            let after = end.velocity.xy();
            if !start.hands
                && (before.perp(&after).abs() > 1e-5
                    || before.dot(&after) < -1e-5
                    || after.norm_squared() > before.norm_squared() + 1e-5
                    || end.velocity.z > start.velocity.z.max(0.) + 1e-5)
                && let Some(p) = start.owner.and_then(|id| field.get_player(id))
                && (start.at.z > Ball::DECK || !Ball::at_feet(start.at, p.position))
            {
                self.fail("remote dribble", || {
                    format!(
                        "{} {:?} ball={:?} {:?}->{:?}",
                        p.id, p.position, start.at, start.velocity, end.velocity
                    )
                });
            }
            return;
        }
        if self.follows_physics(end, ctx, moving) {
            self.free += u64::from(moving);
            return;
        }

        let keeper = b
            .keeper_contacts
            .iter()
            .skip(if moving { 0 } else { start.keepers })
            .find(|c| !matches!(c.result, KeeperResult::Miss | KeeperResult::Lost));
        let id = keeper.map(|c| c.id).or_else(|| start.actor(end));
        let actor = id.and_then(|id| field.get_player(id));
        let at = keeper.map_or(start.at, |c| c.centre);
        if let Some(player) = actor
            && Self::reachable(
                player,
                at,
                keeper.map(|c| c.result),
                start,
                end,
                self.expected.velocity,
            )
        {
            self.contacts += 1;
            if player.tactical_position.current_position.is_goalkeeper() {
                self.keeper += 1;
            } else if at.z > AerialReach::HEAD + GoalFrame::BALL_RADIUS {
                self.headers += 1;
            }
            return;
        }
        let rule = if actor.is_none() {
            "unattributed change"
        } else if at.z > AerialReach::VOLLEY {
            "high contact"
        } else {
            "distant contact"
        };
        self.fail(rule, || format!("moving={moving} at={at:.3?} v={:.3?}->{:.3?} end={:.3?} player={id:?} pose={:?} owner={:?}->{:?} touch={:?}->{:?} release={:?}->{:?} keeper={keeper:?}",
            start.velocity,end.velocity,end.at,actor.map(|p| (p.state,p.staged_challenge,p.position,p.height,(at-p.position).xy().norm())),
            start.owner,end.owner,start.touch,end.touch,start.release,end.release));
    }

    fn reachable(
        p: &MatchPlayer,
        at: Vector3<f32>,
        keeper: Option<KeeperResult>,
        start: Flight,
        end: Flight,
        step: Vector3<f32>,
    ) -> bool {
        if p.off_pitch {
            return false;
        }
        let gap = (p.position - at).xy().norm();
        if keeper.is_none() && p.state == PlayerState::Goalkeeper(GoalkeeperState::Punching) {
            return KeeperAerialClaim::within_reach(p, at);
        }
        if p.tactical_position.current_position.is_goalkeeper()
            && (keeper.is_some() || start.hands || end.hands)
        {
            if start.shot
                && matches!(
                    keeper,
                    Some(
                        KeeperResult::Catch
                            | KeeperResult::Parry
                            | KeeperResult::Tip
                            | KeeperResult::Spill
                    )
                )
                && !KeeperBody::reaches_shot(p, start.at, step)
            {
                return false;
            }
            return gap <= 20.0 && at.z <= KeeperAerialClaim::standing_ceiling() + p.height;
        }
        if at.z > AerialReach::VOLLEY {
            return gap <= PlayerReach::HEAD_REACH
                && at.z <= PlayerReach::ceiling(p)
                && at.z <= AerialReach::HEAD + p.height + GoalFrame::BALL_RADIUS;
        }
        let tackle = start.owner.is_some()
            && start.owner != Some(p.id)
            && p.staged_challenge == Some(ChallengeKind::Slide);
        gap <= if tackle {
            MAX_OWNER_TRACK_DISTANCE
        } else {
            KICKABLE_DISTANCE
        }
    }
}
