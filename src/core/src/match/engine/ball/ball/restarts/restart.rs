//! Restart resolution: throw-ins on the touchlines and the lifetime
//! management of the in-flight offside snapshot. Endline restarts
//! (corner / goal kick) live in `goal.rs` because they share machinery
//! with the actual goal check.
//!
//! Real football rule the ball is restarted by the team that did NOT
//! last touch the ball. If we have no record of a touch (kickoff /
//! genuine bug) we fall back to the team currently holding ownership;
//! if even that is missing, we leave the boundary inset as the safety
//! net for `check_boundary_collision`.

use crate::PlayerFieldPositionGroup;
use crate::r#match::PassOriginRestart;
use crate::r#match::ball::events::BallEvent;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::block_diag::PassBlockCensus;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::frame_trace::FrameTrace;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::goal_kick_diag::GoalKickCensus;
use crate::r#match::engine::ball::ball::runoff::ExitAxis;
use crate::r#match::engine::ball::ball::{
    AwaitedRestart, Ball, GoalKickRunUp, PhaseOrigin, RestartHold, RestartQuiet, RunOff, RunUpPhase,
};
use crate::r#match::engine::corner_shape::CornerShape;
use crate::r#match::engine::flow::context::MATCH_TIME_INCREMENT_MS;
use crate::r#match::engine::officiating::management::TimeWastingRestart;
use crate::r#match::engine::officiating::restart_shape::RestartShape;
use crate::r#match::engine::player::events::players::FoulSource;
use crate::r#match::engine::result::DeadTime;
use crate::r#match::engine::set_pieces::ThrowAppetite;
use crate::r#match::events::EventCollection;
use crate::r#match::goalkeepers::states::shared::KeeperGoalKick;
use crate::r#match::{MatchContext, MatchPlayer, PlayerSide};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperActionDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::RestartCensus;
use nalgebra::Vector3;
use std::env::var;
use std::sync::OnceLock;

/// A throw-in the touchline resolver has awarded but not staged: where it
/// is taken from, who takes it, and who last touched it.
struct ThrowInAward {
    spot: Vector3<f32>,
    throwing_side: PlayerSide,
    #[cfg(feature = "match-logs")]
    last_toucher_side: Option<PlayerSide>,
}

/// What one tick of a dead ball says about the taker's arrival and the
/// restart's routine, read once and read by every phase that follows.
struct RestartProgress {
    now: u64,
    range: f32,
    waited: u64,
    arrived: bool,
    settled_at: Option<u64>,
    routine_done: bool,
    formed: bool,
    expired: bool,
}

impl Ball {
    /// How often the taker is re-sent for a ball he has not reached yet,
    /// in engine ticks. 40 = 0.4 s: often enough that losing him to
    /// another state costs a fraction of a second, rare enough that it is
    /// not a signal every tick.
    const NUDGE_TICKS: u64 = 40;

    /// How fast the ball closes the last stride onto the man picking it up,
    /// in units per tick — the rate `Ball::move_to` brings a ball into a
    /// keeper's gloves.
    const PICKUP_RATE: f32 = 1.5;

    /// Touchline check: if the ball crossed y<=0 or y>=field_height, set
    /// up a throw-in for the team that did NOT last touch it. Routes
    /// through `pending_set_piece_teleport` like corners / goal kicks so
    /// the engine can place the thrower onto the ball after the tick.
    pub(crate) fn check_throw_in(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        let Some(award) = self.throw_in_award(context, players) else {
            return;
        };

        let thrower = ThrowIn::pick_thrower(players, award.throwing_side, award.spot);
        let thrower_id = match thrower {
            Some(id) => id,
            None => return,
        };

        #[cfg(feature = "match-logs")]
        self.note_throw_in_census(context, players, &award, thrower_id);

        // **The ball is NOT written onto the spot.** It has just crossed
        // the touchline and it goes on going — out across the run-off
        // until the hoardings stop it — and the thrower fetches it from
        // wherever that leaves it and brings it back to `throw_pos`. See
        // [`RunOff`]; `OF_RUN_OUT=off` restores the snap.
        let runs_out = RunOff::armed();
        #[cfg(feature = "match-logs")]
        FrameTrace::note(format!(
            "check_throw_in: THROW-IN, ball ({:.1}, {:.1}, {:.2}) {} ({:.1}, {:.1}) taker {thrower_id}",
            self.position.x,
            self.position.y,
            self.position.z,
            if runs_out {
                "runs out; taken from"
            } else {
                "->"
            },
            award.spot.x,
            award.spot.y
        ));
        if !runs_out {
            self.position = award.spot;
            self.velocity = Vector3::zeros();
        }

        self.stage_throw_in(context, players, events, thrower_id, award.spot, runs_out);
    }

    /// Where does this ball go out, and whose throw is it? `None` when it is
    /// not out, is held, or is already a dead ball.
    fn throw_in_award(
        &self,
        context: &MatchContext,
        players: &[MatchPlayer],
    ) -> Option<ThrowInAward> {
        // Already resolved this tick (goal scored, etc.), or the ball is
        // still in the goal from the last one — or it is already out of
        // play and running out past the line, in which case awarding it
        // again on every tick of the run-out would keep resetting the
        // patience clock. See [`RunOff`](crate::r#match::engine::ball::ball::RunOff).
        if self.goal_scored || self.in_net.is_some() || self.awaiting_restart.is_some() {
            return None;
        }

        // ⚠ **A ball somebody is HOLDING is not a ball that has gone out.**
        //
        // This never needed saying while the player clamp pinned everybody
        // inside the rectangle: the only way an owned ball reached `y <= 0`
        // was an owner standing exactly on the touchline, and even that
        // handed a throw-in to the other side against a man who was still
        // dribbling. It needs saying now, because the taker of a restart is
        // allowed out into the run-off — so a thrower who has just picked
        // the ball up two metres past the line would award a throw-in
        // against his own team, once per tick, all the way back in.
        //
        // Same rule `check_wide_of_goal` states for the byline.
        if self.current_owner.is_some() {
            return None;
        }
        let field_height = context.field_size.height as f32;
        let crossed_top = self.position.y <= 0.0;
        let crossed_bottom = self.position.y >= field_height;
        if !crossed_top && !crossed_bottom {
            return None;
        }

        // Last toucher's side decides which team gets the throw-in.
        let last_toucher_side = self
            .last_touch_player_id
            .or(self.previous_owner)
            .or(self.current_owner)
            .and_then(|pid| players.iter().find(|p| p.id == pid))
            .and_then(|p| p.side);

        let throwing_side = match last_toucher_side {
            Some(PlayerSide::Left) => PlayerSide::Right,
            Some(PlayerSide::Right) => PlayerSide::Left,
            None => return None, // Safety net: let boundary_collision handle it.
        };

        // **Where it crossed, not where it now is.** Law 15 takes the throw
        // from the point the ball crossed the touchline, and this resolver
        // runs immediately after `move_to`, so `self.position` is that
        // point plus whatever was left of the tick — up to a metre down
        // the line on a hard-struck ball. `line_crossing` solves the tick
        // back; it declines the cases where that reconstruction is not
        // valid and this falls back to the position, as it always did.
        //
        // Inset two units inside the line so no boundary test can read the
        // spot itself as out.
        let field_width = context.field_size.width as f32;
        let touchline = if crossed_top { 0.0 } else { field_height };
        let crossed_at = self
            .line_crossing(ExitAxis::Touchline, touchline)
            .map(|p| p.x)
            .unwrap_or(self.position.x);
        let inset = AwaitedRestart::SPOT_INSET;
        let throw_x = crossed_at.clamp(inset, field_width - inset);
        let throw_y = if crossed_top {
            inset
        } else {
            field_height - inset
        };
        Some(ThrowInAward {
            spot: Vector3::new(throw_x, throw_y, 0.0),
            throwing_side,
            #[cfg(feature = "match-logs")]
            last_toucher_side,
        })
    }

