use crate::r#match::engine::ball::ball::PossessionSource;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::diagnostics::delivery_diag::TouchKind;
use crate::r#match::engine::ball::ball::frame::FramePart;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::CREDIT_TARGET;
use crate::r#match::engine::player::events::players::{FoulSource, PlayerEventDispatcher};
use crate::r#match::engine::psychology::LapseFamily;
use crate::r#match::engine::zones::Progression;
use crate::r#match::events::{Event, EventCollection};
use crate::r#match::player::events::PlayerEvent;
use crate::r#match::{MatchContext, MatchField, PlayerSide};
use log::debug;
use nalgebra::Vector3;
#[cfg(feature = "match-logs")]
use std::sync::atomic::Ordering;

#[derive(Copy, Clone, Debug)]
pub enum BallEvent {
    Goal(BallGoalEventMetadata),
    Claimed(u32),
    /// Pass reached its intended target: (receiver_id, passer_id).
    /// Emitted by `try_pass_target_claim` so pass-completion stats
    /// can be credited exactly once per successful pass.
    PassCompleted(u32, u32),
    /// An opponent brought a live pass under control. Shot blocks and
    /// goalkeeper saves have their own events.
    Intercepted(u32),
    /// Shot blocked by an outfielder: `(blocker_id, ball_position)`.
    /// Emitted by `Ball::try_block_shot` whenever a block resolves
    /// (irrespective of the deflection outcome — controlled,
    /// corner-bound, safe, loose, unlucky). Distinct from
    /// `Intercepted` so block credit cannot leak into an unrelated
    /// pass interception that happens to share the same tick.
    Blocked(u32, Vector3<f32>),
    /// **A defender headed a lofted delivery away**: `(clearer_id,
    /// ball_position)`. Emitted by `resolve_cross_contest` and by
    /// `Ball::tick_aerial_delivery` applying an [`AerialOutcome::Cleared`]
    /// or [`AerialOutcome::HookedBehind`] when the delivery reaches him.
    ///
    /// # Why the aerial contests need their own event
    ///
    /// `handle_clear_ball_event` credits a clearance off
    /// `ball.current_owner` — a man who HAS the ball and hits it away. The
    /// aerial contests never grant ownership: they decide a duel and write
    /// the outcome onto the ball. So every headed clearance the box
    /// produces was invisible to the stat, and `clearances` read **1.62
    /// per defender per match against a real ~3.5** with the missing half
    /// sitting right here — roughly 11 headed clears a match, across both
    /// sides, credited to nobody.
    ///
    /// It matters beyond bookkeeping: `clearances` is a rating input
    /// (`RatingMath::sat(clearances, 6.0)`), so a centre-half heading
    /// crosses away all afternoon was being rated as though he had not.
    HeadedClear(u32, Vector3<f32>),
    Gained(u32),
    TakeMe(u32),
    /// Offside resolved on receiver involvement: (receiver_id,
    /// free_kick_position). Translates to PlayerEvent::Offside in the
    /// dispatcher so the player-event pipeline owns ball-stop / free-
    /// kick award.
    Offside(u32, Vector3<f32>),
    /// A spell of control ended. Includes the challengers the carrier ran at.
    CarryEnded(u32, Vector3<f32>, Vector3<f32>, [Option<Vector3<f32>>; 3]),
    /// Pass reached its man but the receiver's first touch failed:
    /// `(receiver_id, passer_id, is_miscontrol)`. Emitted by the
    /// first-touch resolver in `ownership.rs`. The pass itself is
    /// credited complete (it found its target — Opta convention);
    /// ownership is NOT granted and the ball squirts loose. The
    /// dispatcher books `heavy_touches` / `miscontrols` on the
    /// receiver and, for miscontrols, stamps the giveaway tracker so
    /// an opposition shot inside the response window charges
    /// `errors_leading_to_shot` to the RECEIVER, not the passer.
    FirstTouchFailed(u32, u32, bool),
    /// The ball struck the woodwork: `(which member, contact position)`.
    ///
    /// Nobody played it, so there is no player to credit and the dispatcher
    /// only books the team-level count. It exists as an event rather than a
    /// silent physics detail because "off the post" is a thing that happens
    /// in a football match — it belongs in the recorded event stream the
    /// replay and the match report read, and the woodwork count is a real
    /// line in a match summary.
    HitFrame(FramePart, Vector3<f32>),
    /// The referee books a man for something that is not a foul — slowing
    /// a restart down.
    Caution(u32, FoulSource),
    /// A shot struck the blocker's arm; true when it was going in.
    Handball(u32, bool),
}

