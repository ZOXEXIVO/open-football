//! Out-of-play resolution: goals, over-the-bar goal kicks, and wide-of-goal
//! corner / goal kick decisions. The wide-of-goal flow stages the
//! set-piece teleport via `pending_set_piece_teleport`, since the ball
//! cannot move other players itself.
//!
//! Decide the crossing and the restart law before attributing the goal.
//! Neither a delivery label nor a missing player record affects the score.

use crate::r#match::PassOriginRestart;
use crate::r#match::ball::events::{BallEvent, BallGoalEventMetadata, GoalSide};
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::arrival_diag::ShotTiming;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::block_diag::PassBlockCensus;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::delivery_diag::DeliveryCensus;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::frame_trace::FrameTrace;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::knock_diag::KnockEnd;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::GOAL_REJECTED;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::SHOT_OVER;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::SHOT_WIDE;
use crate::r#match::engine::ball::ball::runoff::ExitAxis;
use crate::r#match::engine::ball::ball::{AwaitedRestart, Ball, CornerWalk, RestartQuiet, RunOff};
use crate::r#match::engine::corner_shape::{CornerShape, CornerShapeHold};
use crate::r#match::engine::goal::GOAL_WIDTH;
use crate::r#match::engine::officiating::restart_plan::{RestartDuty, RestartPlan};
use crate::r#match::engine::set_pieces::CornerRoutine;
use crate::r#match::engine::set_pieces::SetPieces;
use crate::r#match::events::EventCollection;
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::{MatchContext, MatchPlayer, PlayerSide};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::CORNERS_AWARDED;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::PASS_BLOCK_BEHIND_FIRED;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::{EndlineCensus, RestartCensus};
#[cfg(feature = "match-logs")]
use crate::time_band_diag::GOALS_BY_DIST;
#[cfg(feature = "match-logs")]
use crate::time_band_diag::TimeBandDiag;
use nalgebra::Vector3;
use std::cmp::Ordering;
#[cfg(feature = "match-logs")]
use std::sync::atomic;

/// Missing attribution leaves the team goal intact.
#[derive(Default)]
struct GoalCredit {
    scorer: Option<u32>,
    own_goal: bool,
}

/// Where a corner is taken from, where the ball died, and whether it is
/// still running out behind the goal.
#[derive(Clone, Copy)]
struct CornerSetup {
    field_width: f32,
    field_height: f32,
    arc: Vector3<f32>,
    died_at: Vector3<f32>,
    walked: bool,
    runs_out: bool,
}

impl Ball {
    /// Aerial match-up for a delivery into the box, as a 0..1 score where
    /// 0.5 is parity, >0.5 means the attacking side has the better heads.
    ///
    /// Reads the three best aerial threats against the three best aerial
    /// defenders rather than averaging the whole XI — a corner is contested
    /// by the big men who go up for it, and averaging in eight players who
    /// will never jump reports every side as identically average, which is
    /// what makes a routine chooser fed by it pick the same routine forever.
    fn box_aerial_advantage(
        players: &[MatchPlayer],
        attacking_side: PlayerSide,
        minute: u32,
    ) -> f32 {
        let mut att: Vec<f32> = Vec::with_capacity(10);
        let mut def: Vec<f32> = Vec::with_capacity(10);
        for p in players {
            if p.off_pitch || p.tactical_position.current_position.is_goalkeeper() {
                continue;
            }
            match p.side {
                Some(s) if s == attacking_side => att.push(sc::aerial_outfield_attacker(p, minute)),
                Some(_) => def.push(sc::aerial_outfield_defender(p, minute)),
                None => {}
            }
        }
        let best_three = |mut v: Vec<f32>| -> f32 {
            if v.is_empty() {
                return 0.5;
            }
            v.sort_by(|a, b| b.partial_cmp(a).unwrap_or(Ordering::Equal));
            let n = v.len().min(3);
            v.iter().take(n).sum::<f32>() / n as f32
        };
        (0.5 + (best_three(att) - best_three(def))).clamp(0.0, 1.0)
    }

    // `pub(crate)` rather than `pub(super)` so the goal / celebration
    // integration tests can drive a goal directly. The alternative is
    // standing up a full `GameTickContext` to reach it through `update`,
    // which tests the tick orchestration rather than the goal.
    pub(crate) fn check_goal(&mut self, context: &MatchContext, result: &mut EventCollection) {
        if self.goal_scored || self.in_net.is_some() || self.awaiting_restart.is_some() {
            return;
        }
        let Some(goal_side) = context.goal_positions.is_goal(self.position) else {
            return;
        };
        let conceding = goal_side.conceding_side();
        if !self.can_score_directly(conceding, context) {
            // The endline resolver awards a goal kick or corner by last touch.
            #[cfg(feature = "match-logs")]
            {
                GOAL_REJECTED.fetch_add(1, atomic::Ordering::Relaxed);
                self.note_goal_line_crossing(conceding, DeliveryCensus::REFUSED, context);
            }
            return;
        }
        let GoalCredit { scorer, own_goal } = self.credit_by_the_last_touch(conceding, context);
        let assist_player_id = scorer.filter(|_| !own_goal).and_then(|id| {
            let team = context.players.by_id(id)?.team_id;
            self.assist_for_goal(id, team, context.current_tick())
        });
        result.add_ball_event(BallEvent::Goal(BallGoalEventMetadata {
            side: goal_side,
            goalscorer_player_id: scorer,
            assist_player_id,
            auto_goal: own_goal,
        }));
        #[cfg(feature = "match-logs")]
        {
            self.note_goal_line_crossing(
                conceding,
                if own_goal {
                    DeliveryCensus::OWN_GOAL
                } else {
                    DeliveryCensus::CREDITED_TO_ATTACKER
                },
                context,
            );
            if !own_goal && self.last_shot_struck_dist > 0.0 {
                let band = TimeBandDiag::band_for_distance(self.last_shot_struck_dist);
                GOALS_BY_DIST[band].fetch_add(1, atomic::Ordering::Relaxed);
            }
            FrameTrace::note(format!(
                "check_goal: GOAL ({goal_side:?}) scorer {scorer:?}"
            ));
            self.close_keeper_knock(KnockEnd::OutOfPlay);
            if let Some(buckets) = self.shot_timing.take() {
                ShotTiming::note_goal(buckets);
            }
        }
        self.enter_net(goal_side, scorer, own_goal);
        self.kickoff_team_side = Some(conceding);
        self.goal_scored = true;
    }