    /// Sampled BEFORE the throw-in mutations below, all of which rewrite the
    /// very fields the census is asking about — `record_touch` in
    /// particular stamps this tick, which would make every gap read as zero.
    #[cfg(feature = "match-logs")]
    fn note_throw_in_census(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        award: &ThrowInAward,
        thrower_id: u32,
    ) {
        // Do the two answers to "who put it out" agree? They are the
        // last TOUCH and the last OWNER, and when they disagree the
        // award is decided by whichever one happens to be non-null —
        // see the note on the fallback chain above.
        let owner_side = self
            .previous_owner
            .or(self.current_owner)
            .and_then(|pid| players.iter().find(|p| p.id == pid))
            .and_then(|p| p.side);
        let disagree = owner_side.is_some_and(|s| Some(s) != award.last_toucher_side);
        let now = context.current_tick();
        let since_previous = self
            .last_throw_in_tick
            .replace(now)
            .map(|previous| now.saturating_sub(previous));
        let walk = players
            .iter()
            .find(|p| p.id == thrower_id)
            .map(|p| (p.position - award.spot).magnitude())
            .unwrap_or(0.0);
        RestartCensus::note_throw_in(disagree, since_previous, walk);
        self.delivery_tally.note_throw_in_gap(since_previous);
        self.note_throw_in_source(players);
        if let Some(census) = self.pass_block_census.take() {
            census.close(PassBlockCensus::TOUCH);
        }
    }

    /// Out of play, and nobody's. The taker has to go and get it — see
    /// [`AwaitedRestart`]. Handing him the ball here and teleporting him
    /// onto it is what made a player appear on the touchline out of
    /// nowhere on every throw-in in the match.
    fn stage_throw_in(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
        thrower_id: u32,
        throw_pos: Vector3<f32>,
        runs_out: bool,
    ) {
        self.previous_owner = self.current_owner;
        self.current_owner = None;
        self.ownership_duration = 0;
        self.claim_cooldown = 0;
        self.flags.in_flight_state = 0;
        self.pass_target_player_id = None;
        self.recent_passers.clear();
        self.cached_shot_target = None;
        self.offside_snapshot = None;
        // Dead ball — see `clear_open_play_metadata`.
        self.clear_open_play_metadata();
        self.pass_origin_restart = PassOriginRestart::ThrowIn;
        self.throw_in_spot = throw_pos;
        // A carry that was still running when the ball went out ends HERE,
        // at the touchline. The whole ball update is skipped while the
        // restart waits (see `Ball::update`), so without this the carry
        // stays open for the seconds the taker spends walking and is then
        // reported as having ended on the tick play resumed.
        self.tick_carry_tracker(events);

        // While the ball runs out, `spot` is provisional and follows it;
        // `take_from` is the touchline point the throw is legally taken
        // from and never moves. Switched off, the ball is already on that
        // point and there is nothing to fetch it from — the old
        // single-leg shape, unchanged.
        #[cfg(feature = "match-logs")]
        if runs_out {
            RestartCensus::note_run_out_begun();
        }
        self.pending_restart_stations = RestartShape::plan(
            PassOriginRestart::ThrowIn,
            players,
            thrower_id,
            throw_pos,
            self.field_width,
            self.field_height,
        );
        #[cfg(feature = "match-logs")]
        {
            self.throw_in_options = self
                .pending_restart_stations
                .iter()
                .map(|station| station.player_id)
                .collect();
        }
        self.awaiting_restart = Some(AwaitedRestart {
            take_from: runs_out.then_some(throw_pos),
            settled: !runs_out,
            carrying: false,
            taker_id: thrower_id,
            spot: if runs_out { self.position } else { throw_pos },
            origin: PassOriginRestart::ThrowIn,
            awarded_tick: context.current_tick(),
            patience_ticks: AwaitedRestart::PATIENCE_TICKS,
            settled_tick: None,
            hold: None,
            quiet: RestartQuiet::default(),
        });
        // Send him. `TakeMe` is the engine's existing "go and get the
        // ball" signal (`MatchPlayer::run_for_ball`), so the taker runs
        // there under ordinary AI and ordinary stamina rather than being
        // placed there by a set-piece teleport.
        events.add_ball_event(BallEvent::TakeMe(thrower_id));
    }

    /// One tick of a dead ball waiting for its taker.
    ///
    /// Pins the ball where it lies, hands it over the moment he arrives,
    /// and falls back to the old teleport if he never does. Runs BEFORE
    /// ownership so nothing can claim a ball that is out of play.
    ///
    /// Which goal a corner taken from `spot` is attacking, as an x
    /// coordinate. The kick is taken from the byline of the goal being
    /// attacked, so the nearer end is the answer.
    fn attacked_goal_x(&self, spot: Vector3<f32>) -> f32 {
        if spot.x < self.field_width * 0.5 {
            0.0
        } else {
            self.field_width
        }
    }

    /// Attackers standing in the penalty area, excluding the taker and
    /// the goalkeeper. The census the corner set-up waits on.
    fn attackers_in_the_box(
        players: &[MatchPlayer],
        attacking_team: u32,
        taker_id: u32,
        goal_x: f32,
        field_height: f32,
    ) -> usize {
        players
            .iter()
            .filter(|p| {
                p.team_id == attacking_team
                    && p.id != taker_id
                    && !p.off_pitch
                    && !p.tactical_position.current_position.is_goalkeeper()
                    && CornerShape::is_in_penalty_area(p.position, goal_x, field_height)
            })
            .count()
    }

    /// What a restart waits for once its taker is over the ball and his
    /// routine is done: whether its shape has formed, and the longest it
    /// may go on waiting for that.
    fn set_up(
        &self,
        restart: &AwaitedRestart,
        players: &[MatchPlayer],
        taker: &MatchPlayer,
    ) -> (bool, u64) {
        let goal_x = self.attacked_goal_x(restart.spot);
        match restart.origin {
            PassOriginRestart::Corner => (
                Self::attackers_in_the_box(
                    players,
                    taker.team_id,
                    restart.taker_id,
                    goal_x,
                    self.field_height,
                ) >= AwaitedRestart::CORNER_BOX_TARGET,
                AwaitedRestart::CORNER_SETUP_CEILING,
            ),
            // The opponents out of his area and his side in its shape —
            // the side's motion is the restart's to remember, where they
            // stand is the shape's to judge.
            PassOriginRestart::GoalKick => (
                restart.quiet.settled()
                    && RestartShape::formed(
                        restart.origin,
                        players,
                        taker,
                        restart.spot,
                        goal_x,
                        self.field_height,
                    ),
                AwaitedRestart::GOAL_KICK_SETUP_CEILING,
            ),
            origin if origin.keeps_opponents_off() || origin == PassOriginRestart::ThrowIn => (
                RestartShape::formed(
                    origin,
                    players,
                    taker,
                    restart.take_from.unwrap_or(restart.spot),
                    goal_x,
                    self.field_height,
                ),
                AwaitedRestart::RETREAT_CEILING,
            ),
            _ => (true, 0),
        }
    }

    /// **Play stopped with the ball live**, for an injured player: the ball
    /// goes dead where it is and is dropped to `taker_id` once the hold is
    /// over.
    pub fn stop_for_drop_ball(&mut self, taker_id: u32, walk: f32, tick: u64, hold: RestartHold) {
        let spot = Vector3::new(
            self.position.x.clamp(0.0, self.field_width),
            self.position.y.clamp(0.0, self.field_height),
            0.0,
        );
        self.clear_for_dead_ball();
        self.close_giveaway();
        self.velocity = Vector3::zeros();
        self.awaiting_restart = Some(AwaitedRestart {
            taker_id,
            spot,
            take_from: None,
            settled: true,
            carrying: false,
            origin: PassOriginRestart::DropBall,
            awarded_tick: tick,
            patience_ticks: AwaitedRestart::patience_for(walk),
            settled_tick: None,
            hold: Some(hold),
            quiet: RestartQuiet::default(),
        });
    }