#[derive(Copy, Clone, Debug, PartialOrd, PartialEq)]
pub enum GoalSide {
    Home,
    Away,
}

#[derive(Copy, Clone, Debug)]
pub struct BallGoalEventMetadata {
    pub side: GoalSide,
    pub goalscorer_player_id: u32,
    pub assist_player_id: Option<u32>,
    pub auto_goal: bool,
}

pub struct BallEventDispatcher;

/// A carry's contribution to progression and the dribble ledger, read once
/// when the carry ends.
struct CarryProgress {
    carrier_id: u32,
    forward_progress: f32,
    end_in_final_third: bool,
    start_in_final_third: bool,
    is_progressive: bool,
    started_outside_box: bool,
    ended_in_box: bool,
    dispossessed_by_opponent: bool,
}

impl BallEventDispatcher {
    /// Dispatch one ball event, appending any follow-up events to `out`.
    /// Out-parameter instead of a returned `Vec`: nearly every event
    /// produces exactly one follow-up, and the per-call `Vec` was ~2% of
    /// all engine allocations (alloc-site sampler, July 2026). `out` is
    /// the caller's inline-buffered `EventCollection`, so the dominant
    /// path allocates nothing.
    pub fn dispatch(
        event: BallEvent,
        field: &mut MatchField,
        context: &MatchContext,
        out: &mut EventCollection,
    ) {
        let remaining_events = out;

        if context.logging_enabled {
            match event {
                BallEvent::TakeMe(_) | BallEvent::Claimed(_) => {}
                BallEvent::Intercepted(pid) => {
                    debug!("Ball event: Intercepted by player {}", pid);
                }
                _ => debug!("Ball event: {:?}", event),
            }
        }

        // Every acquisition of the ball arrives here as exactly one
        // event, which makes this the one place that can label HOW the
        // new carrier got it without threading a reason through the ~20
        // sites that assign `current_owner`. `Tackle` is stamped in the
        // player dispatcher, the only acquisition that isn't a ball event.
        Self::note_possession_source(event, field);

        match event {
            BallEvent::Goal(metadata) => {
                Self::dispatch_goal(metadata, field, context, remaining_events);
            }
            BallEvent::Claimed(player_id) => {
                // Settle the pass window HERE rather than leaving it to
                // the `ClaimBall` handler. The ball has already assigned
                // `current_owner` by the time this event is dispatched,
                // but the handler bails out early in several situations
                // (ball still flagged in-flight, a different player is
                // the nominated target). When it bailed, the claimant
                // ended up on the ball with the previous pass still
                // marked live — and the next pass they played
                // overwrote it, so the delivery that actually reached
                // them was booked as a failure. That accounted for 58%
                // of all passes.
                PlayerEventDispatcher::resolve_pending_pass_on_control(player_id, field, context);
                remaining_events.add(Event::PlayerEvent(PlayerEvent::ClaimBall(player_id)));
            }
            BallEvent::PassCompleted(receiver_id, passer_id) => {
                Self::dispatch_pass_completed(
                    receiver_id,
                    passer_id,
                    field,
                    context,
                    remaining_events,
                );
            }
            BallEvent::Intercepted(interceptor_id) => {
                Self::dispatch_intercepted(interceptor_id, field, context, remaining_events);
            }
            BallEvent::Blocked(blocker_id, position) => {
                Self::dispatch_blocked(blocker_id, position, field, context);
            }
            BallEvent::HeadedClear(clearer_id, position) => {
                Self::dispatch_headed_clear(clearer_id, position, field, context);
            }
            BallEvent::Gained(player_id) => {
                // Same reasoning as `Claimed` above.
                PlayerEventDispatcher::resolve_pending_pass_on_control(player_id, field, context);
                remaining_events.add(Event::PlayerEvent(PlayerEvent::GainBall(player_id)));
            }
            BallEvent::TakeMe(player_id) => {
                remaining_events.add(Event::PlayerEvent(PlayerEvent::TakeBall(player_id)));
            }
            BallEvent::Handball(player_id, goal_bound) => {
                remaining_events.add(Event::PlayerEvent(PlayerEvent::Handball(
                    player_id, goal_bound,
                )));
            }
            BallEvent::Caution(player_id, source) => {
                remaining_events.add(Event::PlayerEvent(PlayerEvent::Caution(player_id, source)));
            }
            BallEvent::Offside(receiver_id, position) => {
                field.ball.clear_pending_pass_metadata();
                remaining_events.add(Event::PlayerEvent(PlayerEvent::Offside(
                    receiver_id,
                    position,
                )));
            }
            BallEvent::CarryEnded(carrier_id, start, end, opponents) => {
                Self::credit_carry(carrier_id, start, end, opponents, field, context);
            }
            BallEvent::FirstTouchFailed(receiver_id, passer_id, is_miscontrol) => {
                Self::dispatch_first_touch_failed(
                    receiver_id,
                    passer_id,
                    is_miscontrol,
                    field,
                    context,
                );
            }
            BallEvent::HitFrame(..) => {
                // Nobody touched it, so there is nobody to credit: the
                // physics has already turned the ball round and retired the
                // shot (see `Ball::check_frame_rebound`). The event is
                // carried so the recorded stream — which the replay and the
                // match report read — says the woodwork was struck.
            }
        }
    }