    fn can_score_directly(&self, conceding: PlayerSide, context: &MatchContext) -> bool {
        let Some((origin, taker)) = self.direct_restart else {
            return true;
        };
        !matches!(
            origin,
            PassOriginRestart::ThrowIn
                | PassOriginRestart::IndirectFreeKick
                | PassOriginRestart::DropBall
        ) && context.players.by_id(taker).and_then(|p| p.side) != Some(conceding)
    }

    fn credit_by_the_last_touch(
        &self,
        conceding: PlayerSide,
        context: &MatchContext,
    ) -> GoalCredit {
        let Some(toucher) = self
            .last_touch_player_id
            .or(self.current_owner)
            .or(self.previous_owner)
            .and_then(|id| context.players.by_id(id))
        else {
            return GoalCredit::default();
        };
        let own_goal = toucher.side == Some(conceding);
        if own_goal
            && let Some(met) = self.shot_met
            && met.on_frame
        {
            return GoalCredit {
                scorer: context.players.by_id(met.shooter).map(|p| p.id),
                own_goal: false,
            };
        }
        GoalCredit {
            scorer: Some(toucher.id),
            own_goal,
        }
    }

    /// Retrieval follows the ball into the run-off. The subsequent kick
    /// stays inside the goal area, including its lines, at either end.
    fn goal_kick_spot(&self, side: GoalSide, exit_y: f32) -> Vector3<f32> {
        let centre = self.field_height * 0.5;
        let inset = if (exit_y - centre).abs() <= GOAL_WIDTH {
            Self::GOAL_AREA_DEPTH
        } else {
            AwaitedRestart::SPOT_INSET
        };
        let x = match side {
            GoalSide::Home => inset,
            GoalSide::Away => self.field_width - inset,
        };
        self.goal_area_point(Vector3::new(x, exit_y, 0.0))
    }

    const GOAL_AREA_DEPTH: f32 = 5.5 * 8.0;

    pub(crate) fn goal_area_point(&self, point: Vector3<f32>) -> Vector3<f32> {
        let half = GOAL_WIDTH + Self::GOAL_AREA_DEPTH;
        let centre = self.field_height * 0.5;
        let x = if point.x < self.field_width * 0.5 {
            point.x.clamp(0.0, Self::GOAL_AREA_DEPTH)
        } else {
            point
                .x
                .clamp(self.field_width - Self::GOAL_AREA_DEPTH, self.field_width)
        };
        Vector3::new(x, point.y.clamp(centre - half, centre + half), 0.0)
    }