    /// A restart with an [`AwaitedRestart::take_from`] — the corner, and
    /// only the corner — runs the same thing TWICE: he fetches the ball
    /// from wherever it went out, and then carries it to the arc.
    pub(crate) fn tick_awaited_restart(
        &mut self,
        context: &mut MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        let Some(mut await_state) = self.awaiting_restart else {
            return;
        };
        // Denominator for the dead-ball census: "twelve refused touches a
        // match" means nothing without how long the ball is dead for.
        #[cfg(feature = "match-logs")]
        RestartCensus::note_dead_ball_tick();

        let Some(taker) = players
            .iter()
            .find(|p| p.id == await_state.taker_id && !p.off_pitch)
        else {
            self.drop_awaited_restart(await_state);
            return;
        };
        #[cfg(feature = "match-logs")]
        if await_state.origin == PassOriginRestart::GoalKick {
            let goal_x = self.attacked_goal_x(await_state.spot);
            GoalKickCensus::note_wait(
                &mut self.goal_kick_track,
                &await_state,
                taker,
                players,
                context.current_tick(),
                await_state.routine_ticks(context.restart_hurry(taker.team_id)),
                goal_x,
                self.field_height,
            );
        }

        if !self.tick_restart_run_out(&mut await_state, context, taker, events) {
            return;
        }
        self.pin_dead_ball(&mut await_state, taker);
        let progress = self.restart_progress(&mut await_state, context, players, taker);
        if self.tick_goal_kick_run_up(&mut await_state, taker, &progress, players, context, events)
        {
            return;
        }
        if self.restart_routine_wait(&mut await_state, taker, &progress, context, events) {
            return;
        }
        if self.restart_hold(&mut await_state, taker, context, events) {
            return;
        }
        self.hand_over_restart(await_state, taker, &progress, context, events);
    }

    /// Substituted or sent off between the award and now. Drop the restart
    /// and let the ordinary loose-ball logic have it rather than waiting for
    /// a man who is not on the pitch.
    ///
    /// ⚠ **But not while the ball is off the pitch.** Handing a loose ball
    /// back used to be harmless because it was lying on the restart spot,
    /// two units INSIDE the line. It can now be four metres beyond the
    /// hoardings ([`RunOff`]), where the pitch clamp on every other player
    /// forbids anyone from ever reaching it — the ball would sit out there,
    /// unowned and untouchable, until a stall detector eventually kicked it
    /// away. Put it on the spot the restart was awarded at, which is the
    /// same backstop a taker who never arrives gets.
    fn drop_awaited_restart(&mut self, await_state: AwaitedRestart) {
        let spot = await_state.take_from.unwrap_or(await_state.spot);
        if RunOff::armed() {
            self.position.x = spot.x;
            self.position.y = spot.y;
            self.velocity = Vector3::zeros();
            self.spin = Vector3::zeros();
        }
        self.awaiting_restart = None;
        self.goal_kick_run_up = None;
    }

    /// ── STILL RUNNING OUT ────────────────────────────────────────
    ///
    /// The ball crossed the line on the tick the restart was awarded and it
    /// has not finished travelling. It is out of play from that instant —
    /// nobody may touch it, nothing may claim it — but it is emphatically
    /// not stationary, and pinning it here is exactly the reported *"the
    /// ball stops on the line"*. So the ordinary physics runs, the perimeter
    /// bounds it, and only when it comes to rest does the pin take over. See
    /// [`RunOff`].
    ///
    /// The taker was sent at the award and is already on his way, so the
    /// run-out costs the restart almost nothing: he is walking across the
    /// pitch while the ball is crossing the last four metres of it.
    ///
    /// Returns false while the restart still waits on the run-out.
    fn tick_restart_run_out(
        &mut self,
        await_state: &mut AwaitedRestart,
        context: &MatchContext,
        taker: &MatchPlayer,
        events: &mut EventCollection,
    ) -> bool {
        if await_state.settled {
            return true;
        }
        let now = context.current_tick();
        if !self.tick_run_out(await_state, now) {
            self.current_owner = None;
            // Keep sending him — the ball is moving, so a chaser who
            // reached where it WAS has to be told again. Same 40-tick
            // cadence as the wait below.
            if now
                .saturating_sub(await_state.awarded_tick)
                .is_multiple_of(Self::NUDGE_TICKS)
            {
                events.add_ball_event(BallEvent::TakeMe(await_state.taker_id));
            }
            self.awaiting_restart = Some(*await_state);
            return false;
        }
        // It has just stopped. The patience was set at the award against a
        // spot the ball was never on — recompute it against the walk he
        // actually has, or a keeper who has to come four metres further
        // than the award assumed runs out of clock for a reason that has
        // nothing to do with him.
        let left = (taker.position - await_state.spot).magnitude();
        let ceiling = AwaitedRestart::patience_for(left);
        await_state.patience_ticks = now
            .saturating_sub(await_state.awarded_tick)
            .saturating_add(ceiling);
        // ⚠ **Written back HERE, not at the end.** The pin returns without
        // storing `await_state` — it never had to, because nothing above it
        // used to mutate the restart — so leaving the write to the
        // fall-through loses both the settle and the new bound, and the
        // ball re-settles from scratch on every subsequent tick.
        self.awaiting_restart = Some(*await_state);
        true
    }

    /// The ball is out of play: it does not move by itself and it is
    /// nobody's, whatever else happened this tick. On the second leg of a
    /// corner it moves with the man CARRYING it, which is the one case where
    /// a dead ball travels — and it travels at his pace, under his feet,
    /// rather than being written onto the arc.
    ///
    /// …the height settles either way. A throw-in's ball is already on the
    /// deck, but an offside is flagged the moment the receiver reaches the
    /// ball and that can be at chest height, so writing the spot's `z` in
    /// would drop it a couple of metres in one tick — the teleport this
    /// whole mechanism exists to avoid, on the one axis where it is always
    /// visible. 0.10 m/tick is a ball dying on the grass.
    fn pin_dead_ball(&mut self, await_state: &mut AwaitedRestart, taker: &MatchPlayer) {
        const SETTLE_RATE: f32 = 0.10;
        /// Where a carried dead ball rides, in metres — `Ball::carry_height`'s
        /// own figure for a ball in a player's hands.
        ///
        /// A restart is fetched BY HAND: the thrower picks the ball up off
        /// the run-off, the keeper carries it in for the goal kick, the
        /// corner taker walks it to the flag. Left settling to the spot's
        /// zero the ball rode along the grass at his feet for the whole
        /// carry, which the viewer draws as a man dribbling rather than
        /// one carrying — `Actors::in_his_hands` wants it between 0.85 and
        /// 1.45 m before it will put it in his arms.
        const CARRY_HEIGHT: f32 = 1.15;
        // ⚠ **The carry used to start by writing the ball onto him**, and
        // [`AwaitedRestart::REACH`] is 12 u, so it started with a jump of
        // up to a metre and a half. Caught in a recorded track: the ball
        // lay against the hoardings at x = −36.8 and the next sample had
        // it at −27.6 with the keeper. He is *bending down to pick it up*
        // — the last teleport in a sequence that exists to remove them.
        let height = if await_state.carrying {
            let to_taker = Vector3::new(
                taker.position.x - self.position.x,
                taker.position.y - self.position.y,
                0.0,
            );
            let gap = to_taker.norm();
            if gap > Self::PICKUP_RATE {
                let step = to_taker * (Self::PICKUP_RATE / gap);
                self.position.x += step.x;
                self.position.y += step.y;
            } else {
                self.position.x = taker.position.x;
                self.position.y = taker.position.y;
            }
            CARRY_HEIGHT
        } else {
            self.position.x = await_state.spot.x;
            self.position.y = await_state.spot.y;
            await_state.spot.z
        };
        self.position.z += (height - self.position.z).clamp(-SETTLE_RATE, SETTLE_RATE);
        self.velocity = Vector3::zeros();
        self.current_owner = None;
    }