    /// Label HOW the new carrier got the ball, at the one point every
    /// acquisition passes through.
    fn note_possession_source(event: BallEvent, field: &mut MatchField) {
        match event {
            BallEvent::PassCompleted(receiver_id, _) => {
                field
                    .ball
                    .note_possession_source(receiver_id, PossessionSource::PassReception);
            }
            BallEvent::Intercepted(interceptor_id) => {
                field
                    .ball
                    .note_possession_source(interceptor_id, PossessionSource::Interception);
            }
            // `Claimed` covers restarts and every uncontrolled ball; the
            // pass-target claim paths emit `PassCompleted` whenever there
            // was a passer, so nothing that arrives here is a reception.
            BallEvent::Claimed(player_id) | BallEvent::Gained(player_id) => {
                field
                    .ball
                    .note_possession_source(player_id, PossessionSource::LooseBall);
            }
            _ => {}
        }
    }

    fn dispatch_goal(
        metadata: BallGoalEventMetadata,
        field: &mut MatchField,
        context: &MatchContext,
        out: &mut EventCollection,
    ) {
        // Determine which team scored based on the goalscorer's team, not goal position.
        // Goal position (GoalSide) is unreliable after halftime side swap.
        if let Some(scorer) = field
            .players
            .iter()
            .find(|p| p.id == metadata.goalscorer_player_id)
        {
            let is_home_scorer = scorer.team_id == context.score.home_team.team_id;

            if metadata.auto_goal {
                // Own goal — credit the opposing team
                if is_home_scorer {
                    context.score.increment_away_goals();
                } else {
                    context.score.increment_home_goals();
                }
            } else {
                // Normal goal — credit the scorer's team
                if is_home_scorer {
                    context.score.increment_home_goals();
                } else {
                    context.score.increment_away_goals();
                }
            }
        }

        out.add(Event::PlayerEvent(PlayerEvent::Goal(
            metadata.goalscorer_player_id,
            metadata.auto_goal,
        )));

        if let Some(assist_id) = metadata.assist_player_id {
            out.add(Event::PlayerEvent(PlayerEvent::Assist(assist_id)));
        }

        // The formation rebuild used to happen here as well as in
        // `handle_goal_reset` — the same call, twice, on the same
        // tick. It now belongs solely to the restart at the END of
        // the post-goal window, because teleporting everybody onto
        // their formation spot the instant the ball crosses the line
        // is precisely what left nobody to celebrate.
    }

    fn dispatch_pass_completed(
        receiver_id: u32,
        passer_id: u32,
        field: &mut MatchField,
        context: &MatchContext,
        out: &mut EventCollection,
    ) {
        // Single completion path — `credit_completed_pass`
        // increments `passes_completed`, classifies progressive
        // / box-entry / cross-completed, and clears the
        // pending-pass metadata. The downstream ClaimBall
        // handler sees an empty pass window and won't double-
        // credit.
        #[cfg(feature = "match-logs")]
        CREDIT_TARGET.fetch_add(1, Ordering::Relaxed);
        PlayerEventDispatcher::credit_completed_pass(receiver_id, passer_id, field, context);
        PlayerEventDispatcher::maybe_record_first_touch_loss(receiver_id, field, context);
        out.add(Event::PlayerEvent(PlayerEvent::ClaimBall(receiver_id)));
    }