    /// Award a goal kick to `gk_id` — **without handing him the ball.**
    ///
    /// The two things this used to do are the two halves of the report
    /// *"a player shoots and misses and the ball instantly ends up in the
    /// hands of a prone or falling goalkeeper"*. It wrote the ball onto
    /// the goal-kick spot and made the keeper its owner on the same tick,
    /// and then staged `pending_set_piece_teleport` to put HIM on the ball
    /// as well. Traced on a shot that went 84 cm wide of the post
    /// (`dev_match gather`): the ball jumped 50 units — 6.3 m — from
    /// beside the post into the six-yard box in one tick, the keeper went
    /// with it while still airborne from a dive, and two ticks later it
    /// was in his gloves without him ever having moved a step for it.
    ///
    /// A goal kick is a DEAD BALL, so it waits for him. Same
    /// [`AwaitedRestart`] the throw-in has used since it stopped
    /// teleporting its thrower: he is sent for it with `TakeMe`, walks
    /// there under ordinary AI and ordinary stamina, and takes possession
    /// when he arrives. From there `GoalkeeperHoldingState` already
    /// carries it out towards the edge of the area and picks the
    /// distribution, which is the "get up, go and get it, kick it away
    /// from the goal" the report asks for.
    ///
    /// `spot` differs between the two callers and the difference is real:
    /// see each of them.
    fn award_goal_kick(
        &mut self,
        gk_id: u32,
        spot: Vector3<f32>,
        runs_out: bool,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        // How far he has to come. Read BEFORE anything is mutated, and used
        // for real — it sets how long the ball waits for him.
        let walk = players
            .iter()
            .find(|p| p.id == gk_id)
            .map(|p| (p.position - spot).magnitude())
            .unwrap_or(0.0);
        #[cfg(feature = "match-logs")]
        self.note_goal_kick_end();
        #[cfg(feature = "match-logs")]
        RestartCensus::note_goal_kick(walk);

        // **Nothing is written at all when the ball runs out.** It has
        // just crossed the byline and it goes on going — behind the goal,
        // across the run-off, until the hoardings stop it — and the keeper
        // fetches it from there and brings it back to `spot`. That is the
        // reported *"the ball must go beyond the goal, and the goalkeeper
        // must put it into play"*. See [`RunOff`];
        // `OF_RUN_OUT=off` restores the snap below.
        //
        // Switched off — or refused by the caller, which is the ball that
        // crossed BETWEEN THE POSTS and hit the netting — only the
        // horizontal axes are written. `tick_awaited_restart` settles the
        // height at 10 cm a tick, which matters for the over-the-bar
        // caller: its ball is three metres up when the restart is awarded,
        // and writing `spot.z` in here would drop it to the grass in a
        // single tick — the same teleport, on the axis where it always
        // shows.
        if !runs_out {
            self.position.x = spot.x;
            self.position.y = spot.y;
            self.velocity = Vector3::zeros();
            self.spin = Vector3::zeros();
        }

        // Out of play and NOBODY'S. Ownership is what `move_to` tracks the
        // ball by, so granting it here is what dragged the ball across the
        // grass into whoever held it.
        self.previous_owner = self.current_owner;
        self.current_owner = None;
        self.ownership_duration = 0;
        self.claim_cooldown = 0;
        self.flags.in_flight_state = 0;
        self.pass_target_player_id = None;
        self.recent_passers.clear();
        // The shot ended out of play. Left armed, `gk_clearing_shot` books
        // the keeper's eventual clearance as a save for a shot that never
        // reached him — see the note in `try_save_shot`.
        self.cached_shot_target = None;
        // Dead ball: drop every open-play window in one place so a pass
        // that was live when the ball went out cannot survive the restart.
        self.clear_open_play_metadata();
        self.pass_origin_restart = PassOriginRestart::GoalKick;
        self.offside_snapshot = None;
        // A carry that was still running ends HERE, not on the tick play
        // resumes — the whole ball update is skipped while the restart
        // waits. Same reason `check_throw_in` does it.
        self.tick_carry_tracker(events);

        #[cfg(feature = "match-logs")]
        if runs_out {
            RestartCensus::note_run_out_begun();
        }
        self.awaiting_restart = Some(AwaitedRestart {
            // `spot` follows the ball out and is latched when it stops;
            // `take_from` is the goal-area point the kick is taken from and
            // is fixed here. See `AwaitedRestart::take_from`.
            take_from: runs_out.then_some(spot),
            settled: !runs_out,
            carrying: false,
            taker_id: gk_id,
            spot: if runs_out { self.position } else { spot },
            origin: PassOriginRestart::GoalKick,
            awarded_tick: context.current_tick(),
            // The keeper is not chosen for being near it — see
            // `AwaitedRestart::patience_ticks`. Recomputed against the real
            // distance once the ball comes to rest, because until it does
            // this is measured against a spot the ball is not on.
            patience_ticks: AwaitedRestart::patience_for(walk),
            settled_tick: None,
            hold: None,
            quiet: RestartQuiet::default(),
        });
        events.add_ball_event(BallEvent::TakeMe(gk_id));
    }

    /// A keeper held the ball past the count: the corner goes to the side
    /// attacking his goal, taken from the flag on the side the ball is.
    pub fn concede_corner_for_holding(
        &mut self,
        keeper_id: u32,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        let Some(keeper_side) = players
            .iter()
            .find(|p| p.id == keeper_id)
            .and_then(|p| p.side)
        else {
            return;
        };
        let (side, attacking_side) = match keeper_side {
            PlayerSide::Left => (GoalSide::Home, PlayerSide::Right),
            PlayerSide::Right => (GoalSide::Away, PlayerSide::Left),
        };
        self.current_owner = None;
        self.held_in_hands = false;
        self.velocity = Vector3::zeros();
        self.award_corner(side, attacking_side, false, context, players, events);
    }

    /// Award a corner to `attacking_side` off a ball that has crossed the
    /// byline at the `side` end — the ball dies where it went out, the
    /// taker fetches it and carries it to the arc, both sides walk into
    /// shape. Returns `false` when the attacking side has nobody to take
    /// it, so the caller falls back to a goal kick.
    ///
    /// One body for two doors. `check_wide_of_goal` has always owned this
    /// — a ball wide of the post, last touched by a defender — and
    /// `check_over_goal` now walks through it too: a shot the keeper tips
    /// OVER THE BAR crosses between the posts above the crossbar, which
    /// that resolver used to answer with an unconditional goal kick.
    /// `outside_posts` is whether the ball has anywhere to run out to
    /// (over the bar it does — it clears the netting, same as the skied
    /// shot); between the posts under the bar it has hit the net.
    fn award_corner(
        &mut self,
        side: GoalSide,
        attacking_side: PlayerSide,
        outside_posts: bool,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) -> bool {
        let setup = self.corner_setup(side, outside_posts, context);
        let at_top = setup.arc.y < setup.field_height * 0.5;
        let duty = if at_top == (attacking_side == PlayerSide::Left) {
            RestartDuty::LeftCorner
        } else {
            RestartDuty::RightCorner
        };
        let Some(taker) = RestartPlan::choose(players, attacking_side, duty) else {
            return false;
        };
        self.stage_corner(setup, taker, attacking_side, context, players, events);
        true
    }