    /// How far the taker still has to go, how long he has waited, and what
    /// the restart's routine and shape say about being ready.
    fn restart_progress(
        &mut self,
        await_state: &mut AwaitedRestart,
        context: &MatchContext,
        players: &[MatchPlayer],
        taker: &MatchPlayer,
    ) -> RestartProgress {
        let range = (taker.position - await_state.spot).magnitude();
        let waited = context
            .current_tick()
            .saturating_sub(await_state.awarded_tick);
        // ⚠ **A carried ball is handed over only once its carrier is back
        // ON the pitch.**
        //
        // `REACH` is 1.5 m and deliberately generous — the taker is
        // steered by behaviours that settle beside a point rather than
        // landing on it. That is harmless for the fetch, whose spot is
        // wherever the ball lies; it is not harmless for the carry, whose
        // spot is two units inside the line. A man walking in from the
        // run-off satisfies `range <= REACH` while still 1.3 m the wrong
        // side of it, and the ball is at his feet — so the restart would
        // be TAKEN from outside the pitch, and the first thing the throw
        // or the kick did was cross the line again from the wrong side and
        // be awarded to the opposition. He is a stride away and walking;
        // waiting for that stride costs a tenth of a second.
        let clearance = AwaitedRestart::IN_PLAY_CLEARANCE;
        let on_the_pitch = !await_state.carrying
            || (taker.position.x >= clearance
                && taker.position.x <= self.field_width - clearance
                && taker.position.y >= clearance
                && taker.position.y <= self.field_height - clearance);
        let arrived = range <= AwaitedRestart::REACH && on_the_pitch;

        let now = context.current_tick();
        let settled_at = (arrived && await_state.take_from.is_none())
            .then(|| *await_state.settled_tick.get_or_insert(now));
        // **A goal kick is put down, not held** (Law 16 has it kicked off
        // the grass). The ball he carried in from the run-off is placed
        // where it is once it is at his feet, so placing it moves it
        // nowhere, and it lies there for the rest of the wait.
        let at_his_feet = Vector3::new(
            taker.position.x - self.position.x,
            taker.position.y - self.position.y,
            0.0,
        )
        .norm()
            <= Self::PICKUP_RATE;
        if settled_at.is_some()
            && await_state.carrying
            && at_his_feet
            && await_state.origin == PassOriginRestart::GoalKick
        {
            await_state.carrying = false;
            await_state.spot = self.goal_area_point(self.position);
        }
        let routine = await_state.routine_ticks(context.restart_hurry(taker.team_id));
        let routine_done = await_state
            .settled_tick
            .is_some_and(|at| now.saturating_sub(at) >= routine);
        // The shape, read once: the run-up's last leg and the wait over the
        // ball both end on it.
        if await_state.settled_tick.is_some() {
            await_state.quiet.observe(players, taker, now);
        }
        let (formed, ceiling) = self.set_up(await_state, players, taker);
        let expired = await_state
            .settled_tick
            .is_some_and(|at| now.saturating_sub(at) >= routine + ceiling);
        RestartProgress {
            now,
            range,
            waited,
            arrived,
            settled_at,
            routine_done,
            formed,
            expired,
        }
    }

    /// **The goal kick's run-up.** He has reached the ball; if he is going
    /// long he places it, walks back to his mark, stands there until his
    /// routine is done and the set-up is formed, and runs in — and the
    /// restart holds for the whole of it, the same way the corner below
    /// holds for the box. Each leg resets the clock like the corner does:
    /// the walk back is the restart working, not the taker taking too long.
    /// See `KeeperGoalKick`.
    ///
    /// Ahead of the routine because long or short is read off the press on
    /// his box as he PLACES the ball: read at the end of it, every attacker
    /// had long since jogged out and only 2% went long.
    fn tick_goal_kick_run_up(
        &mut self,
        await_state: &mut AwaitedRestart,
        taker: &MatchPlayer,
        progress: &RestartProgress,
        players: &[MatchPlayer],
        context: &MatchContext,
        events: &mut EventCollection,
    ) -> bool {
        if await_state.origin != PassOriginRestart::GoalKick
            || await_state.take_from.is_some()
            || !KeeperGoalKick::armed()
        {
            return false;
        }
        match self.goal_kick_run_up {
            None if progress.arrived && KeeperGoalKick::is_keeper(taker) => {
                if self.begin_goal_kick_run_up(await_state, taker, progress, players, context) {
                    return true;
                }
                // Short: rolled to a defender from where he stands,
                // which is the restart resolving below.
            }
            Some(run_up) => {
                return self.advance_goal_kick_run_up(await_state, taker, progress, run_up, events);
            }
            None => {}
        }
        false
    }

    /// He is going long: place the ball and walk back to his mark. Returns
    /// false when he is going short instead.
    fn begin_goal_kick_run_up(
        &mut self,
        await_state: &mut AwaitedRestart,
        taker: &MatchPlayer,
        progress: &RestartProgress,
        players: &[MatchPlayer],
        context: &MatchContext,
    ) -> bool {
        let patience = context.tactical_for_team(taker.team_id).build_up_patience;
        if !KeeperGoalKick::goes_long_at_spot(taker, await_state.spot, players, patience) {
            return false;
        }
        #[cfg(feature = "match-logs")]
        KeeperActionDiag::note(19);
        self.goal_kick_run_up = Some(GoalKickRunUp {
            mark: KeeperGoalKick::mark(await_state.spot, taker.side, self.field_height),
            phase: RunUpPhase::Backing,
            since: progress.now,
        });
        // PLACED. A ball he fetched from the run-off rode on him for the
        // carry; from here it lies on the spot while he walks away from it,
        // or the walk back would take the ball with him.
        await_state.carrying = false;
        self.position.x = await_state.spot.x;
        self.position.y = await_state.spot.y;
        await_state.awarded_tick = progress.now;
        self.awaiting_restart = Some(*await_state);
        true
    }

    /// Walk back to the mark, stand until the routine and shape are done,
    /// then run in. Returns true while the run-up still owns the restart.
    fn advance_goal_kick_run_up(
        &mut self,
        await_state: &mut AwaitedRestart,
        taker: &MatchPlayer,
        progress: &RestartProgress,
        run_up: GoalKickRunUp,
        events: &mut EventCollection,
    ) -> bool {
        match run_up.phase {
            RunUpPhase::Backing => {
                let on_mark =
                    (taker.position - run_up.mark).magnitude() <= KeeperGoalKick::MARK_REACH;
                let overdue =
                    progress.now.saturating_sub(run_up.since) > KeeperGoalKick::BACKING_CEILING;
                if on_mark || overdue {
                    self.goal_kick_run_up = Some(GoalKickRunUp {
                        phase: RunUpPhase::Set,
                        since: progress.now,
                        ..run_up
                    });
                }
                await_state.awarded_tick = progress.now;
                self.awaiting_restart = Some(*await_state);
                true
            }
            RunUpPhase::Set => {
                if progress.now.saturating_sub(run_up.since) < KeeperGoalKick::SCAN_TICKS
                    || !progress.routine_done
                    || !(progress.formed || progress.expired)
                {
                    await_state.awarded_tick = progress.now;
                    self.awaiting_restart = Some(*await_state);
                    return true;
                }
                // Go. The patience is re-sized to the run itself and he is
                // sent at the ball again — `run_for_ball` is a no-op for a
                // man already in `TakeBall`, but anything that pulled him
                // out of it on the mark gets him back.
                self.goal_kick_run_up = Some(GoalKickRunUp {
                    phase: RunUpPhase::Running,
                    since: progress.now,
                    ..run_up
                });
                await_state.awarded_tick = progress.now;
                await_state.patience_ticks = AwaitedRestart::patience_for(progress.range);
                self.awaiting_restart = Some(*await_state);
                events.add_ball_event(BallEvent::TakeMe(await_state.taker_id));
                true
            }
            // Running in: the ordinary arrival test below hands him the ball
            // as he reaches it — but AT the ball. `REACH` is a metre and a
            // half, written for a man walking up to a dead ball; a keeper
            // running in at pace who is handed it a metre and a half short
            // strikes a ball his boot never got to. Measured on a recording:
            // the kick left with him 1.7 m away.
            RunUpPhase::Running => {
                // A short placement can be within a stride while the
                // keeper is still behind the line. Let him step back
                // onto the pitch before live-play bounds take over.
                if (progress.range > KeeperGoalKick::STRIKE_REACH
                    || !(0.0..=self.field_width).contains(&taker.position.x))
                    && progress.now.saturating_sub(run_up.since) < KeeperGoalKick::RUN_IN_CEILING
                {
                    await_state.awarded_tick = progress.now;
                    self.awaiting_restart = Some(*await_state);
                    return true;
                }
                // Overdue: the ordinary arrival below takes it.
                false
            }
        }
    }