    fn dispatch_intercepted(
        interceptor_id: u32,
        field: &mut MatchField,
        context: &MatchContext,
        out: &mut EventCollection,
    ) {
        // Credit the interceptor. Opponent touch ends the pass
        // window — accuracy was NOT earned.
        let ball_pos = field.ball.position;
        let pending_passer = field.ball.pending_pass_passer;
        let astray = field.ball.pass_went_astray();
        field.ball.clear_pending_pass_metadata();

        if let Some(passer) = pending_passer {
            if astray {
                PlayerEventDispatcher::lose_ball(passer, LapseFamily::Pass, field, context);
            } else {
                PlayerEventDispatcher::note_turnover(passer, field, context);
            }
            // Successful pressure: opponents who were within
            // the pressing radius at pass-emit time get
            // promoted from raw `pressures` to
            // `successful_pressures` because their close
            // presence forced the turnover. Final-third wins
            // also tag the press-zone counter.
            let press_count = field.ball.pressers_at_pass_count as usize;
            let pressers = field.ball.pressers_at_pass;
            for &pid in pressers.iter().take(press_count) {
                if let Some(presser) = field.get_player_mut(pid) {
                    presser.statistics.add_successful_pressure();
                    if let Some(zone) =
                        PlayerEventDispatcher::zone_for_player(presser, ball_pos, context)
                    {
                        presser.statistics.note_pressure_won_zone(zone);
                    }
                }
            }
        }
        // Pressure snapshot consumed — clear so a later
        // unrelated interception doesn't reuse it.
        field.ball.pressers_at_pass_count = 0;

        if let Some(player) = field.get_player_mut(interceptor_id) {
            let zone = PlayerEventDispatcher::zone_for_player(player, ball_pos, context);
            player.statistics.interceptions += 1;
            if let Some(zone) = zone {
                player.statistics.note_interception_zone(zone);
            }
        }
        out.add(Event::PlayerEvent(PlayerEvent::ClaimBall(interceptor_id)));
    }

    fn dispatch_blocked(
        blocker_id: u32,
        position: Vector3<f32>,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        if let Some(player) = field.get_player_mut(blocker_id) {
            player.statistics.add_block();
            if let Some(zone) = PlayerEventDispatcher::zone_for_player(player, position, context) {
                player.statistics.note_block_zone(zone);
            }
        }
    }

    fn dispatch_headed_clear(
        clearer_id: u32,
        position: Vector3<f32>,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        // His touch is the ball's last: headed behind, it is his
        // side that concedes the corner. Left on the crosser, every
        // cross a defender put over his own line was a goal kick.
        if let Some(team_id) = field.get_player(clearer_id).map(|p| p.team_id) {
            #[cfg(feature = "match-logs")]
            {
                field.ball.touch_kind_hint = Some(TouchKind::Head);
            }
            field
                .ball
                .record_touch(clearer_id, team_id, context.current_tick(), false);
        }
        // The same credit `handle_clear_ball_event` gives a man who
        // clears a ball he owns, for the same action taken in the
        // air. No `blocks` credit beside it: a block is a body put
        // in the way of a strike, and this is a defender winning a
        // duel and heading the ball away.
        if let Some(player) = field.get_player_mut(clearer_id) {
            player.statistics.add_clearance();
            if let Some(zone) = PlayerEventDispatcher::zone_for_player(player, position, context) {
                player.statistics.note_clearance_zone(zone);
            }
        }
    }