    /// Where the corner is taken from, where the ball died, and whether it
    /// is still running out there.
    fn corner_setup(
        &self,
        side: GoalSide,
        outside_posts: bool,
        context: &MatchContext,
    ) -> CornerSetup {
        let field_width = context.field_size.width as f32;
        // Attacking team gets a corner. Place ball at the nearest corner
        // flag and hand it to the attacking team's best corner taker.
        //
        // ⚠ **The inset is `SPOT_INSET`, not 2 u, and the difference
        // is what made the walked corner fail.**
        //
        // `AwaitedRestart::SPOT_INSET` was raised from 2 u to 6 u
        // precisely because a taker steered to a point 2 u inside the
        // line comes to rest around a unit the WRONG side of it —
        // `SteeringBehavior::Arrive` stops braking 3 u short, in
        // whatever direction he approached from — and the arrival gate
        // then refuses a restart taken off the pitch. The corner was
        // the one restart that kept its own hard-coded 2 u, on BOTH
        // axes, which put its spot exactly on `IN_PLAY_CLEARANCE`: the
        // taker could only pass the gate by standing strictly inside a
        // point that was already the minimum.
        //
        // Measured, `OF_CORNER_WALK=on` over 60 matches at level 14:
        // **6.98 corner legs a match timed out with a mean of 0.3 m
        // still to go** — a man standing on the arc being told he had
        // not arrived, and taking the backstop teleport for it. That
        // is the "44% of corners never complete the fetch" the walk was
        // switched off over, and it was never a walking problem.
        let inset = AwaitedRestart::SPOT_INSET;
        let corner_x = match side {
            GoalSide::Home => inset,
            GoalSide::Away => field_width - inset,
        };
        let field_height = context.field_size.height as f32;
        // Pick the near corner from where the ball CROSSED the byline,
        // not from where the move that carried it over left it — and
        // once it runs on behind the goal the two are metres apart, so
        // a ball that went out a yard from the flag could be given the
        // far corner. See `Ball::line_crossing`.
        let byline = match side {
            GoalSide::Home => 0.0,
            GoalSide::Away => field_width,
        };
        let exit_y = self
            .line_crossing(ExitAxis::Endline, byline)
            .map(|p| p.y)
            .unwrap_or(self.position.y);
        let near_top = exit_y < field_height * 0.5;
        let corner_y = if near_top {
            inset
        } else {
            field_height - inset
        };
        // **The ball dies where it went out and the taker comes to get
        // it**, exactly as it does for a throw-in or a goal kick — and
        // then, because a corner is the one restart NOT taken from where
        // the ball died, he carries it to the arc. See
        // [`AwaitedRestart::take_from`]; the two legs are what removes the
        // 27.5 m the ball used to jump.
        let walked = CornerWalk::armed();
        let arc = Vector3::new(corner_x, corner_y, 0.0);
        // ⚠ **The run-out is tied to the WALK, not to `RunOff` alone.**
        // With `OF_CORNER_WALK` off — the default — the ball is placed on
        // the arc on this tick and the taker is put on it, so letting it
        // run out behind the goal first would only make the teleport that
        // follows longer and more visible. The two switches have to agree.
        // …and `outside_posts` for the same reason the goal-kick branch
        // below carries it: a ball that crossed BETWEEN THE POSTS has hit
        // the net, so it has nowhere to run out to, and letting it roll on
        // would draw it through the mesh and out the back of the stadium.
        let runs_out = walked && RunOff::armed() && outside_posts;
        let died_at = if runs_out {
            self.position
        } else {
            Vector3::new(
                self.position.x.clamp(2.0, field_width - 2.0),
                self.position.y.clamp(2.0, field_height - 2.0),
                0.0,
            )
        };
        CornerSetup {
            field_width,
            field_height,
            arc,
            died_at,
            walked,
            runs_out,
        }
    }

    /// Put the ball where the corner leaves it, take it off whoever had it,
    /// and choose the routine.
    fn stage_corner(
        &mut self,
        setup: CornerSetup,
        taker: &MatchPlayer,
        attacking_side: PlayerSide,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        let CornerSetup {
            arc,
            died_at,
            walked,
            runs_out,
            ..
        } = setup;
        let taker_id = taker.id;
        #[cfg(feature = "match-logs")]
        self.note_corner_source(players);
        #[cfg(feature = "match-logs")]
        FrameTrace::note(format!(
            "award_corner: CORNER, ball ({:.1}, {:.1}, {:.2}) dies there; taker {taker_id} fetches it and carries it to ({:.1}, {:.1})",
            self.position.x, self.position.y, self.position.z, arc.x, arc.y
        ));
        if !runs_out {
            let rest = if walked { died_at } else { arc };
            self.position.x = rest.x;
            self.position.y = rest.y;
            if !walked {
                self.position.z = 0.0;
            }
            self.velocity = Vector3::zeros();
            self.spin = Vector3::zeros();
        }

        // Out of play, and NOBODY'S — the whole point. Handing the
        // taker the ball on the tick it went behind is what let
        // `MidfielderCrossingState` deliver it 50 ms later, from a
        // flag the ball had teleported to and a man who had been
        // teleported after it.
        self.previous_owner = self.current_owner;
        self.current_owner = if walked { None } else { Some(taker_id) };
        self.ownership_duration = 0;
        self.claim_cooldown = if walked { 0 } else { 30 };
        self.flags.in_flight_state = if walked { 0 } else { 30 };
        self.pass_target_player_id = None;
        self.recent_passers.clear();
        // Same as goal-kick restart: clear stale shot target so
        // the eventual clearance/distribution doesn't false-credit
        // a phantom save (see check_over_goal for the full bug
        // explanation).
        self.cached_shot_target = None;
        // Dead ball: drop every open-play window in one place so a
        // pass that was live when the ball went out cannot survive the
        // restart and swallow the restart pass.
        self.clear_open_play_metadata();
        self.pass_origin_restart = PassOriginRestart::Corner;
        // A carry that was still running ends HERE, at the byline —
        // same reason as the goal kick and the throw-in: the whole
        // ball update is skipped for the seconds the restart waits.
        self.tick_carry_tracker(events);

        self.arm_corner_restart(setup, taker, attacking_side, context, players, events);
    }