    /// The routine and the shape are what the restart waits for once the
    /// taker is over the ball; a corner in particular waits for the box.
    fn restart_routine_wait(
        &mut self,
        await_state: &mut AwaitedRestart,
        taker: &MatchPlayer,
        progress: &RestartProgress,
        context: &MatchContext,
        events: &mut EventCollection,
    ) -> bool {
        // **He stands over it, and a corner waits for the box, a free kick
        // or a penalty for the opponents to stand off, a goal kick for them
        // to leave the area and his side to get into shape.**
        //
        // Every restart has its routine first — see
        // [`PassOriginRestart::set_routine_ticks`] — and the side the clock
        // is against cuts it short. Then a corner is not ready: five runners
        // have to arrive from the other half, and taking it the moment the
        // TAKER was ready is the single reason the walked corner was left
        // switched off — the attacking box at the delivery measured 3.5
        // against a placed corner's 5.4 and a real 5-7.
        //
        // A penalty or a free kick is the same wait the other way round:
        // the referee does not whistle until the opponents have stood off
        // it, out of the area and the arc at a penalty and 9.15 m away with
        // the wall up at a free kick. Struck the moment the taker reached
        // the ball, the defenders the foul was given against were still
        // standing a metre in front of the spot and blocked it.
        //
        // ⚠ **Ahead of the patience gate, and it resets the clock.**
        // `patience_ticks` bounds how long he may take to REACH the ball;
        // standing over it is not taking too long, it is the restart
        // working. Put after the gate instead, the wait ran the same
        // counter down and the backstop teleport fired on a man already
        // on the spot: measured **9.5 timed-out legs a match at a mean of
        // 0.8 m still to go**, which is the signature of a bound expiring
        // under somebody standing still rather than of a walk that failed.
        if let Some(settled_at) = progress.settled_at {
            // A run-up under way ends in the kick: the set-up it started
            // on is not asked again when he reaches the ball.
            let running = self
                .goal_kick_run_up
                .is_some_and(|run_up| run_up.phase == RunUpPhase::Running);
            if !progress.routine_done || (!progress.formed && !progress.expired && !running) {
                // No `TakeMe`: he is standing over the ball, not
                // running at it, and the nudge would restart a chase
                // he has already finished.
                await_state.awarded_tick = progress.now;
                self.awaiting_restart = Some(*await_state);
                return true;
            }
            #[cfg(feature = "match-logs")]
            if await_state.origin == PassOriginRestart::Corner {
                RestartCensus::note_corner_setup_wait(
                    progress.now.saturating_sub(settled_at),
                    progress.expired && !progress.formed,
                );
            }
            #[cfg(not(feature = "match-logs"))]
            let _ = settled_at;
        }

        if !progress.arrived && progress.waited < await_state.patience_ticks {
            // Keep sending him. `run_for_ball` is a no-op for a player who
            // is already chasing, so this cannot restart his chase clock;
            // what it does do is pick him up again if something else — a
            // reset, a shape recall — pulled him out of `TakeBall` on the
            // way, which would otherwise leave the ball waiting for a man
            // who has stopped coming.
            if progress.waited.is_multiple_of(Self::NUDGE_TICKS) {
                events.add_ball_event(BallEvent::TakeMe(await_state.taker_id));
            }
            return true;
        }

        self.restart_arrival_step(await_state, taker, progress, context, events)
    }

    /// The backstop teleport when he never arrives, or the start of the
    /// carrying leg when the restart is taken somewhere else. Returns true
    /// when the restart is still waiting afterwards.
    fn restart_arrival_step(
        &mut self,
        await_state: &mut AwaitedRestart,
        taker: &MatchPlayer,
        progress: &RestartProgress,
        context: &MatchContext,
        events: &mut EventCollection,
    ) -> bool {
        if !progress.arrived {
            // He never got there. The teleport is the backstop, not the
            // behaviour — a restart that never happens stalls the match.
            //
            // A restart that still had a leg to run skips it: the point is
            // to get play going again, and a carry he has not started is
            // not going to run better than the fetch he just failed.
            let final_spot = await_state.take_from.take().unwrap_or(await_state.spot);
            #[cfg(feature = "match-logs")]
            {
                RestartCensus::note_restart_teleport();
                RestartCensus::note_restart_timeout_state(taker.state.compact_id());
                if await_state.origin == PassOriginRestart::GoalKick {
                    RestartCensus::note_goal_kick_teleport(progress.range);
                }
                if await_state.origin == PassOriginRestart::Corner {
                    RestartCensus::note_corner_leg_timeout(progress.range);
                }
            }
            // A run-up that never finished is not a run-up.
            self.goal_kick_run_up = None;
            self.pending_set_piece_teleport = Some((await_state.taker_id, final_spot));
            await_state.spot = final_spot;
            self.position.x = final_spot.x;
            self.position.y = final_spot.y;
            return false;
        }
        let Some(take_from) = await_state.take_from.take() else {
            return false;
        };
        // **He has reached the ball, and the kick is taken somewhere
        // else.** Second leg: he picks it up and walks it to the arc,
        // and the ball goes with him because he is holding it.
        await_state.carrying = true;
        await_state.spot = take_from;
        await_state.awarded_tick = context.current_tick();
        let carry = (taker.position - take_from).magnitude();
        await_state.patience_ticks = AwaitedRestart::patience_for(carry);
        self.awaiting_restart = Some(*await_state);
        // His touch, from here on. `clear_expired_corner_stations`
        // releases the shape when anybody OTHER than the taker touches
        // the ball, so the stamp has to be his before the walk starts.
        self.record_touch(
            await_state.taker_id,
            taker.team_id,
            context.current_tick(),
            true,
        );
        // ⚠ **Nothing else can steer him now.** `run_for_ball` sends a
        // man to the ball and the ball is at his feet, so he reads as
        // arrived and stands still; `SetPieceHold` releases anybody
        // within four metres of it for the same reason. The station is
        // what walks him to the flag — see `SetPieceHold::hold_weight`.
        self.pending_restart_station = Some((await_state.taker_id, take_from));
        events.add_ball_event(BallEvent::TakeMe(await_state.taker_id));
        #[cfg(feature = "match-logs")]
        RestartCensus::note_restart_carry(carry);
        true
    }