    fn dispatch_first_touch_failed(
        receiver_id: u32,
        passer_id: u32,
        is_miscontrol: bool,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        // The pass found its man — credit the completion to the
        // passer (and clear the pending-pass window so the
        // loose-ball aftermath can't morph into an interception
        // charged against the passer).
        PlayerEventDispatcher::credit_completed_pass(receiver_id, passer_id, field, context);
        if is_miscontrol {
            // A genuine loss of control: stamp the giveaway
            // tracker on the RECEIVER so the error-to-shot /
            // error-to-goal pipeline charges the right player
            // if the opposition converts the loose ball.
            PlayerEventDispatcher::lose_ball(receiver_id, LapseFamily::Touch, field, context);
            if let Some(receiver) = field.get_player_mut(receiver_id) {
                receiver.statistics.add_miscontrol();
            }
        } else {
            // Knocked too far: his if he gets back to it first,
            // the giver's error if an opponent does and scores.
            PlayerEventDispatcher::give_away(receiver_id, LapseFamily::Touch, field, context);
            if let Some(receiver) = field.get_player_mut(receiver_id) {
                receiver.statistics.add_heavy_touch();
            }
        }
    }

    /// Classify a concluded carry and credit progressive_carries /
    /// carries-into-box / carry_distance on the carrier's stats.
    /// Also credits `successful_dribbles` for opponents the carrier
    /// physically ran past during the carry (within the lateral
    /// pressure cone, between start and end), provided possession
    /// stayed with the carrier's team — a carry ending in a tackle
    /// is classified upstream as a failed dribble and must not also
    /// fire a successful one here.
    fn credit_carry(
        carrier_id: u32,
        start: Vector3<f32>,
        end: Vector3<f32>,
        opponents: [Option<Vector3<f32>>; 3],
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        let Some(carry) = Self::carry_progress(carrier_id, start, end, field, context) else {
            return;
        };
        // A winger can beat his marker across the pitch as well as down it.
        let beaten = if !carry.dispossessed_by_opponent {
            Self::count_beaten_on_carry_path(start, end, opponents.into_iter().flatten())
        } else {
            0
        };
        Self::credit_carry_stats(&carry, beaten, field);
    }

    /// What the carry was worth on the pitch: forward progress, thirds,
    /// boxes, and whether an opponent ended it.
    fn carry_progress(
        carrier_id: u32,
        start: Vector3<f32>,
        end: Vector3<f32>,
        field: &MatchField,
        context: &MatchContext,
    ) -> Option<CarryProgress> {
        let (side, carrier_team_id) = {
            let p = field.get_player(carrier_id)?;
            let s = p.side?;
            (s, p.team_id)
        };
        let field_w = context.field_size.width as f32;
        let forward_progress = side.forward_delta(start.x, end.x).max(0.0);
        let end_in_final_third = side.attacking_progress_x(end.x, field_w) >= 2.0 / 3.0;
        let start_in_final_third = side.attacking_progress_x(start.x, field_w) >= 2.0 / 3.0;
        let is_home = side == PlayerSide::Left;
        let opp_box = context.penalty_area(!is_home);
        // Only a carry that ends in the opponents' half: running the ball
        // out of defence is not progression.
        let reach = field.ball.pass_reach.furthest(carrier_team_id);
        let is_progressive = forward_progress > 0.0
            && side.attacking_progress_x(end.x, field_w) >= 0.5
            && Progression::is_progressive(side, start, end, reach, field_w, &opp_box);
        let started_outside_box = !opp_box.contains(&start);
        let ended_in_box = opp_box.contains(&end);

        // Carry ended via opponent dispossession? If the new ball owner
        // is on the opposing team, the tackle handler already credited
        // a failed dribble — don't double-count it as a beat here.
        let new_owner_team = field
            .ball
            .current_owner
            .and_then(|id| field.get_player(id))
            .map(|p| p.team_id);
        let dispossessed_by_opponent = new_owner_team
            .map(|nt| nt != carrier_team_id)
            .unwrap_or(false);
        Some(CarryProgress {
            carrier_id,
            forward_progress,
            end_in_final_third,
            start_in_final_third,
            is_progressive,
            started_outside_box,
            ended_in_box,
            dispossessed_by_opponent,
        })
    }

    /// Record the carry and the challengers actually beaten.
    fn credit_carry_stats(carry: &CarryProgress, credited_beats: u16, field: &mut MatchField) {
        if let Some(carrier) = field.get_player_mut(carry.carrier_id) {
            carrier.statistics.carry_distance = carrier
                .statistics
                .carry_distance
                .saturating_add(carry.forward_progress as u32);
            if carry.is_progressive {
                carrier.statistics.progressive_carries =
                    carrier.statistics.progressive_carries.saturating_add(1);
                if carry.end_in_final_third && !carry.start_in_final_third {
                    carrier.statistics.note_progressive_carry_into_final_third();
                }
            }
            if carry.started_outside_box && carry.ended_in_box {
                carrier.statistics.note_carry_into_box();
            }
            for _ in 0..credited_beats {
                carrier.statistics.add_successful_dribble();
            }
        }
    }