    /// Pick the routine and put the taker and both sides on their stations.
    fn arm_corner_restart(
        &mut self,
        setup: CornerSetup,
        taker: &MatchPlayer,
        attacking_side: PlayerSide,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        let CornerSetup {
            field_width,
            field_height,
            arc,
            died_at,
            walked,
            runs_out,
        } = setup;
        let taker_id = taker.id;
        let taker_team = taker.team_id;
        let minute = (context.total_match_time / 60_000) as u32;
        let chosen_routine =
            Self::choose_corner_routine(taker, attacking_side, minute, context, players);
        self.pending_corner_routine = Some(chosen_routine);
        // Stamp the taker's delivery quality so `resolve_corner_contest`
        // can weigh the ball that actually arrives. Without it the
        // contest reads only the two aerial duellists and the keeper —
        // an elite dead-ball specialist and a centre-half hitting the
        // first man produced identical corners.
        #[cfg(feature = "match-logs")]
        {
            use crate::r#match::engine::set_pieces::CornerRoutine;
            #[cfg(feature = "match-logs")]
            use crate::mid_run_diag::SetPieceDiag;
            use std::sync::atomic::Ordering;
            CORNERS_AWARDED.fetch_add(1, Ordering::Relaxed);
            let slot = match chosen_routine {
                CornerRoutine::NearPost => 0,
                CornerRoutine::PenaltySpot => 1,
                CornerRoutine::FarPost => 2,
                CornerRoutine::Short => 3,
                CornerRoutine::EdgeCutback => 4,
            };
            SetPieceDiag::note_corner(slot, sc::set_piece_delivery(taker, minute));
        }
        self.offside_snapshot = None;

        // Dead-ball set-up. In real football both sides spend the
        // thirty-to-sixty-second stoppage walking into a shape: the
        // defending side brings ten men back, the attacking side
        // loads the box and leaves a short option by the flag.
        // Until the corner started waiting for its taker there was
        // no stoppage here at all — the cross was struck 50 ms
        // after the award — so the shape had to be WRITTEN, and
        // before that it was simply whatever open-play positions
        // the twenty-two were standing in when the ball went
        // behind. After a counter that ended with a defender
        // hooking it out, that routinely meant the DEFENDING SIDE
        // HAD NOBODY BUT THE KEEPER IN ITS OWN BOX.
        //
        // The fetch and the carry are that stoppage, so the plan is
        // now a set of stations both sides WALK to under
        // `SetPieceHold`. `CornerShape::plan` still owns the geometry
        // and the who-stands-where, and the engine still drains it
        // in `apply_pending_set_piece_teleport` — that layer simply
        // stopped writing the positions.
        // ⚠ The plan is laid out around the ARC, not around the
        // ball: the ball is still on the byline where it went out
        // and will be for several seconds, and a near-post station
        // measured from there is in the wrong place by as much as
        // the teleport this replaces.
        self.pending_corner_teleports = CornerShape::plan(
            players,
            attacking_side,
            taker_id,
            self.corner_goal_x(arc),
            arc,
            field_width,
            field_height,
        );
        // The aerial contest is armed when the kick becomes
        // takeable, not at the award: `resolve_corner_contest`
        // fires on the first airborne ownerless tick with a live
        // `Corner` origin, and a walked corner spends its whole
        // set-up ownerless.
        self.corner_shape = Some(CornerShapeHold {
            armed_tick: self.current_tick_cached,
            live_tick: (!walked).then_some(self.current_tick_cached),
            taker_id,
        });

        if walked {
            let fetch = (taker.position - died_at).magnitude();
            #[cfg(feature = "match-logs")]
            RestartCensus::note_corner_walk(fetch, (died_at - arc).magnitude());
            #[cfg(feature = "match-logs")]
            if runs_out {
                RestartCensus::note_run_out_begun();
            }
            self.awaiting_restart = Some(AwaitedRestart {
                taker_id,
                spot: died_at,
                take_from: Some(arc),
                carrying: false,
                settled: !runs_out,
                origin: PassOriginRestart::Corner,
                awarded_tick: context.current_tick(),
                patience_ticks: AwaitedRestart::patience_for(fetch),
                settled_tick: None,
                hold: None,
                quiet: RestartQuiet::default(),
            });
            events.add_ball_event(BallEvent::TakeMe(taker_id));
        } else {
            // `OF_CORNER_WALK=off`: the ball is already on the arc,
            // the taker owns it, and he is teleported onto it so
            // `move_to`'s distance check does not null the
            // ownership on the next tick.
            self.record_touch(taker_id, taker_team, self.current_tick_cached, true);
            self.pending_set_piece_teleport = Some((taker_id, self.position));
            events.add_ball_event(BallEvent::Claimed(taker_id));
        }
    }