    /// A side ahead late takes its time over its own restarts — once per
    /// restart, and the referee may run out of patience with it. The taker
    /// is on the ball; somebody else is not finished.
    fn restart_hold(
        &mut self,
        await_state: &mut AwaitedRestart,
        taker: &MatchPlayer,
        context: &mut MatchContext,
        events: &mut EventCollection,
    ) -> bool {
        if await_state.hold.is_none()
            && let Some(kind) = TimeWastingRestart::for_origin(await_state.origin)
        {
            let delay =
                context.time_wasting_delay_ms(taker.team_id, taker.skills.mental.aggression, kind);
            if delay > 0 {
                let now = context.current_tick();
                await_state.hold_until(DeadTime::Delay, now + delay / MATCH_TIME_INCREMENT_MS);
                if context.time_wasting_caution(taker.team_id, delay) {
                    events.add_ball_event(BallEvent::Caution(taker.id, FoulSource::TimeWasting));
                }
                self.awaiting_restart = Some(*await_state);
                return true;
            }
        }
        // Held here rather than ahead of the walk so a taker who is still
        // coming is never the reason a booking ends early, and a backstop
        // placement above cannot skip it.
        if await_state.is_held(context.current_tick()) {
            self.awaiting_restart = Some(*await_state);
            return true;
        }
        false
    }

    /// Play restarts HERE.
    fn hand_over_restart(
        &mut self,
        mut await_state: AwaitedRestart,
        taker: &MatchPlayer,
        progress: &RestartProgress,
        context: &mut MatchContext,
        events: &mut EventCollection,
    ) {
        #[cfg(not(feature = "match-logs"))]
        let _ = progress;
        #[cfg(feature = "match-logs")]
        {
            RestartCensus::note_restart_taken(progress.waited, progress.arrived);
            if await_state.origin == PassOriginRestart::GoalKick {
                GoalKickCensus::note_handed(
                    &mut self.goal_kick_track,
                    taker,
                    context.current_tick(),
                    true,
                );
            }
        }
        context.tally.note_restart(await_state.origin);
        if await_state.origin == PassOriginRestart::GoalKick {
            self.position = self.goal_area_point(await_state.spot);
            self.velocity = Vector3::zeros();
        }

        self.awaiting_restart = None;
        // A goal kick reached off a run-up is kicked long — recorded for
        // the keeper's state machine, which reads it on this same tick.
        self.goal_kick_long = self.goal_kick_run_up.is_some();
        self.goal_kick_run_up = None;
        // Play restarts HERE. The stall detector measures how long the
        // ball has sat in one place, and it was paused rather than reset
        // for the whole wait — so without this the ticks the taker spent
        // walking are charged to whoever receives the throw.
        self.stall_anchor_pos = self.position;
        self.stall_anchor_tick = 0;
        self.current_owner = Some(await_state.taker_id);
        self.ownership_duration = 0;
        self.claim_cooldown = 45;
        self.flags.in_flight_state = 20;
        self.pass_origin_restart = await_state.origin;
        self.direct_restart = Some((await_state.origin, await_state.taker_id));
        self.set_piece_kicker = await_state
            .origin
            .keeps_opponents_off()
            .then_some(await_state.taker_id);
        self.phase_origin = await_state.origin.opens_set_piece_phase().then(|| {
            PhaseOrigin::open(
                await_state.origin,
                taker.team_id,
                taker.id,
                context.current_tick(),
            )
        });
        self.record_touch(
            await_state.taker_id,
            taker.team_id,
            context.current_tick(),
            true,
        );
        self.arm_restart_possession(&mut await_state, taker, context);
        events.add_ball_event(BallEvent::Claimed(await_state.taker_id));
    }

    /// The ball is his, and the flags that ride with it: a goal kick's
    /// taker, a thrower's hands, a corner that only now becomes a corner.
    fn arm_restart_possession(
        &mut self,
        await_state: &mut AwaitedRestart,
        taker: &MatchPlayer,
        context: &MatchContext,
    ) {
        #[cfg(not(feature = "match-logs"))]
        let _ = taker;
        // Stamped after the pick-up touch for the throw's reason below.
        if await_state.origin == PassOriginRestart::GoalKick {
            self.goal_kick_taker = Some(await_state.taker_id);
        }
        // **The throw is his until somebody else plays it** — Law 15, and
        // the reason it has to be stamped here rather than at the award is
        // that this is the tick he actually gets the ball. Stamped AFTER
        // `record_touch`, because that call is the pick-up and the pick-up
        // is not a second touch. See [`Ball::throw_in_taker`].
        if await_state.origin == PassOriginRestart::ThrowIn && ThrowIn::armed() {
            self.throw_in_taker = Some(await_state.taker_id);
            // **In his hands, and not at his feet.** He fetched it by
            // hand and he throws it with both hands; the seconds in
            // between are the only ones in a match when an outfielder
            // legally holds the ball, and every consequence of the flag
            // is the right one for them — the ball rides at 1.15 m where
            // the viewer draws a man holding it rather than dribbling it
            // (`Ball::carry_height`), no claim, tackle or interception
            // may take it off him, and the press stands down instead of
            // closing a man who is not in play yet.
            //
            // `note_release` lowers it again on the throw itself.
            self.held_in_hands = true;
            self.hands_since_tick = context.current_tick();
            #[cfg(feature = "match-logs")]
            {
                self.throw_in_tick = context.current_tick();
                self.throw_in_team = Some(taker.team_id);
                RestartCensus::note_throw_taken();
            }
        }
        // **A corner only becomes a corner here** — the taker on the arc
        // with the ball at his feet, several seconds after it was awarded.
        // Both of these used to be armed at the award because that WAS the
        // same tick.
        if await_state.origin == PassOriginRestart::Corner
            && let Some(shape) = self.corner_shape.as_mut()
        {
            // The deadline runs from the kick, not from the award, or the
            // walk-in spends it and the shape drops before the cross — see
            // `CornerShapeHold::armed_tick`.
            shape.armed_tick = context.current_tick();
            shape.live_tick = Some(context.current_tick());
        }
    }
}

/// **A dead ball may not be touched, by anybody, including its taker.**
///
/// [`Ball::tick_awaited_restart`] pins the ball on the spot and strips its
/// owner every tick, and [`Ball::update`] returns immediately afterwards —
/// so nothing inside the ball's own update can move a ball that is out of
/// play. Nothing OUTSIDE it knew the rule at all.
///
/// The player layer reaches the ball through its own events, which run
/// after `play_ball` in the same tick (see `TickEngine::game_tick_inner`),
/// and every one of them writes the ball directly: `GainBall` and
/// `BallOwnerChange` route to `secure_ball_for`, which SNAPS THE BALL TO
/// THE PLAYER'S FEET. So a player standing near the spot took the ball off
/// the line, `tick_awaited_restart` yanked it back on the next tick, and
/// the cycle repeated for as long as the restart waited.
///
/// Traced on a throw-in awarded by the corner flag (`dev_match gather`,
/// `OF_FRAME_TRACE=gather,miss`): the defending keeper was 1.2 m from the
/// spot and took the ball nine times in 120 ticks, the ball jumping 1.1 m
/// to his feet and 1.1 m back on alternate ticks.
///
/// ```text
///  270389  801.51 543.00  own -      catch    WAIT   <- pinned on the touchline
/// *270390  802.74 534.01  own G200   clear    WAIT   <- GainBall: snapped to him
/// *270391  801.51 543.00  own -      clear    WAIT   <- pinned again
/// ```
///
/// That is the reported *"the ball bounces off the side of the field and
/// then appears in the goalkeeper's hands"* verbatim, and it is a
/// GOALKEEPER problem in practice for a mundane reason: he is the one
/// player whose states chase a ball he is merely standing next to, and
/// dead balls near his own goal are the ones he is standing next to.
///
/// Enforced in two places on purpose, because that is the split that has
/// held elsewhere in this engine:
/// * `PlayerEventDispatcher::dispatch` refuses every ball-touching event —
///   the backstop, and the reason the artefact cannot come back through a
///   route nobody has thought of. Same allow-list shape as the `in_net`
///   guard directly above it, and for the same reason.
/// * [`KeeperBallClaim::is_favourite`](crate::r#match::goalkeepers::states::
///   common::KeeperBallClaim) refuses to call a dead ball his, so he does
///   not walk at it in the first place. Without that half he still shuttles
///   between `Catching`, `Clearing` and `Standing` beside a ball he can
///   never have — the state churn is the same shape the sweep-limit and
///   catch-release bands were widened to remove.
///
/// The taker is NOT exempt. He acquires the ball through
/// `tick_awaited_restart` the moment he arrives, and that is the only
/// legitimate route: letting him take it through an event would teleport
/// the ball to him from wherever he had got to, which is the whole
/// artefact [`AwaitedRestart`] exists to remove.
///
/// `OF_DEAD_BALL=off` restores the old behaviour as the A/B.
pub struct DeadBall;