    /// Check the marker's position when he challenged. By the time the
    /// carrier releases, a beaten defender may have recovered or turned.
    fn count_beaten_on_carry_path(
        start: Vector3<f32>,
        end: Vector3<f32>,
        opponent_positions: impl Iterator<Item = Vector3<f32>>,
    ) -> u16 {
        let path = (end - start).xy();
        let length = path.norm();
        if length < 10.0 {
            return 0;
        }
        let direction = path / length;
        opponent_positions
            .filter(|pos| {
                let offset = (pos - start).xy();
                let along = offset.dot(&direction);
                (3.0..=length - 4.0).contains(&along)
                    && (offset - direction * along).norm_squared() < 8.0 * 8.0
            })
            .take(3)
            .count() as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32) -> Vector3<f32> {
        Vector3::new(x, y, 0.0)
    }

    #[test]
    fn beaten_returns_zero_for_short_carry() {
        // Less than 10u carry → no successful-dribble credit, even if
        // opponents litter the path. Short carries aren't dribbles.
        let opps = [v(50.0, 100.0), v(55.0, 100.0)];
        let r = BallEventDispatcher::count_beaten_on_carry_path(
            v(48.0, 100.0),
            v(54.0, 100.0),
            opps.iter().copied(),
        );
        assert_eq!(r, 0);
    }

    #[test]
    fn beaten_counts_opponent_on_carry_line() {
        // 30u carry from (10,100) to (40,100). An opponent at (25,102)
        // is on the line, between the cutoffs, within one metre → one
        // beaten defender.
        let opps = [v(25.0, 102.0)];
        let r = BallEventDispatcher::count_beaten_on_carry_path(
            v(10.0, 100.0),
            v(40.0, 100.0),
            opps.iter().copied(),
        );
        assert_eq!(r, 1);
    }

    #[test]
    fn beaten_excludes_opponent_outside_carry_window() {
        // Opponent right at the start (along < 3) — not beaten.
        let opps = [v(11.0, 100.0)];
        let r = BallEventDispatcher::count_beaten_on_carry_path(
            v(10.0, 100.0),
            v(40.0, 100.0),
            opps.iter().copied(),
        );
        assert_eq!(r, 0);
        // Opponent right at the end (along > carry_len - 4) — also
        // not beaten (they arrived, didn't get past).
        let opps = [v(38.0, 100.0)];
        let r = BallEventDispatcher::count_beaten_on_carry_path(
            v(10.0, 100.0),
            v(40.0, 100.0),
            opps.iter().copied(),
        );
        assert_eq!(r, 0);
    }

    #[test]
    fn beaten_excludes_opponent_outside_lateral_cone() {
        // Opponent on the line direction but 10u to the side — not on
        // the pressure cone, didn't have to be beaten.
        let opps = [v(25.0, 110.0)];
        let r = BallEventDispatcher::count_beaten_on_carry_path(
            v(10.0, 100.0),
            v(40.0, 100.0),
            opps.iter().copied(),
        );
        assert_eq!(r, 0);
    }

    #[test]
    fn beaten_caps_at_three() {
        // Five opponents on the carry line — cap at 3.
        let opps = [
            v(15.0, 100.0),
            v(20.0, 101.0),
            v(25.0, 99.0),
            v(30.0, 100.0),
            v(33.0, 102.0),
        ];
        let r = BallEventDispatcher::count_beaten_on_carry_path(
            v(10.0, 100.0),
            v(40.0, 100.0),
            opps.iter().copied(),
        );
        assert_eq!(r, 3);
    }

    #[test]
    fn beaten_handles_diagonal_carry() {
        // 30u diagonal carry from (10,100) to (40,130). An opponent at
        // (25,115) lies on the diagonal (midpoint) and counts.
        let opps = [v(25.0, 115.0)];
        let r = BallEventDispatcher::count_beaten_on_carry_path(
            v(10.0, 100.0),
            v(40.0, 130.0),
            opps.iter().copied(),
        );
        assert_eq!(r, 1);
    }
}