    /// The five routine scores, sampled once — the corner is a single
    /// opportunity and the routine is decided once, standing over it.
    fn choose_corner_routine(
        taker: &MatchPlayer,
        attacking_side: PlayerSide,
        minute: u32,
        context: &MatchContext,
        players: &[MatchPlayer],
    ) -> CornerRoutine {
        let taker_team = taker.team_id;
        let is_home_attacking = taker_team == context.field_home_team_id;
        let (att_goals, def_goals) = if is_home_attacking {
            (context.score.home_team.get(), context.score.away_team.get())
        } else {
            (context.score.away_team.get(), context.score.home_team.get())
        };
        let late = minute >= 70;
        let chasing_late = late && att_goals < def_goals;
        let protecting_lead = late && att_goals > def_goals;

        let aerial_advantage = Ball::box_aerial_advantage(players, attacking_side, minute);
        let gk_aerial = players
            .iter()
            .find(|p| {
                p.side != Some(attacking_side)
                    && p.tactical_position.current_position.is_goalkeeper()
            })
            .map(|gk| {
                ((gk.skills.goalkeeping.command_of_area * 0.55
                    + gk.skills.goalkeeping.aerial_reach * 0.45)
                    / 20.0)
                    .clamp(0.0, 1.0)
            })
            .unwrap_or(0.5);

        let mut scores = SetPieces::score_corner_routines(
            sc::n(taker.skills.technical.corners),
            sc::n(taker.skills.technical.crossing),
            aerial_advantage,
            gk_aerial,
            chasing_late,
            protecting_lead,
            &context.environment,
        );
        scores.short *= taker.restarts.short_weight();
        // One draw, at the award. `pick_corner_routine` samples the five
        // scores rather than maximising over them; see its note.
        SetPieces::pick_corner_routine(
            &scores,
            &context.set_piece_history,
            is_home_attacking,
            context.rng.unit_f32(),
        )
    }

    /// The goal the corner is attacking, from the arc's own x.
    fn corner_goal_x(&self, arc: Vector3<f32>) -> f32 {
        if arc.x < self.field_width * 0.5 {
            0.0
        } else {
            self.field_width
        }
    }