impl DeadBall {
    /// False when `OF_DEAD_BALL=off` — a dead ball is touchable again,
    /// exactly as it used to be.
    pub fn armed() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| {
            var("OF_DEAD_BALL")
                .map(|v| v != "off" && v != "0")
                .unwrap_or(true)
        })
    }

    /// The man a pending restart is waiting for, or `None` when the ball is
    /// in play (or the guard is switched off).
    ///
    /// Takes the taker rather than the ball so both sides can use it: the
    /// engine passes `ball.awaiting_restart.map(|r| r.taker_id)` and the
    /// player states pass `BallMetadata::restart_taker`, which is the same
    /// value copied into their view of the tick.
    #[inline]
    pub fn taker(restart_taker: Option<u32>) -> Option<u32> {
        if !Self::armed() {
            return None;
        }
        restart_taker
    }

    /// Is the ball out of play right now?
    #[inline]
    pub fn is_dead(restart_taker: Option<u32>) -> bool {
        Self::taker(restart_taker).is_some()
    }
}

/// **Whether a corner is walked or placed.**
///
/// The corner used to be three teleports on one tick: the ball jumped to
/// the arc (a mean 220u, **27.5 m** — the largest relocation left in the
/// engine), the taker was teleported onto it, and `CornerShape` wrote all
/// twenty other players into the set-piece shape. Then the cross was
/// struck 50 ms later.
///
/// Armed, the taker fetches the ball from wherever it went out and carries
/// it to the arc ([`AwaitedRestart::take_from`]), which takes several
/// seconds — and those seconds are the stoppage the shape needed all
/// along, so the twenty walk into it under `SetPieceHold` instead of being
/// written there.
///
/// # ⚠ ON BY DEFAULT since 2026-08-21. `OF_CORNER_WALK=off` restores the
/// placed corner.
///
/// It was off, and the reasons were measured and real: the attacking box
/// at the delivery read **3.0 against a placed corner's 5.4**, and **44% of
/// corners never completed the fetch**, falling back to the backstop
/// teleport this exists to remove. Four separate faults were behind those
/// two numbers, none of them the walk itself. Each is documented at its own
/// site; together they are why the trade has changed:
///
/// * **The corner arc was inset 2 u, not [`AwaitedRestart::SPOT_INSET`].**
///   Its spot sat exactly on `IN_PLAY_CLEARANCE`, so the arrival gate
///   refused a taker standing on it. That is the whole of the "44% never
///   complete the fetch": 6.98 legs a match timed out **a mean of 0.3 m
///   short**. Now 0.13/match. See `Ball::check_wide_of_goal`.
/// * **`SetPieceHold` imposed a velocity without an effort floor**, so the
///   twenty were steered to their stations at the speed cap of whatever
///   low-intensity state they were drifting in — `Standing` is `Recovery`,
///   0.12 of top speed. See `SetPieceHold::apply`.
/// * **`is_team_attacking_corner` answered FALSE during the whole set-up**,
///   because it asks who last touched the ball and the last toucher at a
///   corner is by definition an opponent. `DefenderAttackingCornerState`
///   bails to `Returning` on that, so the two pushed-up centre-backs turned
///   round and ran back the tick the corner was awarded. Invisible while
///   corners were placed — they were teleported into the box 50 ms later.
/// * **The kick was taken the moment the TAKER was ready**, not when the
///   box was. See [`AwaitedRestart::settled_tick`].
///
/// Measured after all four, **3 runs × 100 matches an arm**:
///
/// | per match | placed | walked |
/// |---|---|---|
/// | goals | 2.56 | 2.60 |
/// | shots / team | 12.83 | 12.90 |
/// | saves / on-target | 67.3% | 66.5% |
/// | corners | 7.57 | 7.30 |
/// | box at the kick, defenders | 7.0 | 7.0 |
/// | box at the kick, **attackers** | **5.43** | **4.93** |
///
/// Everything but the last row is inside run-to-run noise (the placed arm's
/// own corner rate spans 7.2-8.1 across its three runs). The last row is the
/// honest cost: half a body.
///
/// **What it buys.** A placed corner writes the ball 16.4 m onto the arc,
/// teleports the taker onto it, and writes **seventeen other players a mean
/// of 30.3 m each** — worst case 84 m — all on one tick. Measured over 12
/// matches that is ~4,950 m of visible relocation per match against the
/// ball's own ~270 m for the entire rest of the engine. The corner is not
/// merely the largest teleport in the match; it is larger than everything
/// else put together, by a factor of eighteen, and the ball is 2.5% of it.
///
/// Half an attacker in the box is worth that — and the 5.43 the placed arm
/// posts is not a quality the simulation earned, it is seventeen men being
/// written into position.
/// The A/B arm for walking the taker to a free kick or a penalty.
///
/// The foul restart was the last one in the engine still handing its taker
/// the ball on the spot and teleporting him onto it — every other restart
/// (throw-in, goal kick, corner, offside free kick) awards an
/// [`AwaitedRestart`] and sends him to walk. Armed, so does this one.
///
/// It carries its own switch because it is the one restart conversion that
/// changes how long the ball is DEAD, and dead time is upstream of fouls,
/// shots and the save rate. `OF_FOUL_WALK=off` restores the teleport.
pub struct FoulWalk;

impl FoulWalk {
    /// False only when `OF_FOUL_WALK=off`.
    pub fn armed() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| {
            var("OF_FOUL_WALK")
                .map(|v| v != "off" && v != "0")
                .unwrap_or(true)
        })
    }
}

pub struct CornerWalk;

impl CornerWalk {
    /// False only when `OF_CORNER_WALK=off` — the ball, the taker and the
    /// shape are all placed again, exactly as they used to be.
    pub fn armed() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| {
            var("OF_CORNER_WALK")
                .map(|v| v != "off" && v != "0")
                .unwrap_or(true)
        })
    }
}

/// Throw-ins: who takes them, and what the taker's `long_throws`
/// attribute actually buys him. Consumed by
/// `PassEvaluator::long_throw_target` when deciding whether a ball into
/// the box is on and who is inside range of it.
pub struct ThrowIn;

impl ThrowIn {
    /// **Whether the throw-in is a throw at all.** False when
    /// `OF_THROW_IN=off`, which restores the whole of what was measured
    /// below: the taker owns the ball at his feet like any other carrier,
    /// nothing holds him to the line, and Law 15 is not enforced.
    ///
    /// One switch for three pieces — the ball in his hands here, the
    /// second-touch bar in [`Ball::blocked_recollect_player`], and the
    /// delivery itself in
    /// [`ThrowInDelivery`](crate::r#match::player::strategies::shared::states::ThrowInDelivery)
    /// — because they are one behaviour and an A/B that moved only part of
    /// it would measure neither arm.
    ///
    /// Measured over 60 matches at level 14 with it off: of 163.9
    /// throw-ins a match, **99.7% were carried into play rather than
    /// thrown**, and of the 0.3% that were thrown, **100% were first
    /// touched again by the thrower himself**.
    pub fn armed() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| {
            var("OF_THROW_IN")
                .map(|v| v != "off" && v != "0")
                .unwrap_or(true)
        })
    }

    /// Delivery range in field units, as `(min, max)`.
    ///
    /// 140u baseline + up to 180u extra at long_throws=20 — at this
    /// engine's 1u ≈ 0.125 m that is 17.5 m for an ordinary thrower
    /// rising to ~40 m for a specialist, which is the real band (Rory
    /// Delap's were ~35-40 m). The previous 35u/70u pair was written
    /// against a ~0.5 m/unit field and reads as 4-9 m today: shorter
    /// than a square ball to the corner flag, so no throw could ever
    /// have reached a target in the box through it.
    ///
    /// Minimum useful range 12u — anything shorter is a recycle pass.
    pub fn range(long_throws_skill: f32) -> (f32, f32) {
        let scaled = (long_throws_skill / 20.0).clamp(0.0, 1.0);
        let max_range = 140.0 + scaled * 180.0;
        (12.0, max_range)
    }

    /// Whether the player is in a position to deliver a long throw into
    /// the box at all: it has to be the attacking third, and the box has
    /// to be inside [`Self::range`] from where he is standing.
    ///
    /// # Why the skill is not tested here
    ///
    /// It used to be — `long_throws >= 14.0`, a bare bar on the raw
    /// attribute — and that is a skill CLIFF standing in for a distance.
    /// Two things followed.
    /// A 13.9 thrower two metres from the corner flag could not
    /// reach a box he was practically standing in, while a 14.0 thrower
    /// from the halfway line could; and because the bar is absolute, the
    /// population that clears it is a property of the DIVISION — level 8
    /// generates a mean of 8.2 and nobody in the league has a long throw
    /// at all, level 20 generates 15.1 and everybody does.
    ///
    /// [`Self::range`] already answers the question continuously and
    /// physically: 17.5 m for an ordinary thrower rising to ~40 m for a
    /// specialist. Whether that reaches the box from HERE is geometry,
    /// and geometry is what a man standing on the touchline actually
    /// reads. The attribute keeps its whole effect — it just exerts it
    /// through how far the ball goes, which is what a long throw is.
    pub fn can_reach_box(
        long_throws_skill: f32,
        in_attacking_third: bool,
        distance_to_box_edge: f32,
    ) -> bool {
        if !in_attacking_third {
            return false;
        }
        if !ThrowAppetite::armed() {
            // The old bar, restored under the same switch that restores
            // the routine chooser's — they were one cliff at two sites.
            return long_throws_skill >= 14.0;
        }
        let (_, max_range) = Self::range(long_throws_skill);
        distance_to_box_edge <= max_range
    }

    /// Score-based thrower selection.
    ///   0.50 distance (closer to the throw point is better)
    ///   0.18 position fit (fullback / wing-back / wide mid preferred)
    ///   0.16 long_throws scaled
    ///   0.08 decisions scaled
    ///   0.05 technique scaled
    ///   0.03 strength scaled
    ///
    /// ⚠ **Distance carries half of it now, and it did not used to.** At
    /// 0.35 against a 0.25 position fit, a centre-back twenty-five metres
    /// away beat a winger standing on the line — which cost nothing while
    /// the taker was TELEPORTED to the ball, and costs several seconds of
    /// match now that he has to walk (see [`AwaitedRestart`]). Whoever the
    /// ball went out next to takes it, unless somebody with a real
    /// long throw is also close.
    fn pick_thrower(
        players: &[MatchPlayer],
        throwing_side: PlayerSide,
        throw_pos: Vector3<f32>,
    ) -> Option<u32> {
        let mut best: Option<(u32, f32)> = None;
        // Furthest-search radius — a player 200u from the touchline isn't
        // realistically the thrower. We still score them; this just bounds
        // the normalisation.
        const MAX_REASONABLE_DISTANCE: f32 = 200.0;

        for p in players {
            if p.side != Some(throwing_side) {
                continue;
            }
            if p.off_pitch {
                continue;
            }
            if p.tactical_position.current_position.position_group()
                == PlayerFieldPositionGroup::Goalkeeper
            {
                continue;
            }
            let dx = p.position.x - throw_pos.x;
            let dy = p.position.y - throw_pos.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let dist_score = (1.0 - (dist / MAX_REASONABLE_DISTANCE).min(1.0)).max(0.0);

            // Position fit: defenders + midfielders get a small bump for
            // throw-ins (fullbacks / wide mids most often take throws). The
            // exact PlayerPositionType subdivision (LB/RB/LM/RM) lives one
            // crate boundary away, so we lean on the position-group buckets
            // that are visible here.
            let position_fit = match p.tactical_position.current_position.position_group() {
                PlayerFieldPositionGroup::Defender => 1.0,
                PlayerFieldPositionGroup::Midfielder => 0.8,
                PlayerFieldPositionGroup::Forward => 0.5,
                PlayerFieldPositionGroup::Goalkeeper => 0.0,
            };

            let long_throws = (p.skills.technical.long_throws / 20.0).clamp(0.0, 1.0);
            let decisions = (p.skills.mental.decisions / 20.0).clamp(0.0, 1.0);
            let technique = (p.skills.technical.technique / 20.0).clamp(0.0, 1.0);
            let strength = (p.skills.physical.strength / 20.0).clamp(0.0, 1.0);

            let score = dist_score * 0.50
                + position_fit * 0.18
                + long_throws * 0.16
                + decisions * 0.08
                + technique * 0.05
                + strength * 0.03;

            let candidate = (p.id, score);
            match best {
                None => best = Some(candidate),
                Some((_, best_score)) if score > best_score => best = Some(candidate),
                _ => {}
            }
        }
        best.map(|(id, _)| id)
    }
}

#[cfg(test)]
mod throw_in_tests {
    use super::ThrowIn;

    #[test]
    fn range_scales_with_the_attribute_and_reaches_the_box() {
        let (min_ordinary, max_ordinary) = ThrowIn::range(6.0);
        let (min_specialist, max_specialist) = ThrowIn::range(20.0);
        assert_eq!(min_ordinary, min_specialist, "the floor is a recycle pass");
        assert!(max_specialist > max_ordinary);
        // A specialist has to out-reach the 18-yard line (132u) from the
        // touchline, or `long_throw_target` can never find anybody and
        // the whole long-throw path is unreachable again.
        assert!(
            max_specialist > 132.0,
            "specialist range {max_specialist}u cannot reach the box"
        );
    }

    #[test]
    fn box_throw_needs_the_third_and_the_distance() {
        // Own half is never a long throw into the box, however far he
        // can hurl it.
        assert!(!ThrowIn::can_reach_box(20.0, false, 50.0), "own half");
        // From deep in the corner (60u to the edge of the box) an
        // ordinary thrower reaches it. That is the point: the ball goes
        // where the geometry says, not where a 14/20 bar says.
        assert!(ThrowIn::can_reach_box(9.0, true, 60.0));
        // …and from 250u out — near the halfway line — only a genuine
        // specialist does.
        assert!(!ThrowIn::can_reach_box(9.0, true, 250.0));
        assert!(ThrowIn::can_reach_box(20.0, true, 250.0));
    }

    /// The attribute has to buy REACH continuously, or the cliff has
    /// simply moved from the gate into the range curve.
    #[test]
    fn every_extra_point_of_long_throws_buys_ground() {
        let mut prev = ThrowIn::range(1.0).1;
        for lt in 2..=20 {
            let next = ThrowIn::range(lt as f32).1;
            assert!(next > prev, "flat between {} and {lt}", lt - 1);
            prev = next;
        }
    }
}