    /// Ball crossed goal line within goal width but above crossbar — goal kick.
    /// Place ball near the 6-yard box and give it to the defending goalkeeper.
    // `pub(crate)` for the same reason as `check_wide_of_goal` below.
    pub(crate) fn check_over_goal(
        &mut self,
        context: &mut MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        // A ball already in the goal is not a ball going out of play — see
        // `Ball::in_net`. Without this, one settling against the roof
        // netting reads as a skied shot and awards a goal kick.
        //
        // Nor is one that has ALREADY been put out of play and is running
        // out behind the goal: it is over the byline and above the bar for
        // the whole run-out, so this would re-award the same goal kick on
        // every tick of it and reset the patience clock each time.
        if self.goal_scored || self.in_net.is_some() || self.awaiting_restart.is_some() {
            return;
        }

        // Nor a ball somebody is holding — see `check_wide_of_goal`. It
        // cannot reach `is_over_goal` today (a carried ball rides at
        // 1.15 m and the bar is at 2.44) but the rule is the same one and
        // stating it here costs a branch.
        if self.current_owner.is_some() {
            return;
        }

        let over_side = match context.goal_positions.is_over_goal(self.position) {
            Some(side) => side,
            None => return,
        };

        #[cfg(feature = "match-logs")]
        if self.cached_shot_target.is_some() {
            SHOT_OVER.fetch_add(1, atomic::Ordering::Relaxed);
        }

        // Determine which side's goalkeeper defends this goal
        // GoalSide::Home = left goal (x=0) → defended by PlayerSide::Left
        // GoalSide::Away = right goal (x=field_width) → defended by PlayerSide::Right
        let defending_side = match over_side {
            GoalSide::Home => PlayerSide::Left,
            GoalSide::Away => PlayerSide::Right,
        };

        // **Tipped over by the defending side: a corner, not a goal kick.**
        //
        // This resolver awarded a goal kick unconditionally, and for as
        // long as it existed that was right by accident: no save outcome
        // could send the ball UPWARD (both parry branches wrote
        // `velocity.z = 0`), so the only ball that ever crossed above the
        // bar between the posts was a skied shot, which IS a goal kick.
        // The tip over the bar (`SaveModel::tip_over_velocity`) is the
        // first thing to put a defender's touch on a ball leaving the
        // pitch up here — and a keeper who has just made the most
        // recognisable save in the sport was being rewarded with a goal
        // kick against the side he made it against. Same last-toucher
        // test `check_wide_of_goal` has always used, and the same award.
        let last_toucher_side: Option<PlayerSide> = self
            .last_touch_player_id
            .or(self.previous_owner)
            .or(self.current_owner)
            .and_then(|pid| players.iter().find(|p| p.id == pid))
            .and_then(|p| p.side);
        if last_toucher_side == Some(defending_side) {
            let attacking_side = match defending_side {
                PlayerSide::Left => PlayerSide::Right,
                PlayerSide::Right => PlayerSide::Left,
            };
            #[cfg(feature = "match-logs")]
            FrameTrace::note(format!(
                "check_over_goal: over the bar at ({:.1}, {:.1}, {:.2}) off the DEFENDING side -> corner",
                self.position.x, self.position.y, self.position.z
            ));
            // Over the bar the ball has somewhere to run out to — it
            // clears the netting, exactly as the skied shot below does —
            // so it is handed on with the run-out allowed.
            if self.award_corner(over_side, attacking_side, true, context, players, events) {
                return;
            }
            // Nobody to take it: the goal kick below is the only restart
            // left, same fallback `check_wide_of_goal` makes.
        }

        // Find the goalkeeper on the defending side
        if let Some(gk) = players.iter().find(|p| {
            p.side == Some(defending_side)
                && !p.off_pitch
                && p.tactical_position.current_position.is_goalkeeper()
        }) {
            // The goal kick is taken from the point on the goal line the
            // ball went over — `goal_kick_spot` insets it by a stride — and
            // the ball itself flies on. A skied shot is three metres up and
            // still climbing when this fires; it clears the netting, comes
            // down behind the goal and runs to the hoardings, which is
            // where a real one goes and where the keeper then walks to
            // fetch it. See [`RunOff`].
            let byline = match over_side {
                GoalSide::Home => 0.0,
                GoalSide::Away => context.field_size.width as f32,
            };
            let exit_y = self
                .line_crossing(ExitAxis::Endline, byline)
                .map(|p| p.y)
                .unwrap_or(self.position.y);
            let spot = self.goal_kick_spot(over_side, exit_y);
            #[cfg(feature = "match-logs")]
            if FrameTrace::captures_over_the_bar() {
                FrameTrace::open(format!(
                    "OVER THE BAR at ({:.1}, {:.1}, {:.2}) v({:.2},{:.2},{:.3}) -> goal kick from ({:.1}, {:.1})",
                    self.position.x,
                    self.position.y,
                    self.position.z,
                    self.velocity.x,
                    self.velocity.y,
                    self.velocity.z,
                    spot.x,
                    spot.y
                ));
            }
            #[cfg(feature = "match-logs")]
            FrameTrace::note(format!(
                "check_over_goal: over the bar at ({:.1}, {:.1}, {:.2}) -> goal kick, GK {} takes it from ({:.1}, {:.1})",
                self.position.x, self.position.y, self.position.z, gk.id, spot.x, spot.y
            ));
            let gk_id = gk.id;
            let runs_out = RunOff::armed();
            self.award_goal_kick(gk_id, spot, runs_out, context, players, events);
        }
    }

    /// Ball crossed the endline (x <= 0 or x >= field_width) but OUTSIDE the goal posts.
    /// In real football this is a goal kick OR a corner kick — depending on
    /// which team last touched the ball.
    // `pub(crate)` rather than `pub(super)` so `goal_kick_tests` can drive
    // the restart directly — same reason `check_goal` and `check_throw_in`
    // are, and for the same kind of test: the bug is a SEQUENCE, and
    // standing up a whole `GameTickContext` to reach it through `update`
    // would test the tick orchestration instead of the restart.
    pub(crate) fn check_wide_of_goal(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        // The ball is in the net. It is past the endline and between the
        // posts, which is precisely the shape this resolver exists to catch
        // — and it must not, because a ball that has gone IN is not a ball
        // that has gone OUT. Ahead of everything else in here: the corner /
        // goal-kick decision below would otherwise fire on every tick of
        // every celebration.
        //
        // The same holds for a ball that is already out of play. It spends
        // its whole run-out past the byline, so without this the corner or
        // goal kick is re-awarded every tick, `awarded_tick` is rewritten
        // each time and the patience bound becomes unreachable.
        let Some((side, goal_center_y)) = self.endline_crossing(context) else {
            return;
        };

        let goal_half_width = GOAL_WIDTH;

        // Also resolve an untouched restart that cannot score directly.
        let outside_posts = (self.position.y - goal_center_y).abs() > goal_half_width;
        if self.current_owner.is_some() {
            return;
        }

        #[cfg(feature = "match-logs")]
        if self.cached_shot_target.is_some() {
            SHOT_WIDE.fetch_add(1, atomic::Ordering::Relaxed);
        }

        let defending_side = match side {
            GoalSide::Home => PlayerSide::Left,
            GoalSide::Away => PlayerSide::Right,
        };
        let attacking_side = match defending_side {
            PlayerSide::Left => PlayerSide::Right,
            PlayerSide::Right => PlayerSide::Left,
        };

        // Decide corner vs goal kick from the last player who TOUCHED the
        // ball. If the defending team put it out, it's a corner for the
        // attacking team. Use `last_touch_player_id` (the true last contact,
        // maintained by `record_touch` on every control change / block /
        // save) rather than `previous_owner` (the last OWNER). They differ
        // exactly on a DEFLECTION: when a defender blocks/parries/clears a
        // shot out, `previous_owner` is still the attacking SHOOTER, so the
        // ball was wrongly given as a goal kick — which is the dominant
        // reason the engine ran ~0.5 corners/match vs ~10 real. Falls back
        // to the owner when no touch is recorded.
        let last_toucher_side: Option<PlayerSide> = self
            .last_touch_player_id
            .or(self.previous_owner)
            .or(self.current_owner)
            .and_then(|pid| players.iter().find(|p| p.id == pid))
            .and_then(|p| p.side);

        let is_corner = last_toucher_side == Some(defending_side);

        #[cfg(feature = "match-logs")]
        self.note_endline_census(is_corner, players);

        if is_corner
            && self.award_corner(
                side,
                attacking_side,
                outside_posts,
                context,
                players,
                events,
            )
        {
            return;
        }

        self.award_endline_goal_kick(side, outside_posts, goal_center_y, context, players, events);
    }

    /// Which endline, if either, the ball is past, and that goal's centre.
    fn endline_crossing(&self, context: &MatchContext) -> Option<(GoalSide, f32)> {
        if self.goal_scored || self.in_net.is_some() || self.awaiting_restart.is_some() {
            return None;
        }
        let side = context.goal_positions.endline(self.position.x)?;
        let centre = match side {
            GoalSide::Home => context.goal_positions.left.y,
            GoalSide::Away => context.goal_positions.right.y,
        };
        Some((side, centre))
    }

    /// Endline census — total crossings and how they split. A drop in
    /// corners can mean either "fewer balls go out behind" or "the same
    /// number go out but off the attacker", and the two have opposite
    /// fixes. The corner count alone cannot distinguish them.
    #[cfg(feature = "match-logs")]
    fn note_endline_census(&mut self, is_corner: bool, players: &[MatchPlayer]) {
        let last_state = self
            .last_touch_player_id
            .and_then(|pid| players.iter().find(|p| p.id == pid))
            .map(|p| p.state.compact_id())
            .unwrap_or(0);
        EndlineCensus::note(is_corner, last_state);
        if let Some(census) = self.pass_block_census.take() {
            census.close(PassBlockCensus::BEHIND);
            if is_corner {
                PASS_BLOCK_BEHIND_FIRED.fetch_add(1, atomic::Ordering::Relaxed);
            }
        }
        // …and when it is a goal kick, how far did the ball run after
        // the last man touched it, and what was he doing? A pass
        // struck too hard and a clearance hammered out are the same
        // count and completely different bugs.
        if !is_corner {
            let run = (self.position - self.last_touch_position).magnitude();
            let toucher_state = self
                .last_touch_player_id
                .and_then(|pid| players.iter().find(|p| p.id == pid))
                .map(|p| p.state.compact_id())
                .unwrap_or(0);
            // Was this a MISSED SHOT rather than a pass? The last
            // toucher being the last shooter is the test. The states
            // above cannot answer it: they are read now, and a shooter
            // is back in an off-ball state long before his shot
            // reaches the line.
            let was_shot = self.last_shot_shooter_id.is_some()
                && self.last_shot_shooter_id == self.last_touch_player_id;
            let speed = Vector3::new(self.velocity.x, self.velocity.y, 0.0).magnitude();
            EndlineCensus::note_goal_kick_run(toucher_state, run, was_shot, speed);
        }
    }

    /// Goal kick: give the ball to the defending goalkeeper.
    fn award_endline_goal_kick(
        &mut self,
        side: GoalSide,
        outside_posts: bool,
        goal_center_y: f32,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        let field_width = context.field_size.width as f32;
        let Some(gk) = players.iter().find(|p| {
            p.side
                == Some(match side {
                    GoalSide::Home => PlayerSide::Left,
                    GoalSide::Away => PlayerSide::Right,
                })
                && !p.off_pitch
                && p.tactical_position.current_position.is_goalkeeper()
        }) else {
            return;
        };
        let gk_id = gk.id;

        // Project the exit onto the legal goal area.
        let byline = match side {
            GoalSide::Home => 0.0,
            GoalSide::Away => field_width,
        };
        let exit_y = self
            .line_crossing(ExitAxis::Endline, byline)
            .map(|p| p.y)
            .unwrap_or(self.position.y);
        let spot = self.goal_kick_spot(side, exit_y);

        // ⚠ **A ball that crossed BETWEEN THE POSTS does not run out.**
        // An untouched throw-in or indirect free kick hits the net.
        let runs_out = RunOff::armed() && outside_posts;
        #[cfg(feature = "match-logs")]
        if FrameTrace::captures_over_the_bar() {
            FrameTrace::open(format!(
                "ENDLINE GOAL KICK at ({:.1}, {:.1}, {:.2}) v({:.2},{:.2},{:.3}) outside_posts={outside_posts} runs_out={runs_out} -> from ({:.1}, {:.1})",
                self.position.x,
                self.position.y,
                self.position.z,
                self.velocity.x,
                self.velocity.y,
                self.velocity.z,
                spot.x,
                spot.y
            ));
        }
        #[cfg(feature = "match-logs")]
        FrameTrace::note(format!(
            "check_wide_of_goal: GOAL KICK, ball ({:.1}, {:.1}, {:.2}) {}; GK {gk_id} takes it from ({:.1}, {:.1})",
            self.position.x,
            self.position.y,
            self.position.z,
            if runs_out {
                "runs out behind the goal"
            } else {
                "dies there"
            },
            spot.x,
            spot.y
        ));
        let _ = goal_center_y;
        self.award_goal_kick(gk_id, spot, runs_out, context, players, events);
    }
}
