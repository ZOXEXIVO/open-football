//! **Interception** — an opponent reads the delivery and takes it out of
//! the air on its way to somebody else.

use crate::r#match::ball::events::BallEvent;
use crate::r#match::engine::ball::ball::flight::motion::Carrier;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::flight_diag::FlightDiag;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::lane_diag;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::strike_diag::{GrantPath, StrikeCensus};
use crate::r#match::engine::ball::ball::{
    AerialReach, Ball, CONTROL_DISTANCE, LOOSE_CLAIM_DISTANCE, PlayerReach,
};
use crate::r#match::events::EventCollection;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::defender_census::TakeRule;
use crate::r#match::player::events::PlayerEvent;
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::{MatchContext, MatchPlayer, PassOriginRestart, PlayerSide};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::BoxPassDiag;
use nalgebra::Vector3;

/// **The interception duel, priced as a contest.**
///
/// # The defect this fixes
///
/// `try_intercept` scored the chance as `sc::interception(defender)` and
/// nothing else — the man who PLAYED the pass did not appear in it at
/// all. So the rate was a property of one side's ability rather than of
/// the duel between two, and it walked straight up the pyramid with
/// squad quality: measured over 300 matches at each level with EQUAL
/// squads, interceptions ran 13.9 per team at level 4 against 31.7 at
/// level 18, and pass accuracy fell the other way, 89.6% → 79.2%.
///
/// Both of those are backwards. Real football's interception count does
/// not move between divisions, and better passers complete MORE of their
/// passes, not fewer. What actually happens as the standard rises is that
/// the defending improves and the passing improves with it, and the two
/// cancel — which is precisely what a contest does and an absolute skill
/// term cannot.
///
/// # The model
///
/// The same shape as [`SaveModel::skill_multiplier`], for the same
/// reason. An evenly-matched duel resolves to `FLOOR + SLOPE/2` at EVERY
/// level, so the population rate is a property of these constants and not
/// of the standard of football; the edge either man carries is a spread
/// around it. `sc::passing_execution` is the counter-skill because that
/// is what makes a pass hard to read and hard to reach: weight, lane and
/// disguise.
///
/// The duel says WHO wins a read; how often a read is won at all is
/// [`InterceptionContest`], and the check that matters after any change
/// to either is that `int/tm` in `dev_match levels` is flat across the
/// sweep.
pub(crate) struct InterceptionDuel;

impl InterceptionDuel {
    /// Chance multiplier for the worst possible reader of the game
    /// against the best possible delivery.
    const FLOOR: f32 = 0.40;
    /// Width of the duel axis. `FLOOR + SLOPE/2` = **0.66**, which is
    /// what `sc::interception` returned for a mid-pyramid squad — the
    /// level the 0.16 coefficient below was calibrated against.
    const SLOPE: f32 = 0.52;
    /// How much a skill edge is worth. Matches the save contest's own
    /// spread: a 0.38 advantage saturates the axis, and the ±0.2 edges
    /// that occur inside a real squad move the multiplier about ±0.13.
    const SPREAD: f32 = 1.30;

    /// Multiplier an evenly-matched duel resolves to. Quoted so callers
    /// and tests can name the population anchor instead of re-deriving
    /// it from the two constants above.
    #[allow(dead_code)] // quoted anchor: read by tests and by calibration notes
    pub(crate) const PARITY: f32 = Self::FLOOR + Self::SLOPE * 0.5;

    #[inline]
    pub(crate) fn advantage(interceptor: f32, delivery: f32) -> f32 {
        let edge = interceptor.clamp(0.0, 1.0) - delivery.clamp(0.0, 1.0);
        let advantage = (0.5 + edge * Self::SPREAD).clamp(0.0, 1.0);
        Self::FLOOR + advantage * Self::SLOPE
    }
}

/// **The take itself: one roll per man, at his closest approach.**
///
/// [`InterceptionDuel`] prices who wins a read; this prices whether a
/// man the ball actually passes gets his foot on it. Every opponent the
/// ball draws level with rolls once, on that tick, against how far he
/// has to reach for it, how hard it was struck, how high it is and how
/// long he has had since it left the boot.
///
/// # What it replaces
///
/// One roll per PASS, latched on the first tick anybody came within 5.5u
/// of the ball. Booked over 100 fixtures at L14 (`dev_match stats`, PASS
/// LANE CENSUS) that roll was made 1464 times a match at a mean 0.52 m
/// from the ball — the man standing on the passer as he struck it, not
/// the man downstream the ball was played through — at p=0.046, and it
/// was the only roll the pass got. The defender the ball then rolled
/// through at 40 cm had no contest at all: of the passes that came
/// within a metre of an opponent on the way, 85% were completed anyway.
pub(crate) struct InterceptionContest;

impl InterceptionContest {
    /// **Clean possession happens at the foot**: 8u = 1 m, a stride.
    /// Deliberately inside the pass block's 14u lunge corridor, because
    /// that channel is the stretch — a leg thrown at the ball, which
    /// deflects it and leaves it loose. Taking a ball cleanly out of
    /// flight from a metre and a half away is the generosity that had
    /// midfielders intercepting 8 passes a match against a real ~1.
    pub const REACH: f32 = 8.0;
    /// **The most ground a man will give up to contest a pass**: 24u =
    /// 3 m. He steps into the lane; he does not abandon his position to
    /// make a cover run for it.
    ///
    /// Without a bound the arithmetic is a full sprint for the whole
    /// flight — on a 20 m pass that is eight metres of lateral closing,
    /// so every opponent within eight metres of the line priced as
    /// reachable. The passer refused lanes that were in fact open, and
    /// passes into the box fell 35% for midfielders while the balls he
    /// did play were cut out at 30% against a priced 50%.
    pub(crate) const STEP_IN: f32 = 24.0;
    /// A driven ball is harder to take cleanly: the chance halves at
    /// 3 u/tick (37 m/s), so a 1 u/tick pass keeps three quarters of it.
    const SPEED_DRAG: f32 = 0.33;
    /// How long after the strike a man needs before he can act on a
    /// pass: a third of a second for the sharpest reader of the game,
    /// seven tenths for the dullest — a reaction and a step, which is the
    /// floor a human body has however well he reads. One clock for both
    /// halves of the question: whether he SETS OFF for the ball at all
    /// (`LooseBallChase`) and how ready his foot is when it draws level
    /// with him, which is nothing until half the clock has run. A pass
    /// played past somebody 3u away is gone before he has moved: with
    /// everybody ready inside 0.3 s, rolls within 0.2 s of the strike
    /// alone took 66 passes a match.
    const READ_QUICK: f32 = 35.0;
    const READ_SLOW: f32 = 70.0;
    /// What a mid-pyramid reader of the game scores — the same reading
    /// [`InterceptionDuel::PARITY`] is pinned to. The clock is quoted
    /// against it so a man is early or late compared with his PEERS
    /// rather than with a fixed 0-20 scale; see [`Self::read_delay`].
    pub(crate) const TYPICAL_READ: f32 = 0.66;
    /// Scale. **Measured, not chosen** — the same argument
    /// [`PassBlock::GAIN`] carries: the population interception rate is
    /// calibrated and the GEOMETRY was what was wrong, so the rate is
    /// held where it was while the rolls move to where the ball actually
    /// passes a man.
    ///
    /// Titrated on the level sweep (fixtures at each of levels 4-18),
    /// which is the reading that matters because it shows the rate AND
    /// whether it walks up the pyramid. At 0.70 the contest ran 50-67
    /// interceptions a team against the 30-38 the one-roll-per-pass
    /// model ran over the same sweep.
    ///
    /// ⚠ RE-TITRATED 0.40 → 0.30, AND THE GEOMETRY IS WHY.
    ///
    /// Two contests the contest did not used to hold were added: a man
    /// inside the receiver's last stride and a half now contests the
    /// overlap instead of being removed from it, and a man already
    /// standing in the lane when it was struck runs the short read clock.
    /// Both are physical, both are wanted, and both raise the number of
    /// encounters rather than the rate of any one of them — measured, the
    /// `60+` band's probability held at 0.152 → 0.155 while its rolls went
    /// 424 → 475 a match. The sweep drifted to 36.6-51.9 with the gain
    /// left alone.
    ///
    /// This constant is what the sweep is titrated with, so it is what
    /// moves. Removing the new contacts to hold the total instead would
    /// be putting the geometry back.
    /// With the foot trap separated from a stretch, 0.30 gave 54
    /// interceptions per side at level 14. Keep a lunge harder to win.
    const GAIN: f32 = 0.135;
    pub(crate) const MIN_SPEED: f32 = 0.20;
    /// Nothing is a certainty.
    pub(crate) const CAP: f32 = 0.95;
    /// How much of the read a man played THROUGH does not have to do.
    ///
    /// [`Self::READ_QUICK`]/[`Self::READ_SLOW`] price a reaction AND a
    /// step, which is the right clock for a man who has to go to the
    /// lane. A ball rolled between a standing defender's feet asks him
    /// for the foot only, and he is not made ready by the same clock.
    const SET_READ_MULT: f32 = 0.50;

    /// **Was he standing in the lane when it was struck?**
    ///
    /// `perp_at_strike` is his distance from the pass line at the moment
    /// the ball left the boot — not where he is when it draws level with
    /// him. That distinction is the whole carve-out: asked at the
    /// crossing it is not a distinction at all, because a roll only
    /// happens inside [`Self::REACH`] (8u) and the census mean miss at a
    /// roll is 3.2u, so three quarters of every roll in the match would
    /// take the short clock. Measured that way it was worth **+9.9
    /// interceptions per team per match** — a near-global halving of the
    /// read wearing a carve-out's clothes.
    ///
    /// Strictly inside the claim band, because [`Self::closing_miss`]
    /// floors at exactly `LOOSE_CLAIM_DISTANCE`.
    #[inline]
    pub fn is_set_for_it(perp_at_strike: f32) -> bool {
        perp_at_strike < LOOSE_CLAIM_DISTANCE
    }

    /// The same skill-adjusted clock governs the first step and contact.
    #[inline]
    pub fn chase_delay(read: f32, set: bool) -> f32 {
        Self::read_delay(read) * if set { Self::SET_READ_MULT } else { 1.0 }
    }

    /// Ticks after a strike before a man has read the ball.
    ///
    /// `read` is his interception composite, which walks with the division
    /// unless the squads were measured against the standard of the match
    /// (`MatchStandard::measure`): [`InterceptionDuel`] cancels because it
    /// scores a DIFFERENCE, while a clock scored on one man's ability has
    /// nothing on the passer's side to cancel it — read absolutely it ran
    /// 37 interceptions a team at level 4 against 72 at level 18.
    #[inline]
    pub fn read_delay(read: f32) -> f32 {
        Self::READ_SLOW - (Self::READ_SLOW - Self::READ_QUICK) * read.clamp(0.0, 1.0)
    }

    /// **How near the pass line he will be when the ball draws level
    /// with him**, given where he stands now (`perp` off the line), how
    /// long the ball takes to get there, and how quickly he reads it.
    ///
    /// The one place this is worked out, because the passer prices a
    /// lane with it before the ball is struck and the census books it
    /// afterwards — an estimate the two disagreed on would be a passer
    /// playing into a lane nobody could explain. A man who has to move
    /// settles a stride off the line, the loose-ball claim band, rather
    /// than arriving exactly on it.
    pub fn closing_miss(perp: f32, arrives: f32, read: f32, max_speed: f32) -> f32 {
        let delay = Self::read_delay(read);
        let closing = ((arrives - delay).max(0.0) * max_speed).min(Self::STEP_IN);
        if closing > 0.0 {
            (perp - closing).max(perp.min(LOOSE_CLAIM_DISTANCE))
        } else {
            perp
        }
    }

    /// `read` is the man's interception composite and `delivery` the
    /// passer's execution — the two halves of [`InterceptionDuel`].
    /// `set` is [`Self::is_set_for_it`] on his distance from the lane AT
    /// THE STRIKE — the caller owns that reading, because only the caller
    /// knows where he was standing then.
    #[allow(clippy::too_many_arguments)]
    pub fn chance(
        miss: f32,
        speed: f32,
        ticks_since_strike: f32,
        height: f32,
        read: f32,
        delivery: f32,
        set: bool,
    ) -> f32 {
        let stretch = (miss / Self::REACH).clamp(0.0, 1.0);
        let reach = 1.0 - stretch * stretch;
        let pace = 1.0 / (1.0 + speed.max(0.0) * Self::SPEED_DRAG);
        let half = Self::chase_delay(read, set) * 0.5;
        let t = ((ticks_since_strike - half) / half).clamp(0.0, 1.0);
        let ready = t * t * (3.0 - 2.0 * t);
        let skill = InterceptionDuel::advantage(read, delivery);
        // A planted foot stops a low ball through the stance much more
        // reliably than a lunge. Fade the advantage over half a metre,
        // and for a driven delivery or one above the ankles.
        let feet = (1.0 - (miss / 4.0).powi(2)).max(0.0);
        let low = ((0.5 - height) / 0.3).clamp(0.0, 1.0);
        let trap = if set {
            (1.6 - speed).clamp(0.0, 1.0)
        } else {
            (0.75 - speed).clamp(0.0, 0.5)
        };
        let gain = Self::GAIN + 0.83 * feet * low * trap;
        (reach * pace * ready * skill * gain).clamp(0.0, Self::CAP)
    }
}

/// A pass in flight, as the interception contest sees it: who played it,
/// who it is going to, and the geometry shared by every defender's roll.
struct InterceptionWindow<'a> {
    passer: &'a MatchPlayer,
    #[cfg(feature = "match-logs")]
    target: &'a MatchPlayer,
    receiver_gap: f32,
    receiving: bool,
    speed: f32,
    dir: Vector3<f32>,
    since_strike: f32,
    minute: u32,
    delivery: f32,
}

impl Ball {
    /// Every opponent the ball draws level with gets one go at it — see
    /// [`InterceptionContest`]. Runs only on unowned balls in flight.
    pub fn try_intercept(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        // A ball in a keeper's gloves is neither owned nor in flight, but
        // guard it explicitly — it is the one state where "unowned" could
        // ever be wrong.
        if self.current_owner.is_some() || self.held_in_hands || self.flags.in_flight_state == 0 {
            return;
        }
        // A PASS — a ball on its way to a named man. A dribbler's heavy
        // touch also leaves the ball unowned and moving, with the man
        // closing him down half a metre away, and measured that was 787
        // rolls a match at 0.47 m filed as interceptions: it is the
        // tackle's business, not this contest's.
        if self.pass_target_player_id.is_none() {
            return;
        }
        // A delivery whose aerial contest is already decided priced every
        // defender in the box before the ball left the boot; rolling for
        // a cut-out on top is the double jeopardy the heading states carve
        // out for `aerial_contest_winner`. See [`AerialDelivery`].
        if self.aerial_delivery.is_some() {
            return;
        }
        // Beyond any human being. The ceiling belongs to the PLAYER
        // (`AerialReach::ceiling`) and the chance falls away toward it in
        // the loop below; this only skips the loop for balls nobody could
        // reach.
        if self.position.z > AerialReach::ceiling(20.0) {
            return;
        }
        // A SHOT IS NOT A PASS. A defender getting a body in front of a
        // strike is `try_block_shot`: one roll per shot, a real corridor, a
        // deflection rather than a clean pick-up. Left to this site, 72.6%
        // of shots were once claimed clean mid-flight. `cached_shot_target`
        // is set at the strike and cleared the moment anybody touches the
        // ball, so a parried or deflected shot is a genuine loose ball
        // again and IS interceptable from here.
        if self.cached_shot_target.is_some() {
            return;
        }
        let Some(window) = self.interception_window(players) else {
            return;
        };

        // Capture the lane once, before the next player decision. Projecting
        // a player's latest velocity backwards through a turn made his
        // reaction time change while the same pass was in flight.
        if self.intercept_set.is_none() {
            let mut set = 0;
            for (slot, player) in players.iter().enumerate() {
                let offset = player.position - self.position;
                let perp = (offset.x * window.dir.y - offset.y * window.dir.x).abs();
                if offset.dot(&window.dir) >= 0.0 && InterceptionContest::is_set_for_it(perp) {
                    set |= 1u64 << slot;
                }
            }
            self.intercept_set = Some(set);
        }

        for (slot, player) in players.iter().enumerate() {
            // A man down injured, or getting up from a challenge he
            // missed, cuts nothing out.
            if player.team_id == window.passer.team_id
                || player.off_pitch
                || !player.can_play_ball()
                || (player.tactical_position.current_position.is_goalkeeper()
                    && player.state.is_committed_action())
            {
                continue;
            }
            let bit = 1u64 << slot;
            if self.intercept_rolled & bit != 0 {
                continue;
            }
            if self.intercept_at_crossing(player, bit, &window, context, events) {
                return;
            }
        }
    }

    /// Who played the ball, who it is going to, and the flight's own
    /// geometry — everything the crossing test needs that does not change
    /// from one defender to the next.
    fn interception_window<'p>(
        &self,
        players: &'p [MatchPlayer],
    ) -> Option<InterceptionWindow<'p>> {
        // Who played it: for the opposing side, and for the other half of
        // the duel.
        let passer = self
            .previous_owner
            .and_then(|id| players.iter().find(|p| p.id == id))?;
        // The receiver's first playable touch ends the flight. A defender
        // can get there first even if the ball has yet to draw level with him.
        let target = self
            .pass_target_player_id
            .and_then(|id| players.iter().find(|p| p.id == id))?;
        let receiver_gap =
            (self.position.x - target.position.x).hypot(self.position.y - target.position.y);

        // The loose-ball claim scan takes over at walking pace.
        let speed = (self.velocity.x * self.velocity.x + self.velocity.y * self.velocity.y).sqrt();
        if speed < InterceptionContest::MIN_SPEED {
            return None;
        }
        let dir = Vector3::new(self.velocity.x, self.velocity.y, 0.0) / speed;
        let since_strike = self
            .current_tick_cached
            .saturating_sub(self.last_release_tick) as f32;
        let minute = sc::minute_from_ticks(self.current_tick_cached);
        let delivery = sc::passing_execution(passer, minute);
        Some(InterceptionWindow {
            passer,
            #[cfg(feature = "match-logs")]
            target,
            receiver_gap,
            receiving: receiver_gap <= CONTROL_DISTANCE && PlayerReach::can_receive(self, target),
            speed,
            dir,
            since_strike,
            minute,
            delivery,
        })
    }

    /// One defender's one go at the ball as it draws level with him.
    /// Returns true when he takes it.
    fn intercept_at_crossing(
        &mut self,
        player: &MatchPlayer,
        bit: u64,
        window: &InterceptionWindow<'_>,
        context: &MatchContext,
        events: &mut EventCollection,
    ) -> bool {
        // How far a man moves in a tick, so the crossing test still finds
        // one running alongside the ball.
        const STRIDE: f32 = 0.7;
        let dx = player.position.x - self.position.x;
        let dy = player.position.y - self.position.y;
        // Positive while the ball is still travelling toward him.
        let along = dx * window.dir.x + dy * window.dir.y;
        // His roll is at his closest approach — the tick the ball draws
        // level with him. A man it was already moving away from (the
        // presser it was played past at the kick, a chaser behind it)
        // never crosses, so never rolls.
        if along < -(window.speed + STRIDE) {
            return false;
        }
        let miss = if along > 0.0 {
            // There won't be a crossing tick once the receiver takes it.
            // Contest only a ball already at the defender's foot, using
            // the actual gap instead of a hypothetical future crossing.
            if !window.receiving || !PlayerReach::can_touch(self, player) {
                return false;
            }
            dx.hypot(dy)
        } else {
            (dx * window.dir.y - dy * window.dir.x).abs()
        };
        #[cfg(feature = "match-logs")]
        if let Some(census) = self.lane_census.as_mut() {
            census.note_zone_gap(miss, window.since_strike, window.receiver_gap);
            if window.since_strike >= 20.0 {
                census.note_gap(miss);
            }
        }
        if miss > InterceptionContest::REACH {
            return false;
        }
        if window.receiving && miss >= window.receiver_gap {
            return false;
        }
        // One go, whatever the height: a ball over his head at the
        // crossing was his moment too.
        self.intercept_rolled |= bit;
        let height_factor =
            AerialReach::reach_difficulty(self.position.z, player.skills.physical.jumping);
        if height_factor <= 0.0 {
            return false;
        }
        let read = sc::interception(player, window.minute);
        // A player deliberately stepping into the lane can set his foot
        // on a roller anywhere on the pitch once he has read the pass.
        // Only a player already set at the kick gets the shorter reaction.
        let set = self.intercept_set.is_some_and(|mask| mask & bit != 0);
        let prepared = window.since_strike >= InterceptionContest::read_delay(read)
            && PlayerReach::can_touch(self, player)
            && (player.state.is_intercepting()
                || window.receiving
                || context
                    .penalty_area(player.side == Some(PlayerSide::Left))
                    .contains(&self.position));
        let chance = InterceptionContest::chance(
            miss,
            window.speed,
            window.since_strike,
            self.position.z,
            read,
            window.delivery,
            set || prepared,
        ) * height_factor;
        let fires = context.rng.unit_f32() < chance;
        #[cfg(feature = "match-logs")]
        {
            let flat = |a: Vector3<f32>, b: Vector3<f32>| (a.x - b.x).hypot(a.y - b.y);
            lane_diag::LaneDiag::note_roll(
                chance,
                miss,
                window.since_strike,
                fires,
                flat(self.position, window.target.position),
                flat(self.position, self.last_release_position),
                flat(player.position, window.target.position),
                window.speed,
                self.lane_census
                    .as_ref()
                    .and_then(|c| c.perp_at_strike(player.id)),
                InterceptionContest::REACH,
                &player.state,
            );
        }
        if !fires {
            return false;
        }
        #[cfg(feature = "match-logs")]
        {
            let in_box = context.penalty_area(true).contains(&self.position)
                || context.penalty_area(false).contains(&self.position);
            BoxPassDiag::note_cut_out(in_box);
            context.defender_census.borrow_mut().tag_take(
                TakeRule::Interception,
                player.id,
                self.current_tick_cached,
            );
        }
        self.take_intercepted(player, events);
        true
    }

    /// The ball is his, under his touch where he met it: it leaves the
    /// contact at his pace rather than lying dead or running on along the
    /// pass — see [`Ball::touch`].
    fn take_intercepted(&mut self, interceptor: &MatchPlayer, events: &mut EventCollection) {
        // A ball taken above standing reach is taken in the air. The ball
        // code holds the squad immutably, so it asks for the jump rather
        // than performing it — see `PlayerEvent::Leap`.
        let leap = AerialReach::leap_for(self.position.z, interceptor.skills.physical.jumping);
        if leap > 0.0 {
            events.add_player_event(PlayerEvent::Leap(interceptor.id, leap));
        }
        #[cfg(feature = "match-logs")]
        {
            FlightDiag::note_intercept(
                self.position.z,
                AerialReach::STANDING,
                interceptor.is_airborne() || leap > 0.0,
            );
            StrikeCensus::note_grant(GrantPath::CONTEST, self.position.z);
            self.open_arrival(GrantPath::CONTEST, interceptor.position);
        }
        self.current_owner = Some(interceptor.id);
        self.touch(interceptor.id, Carrier::of(interceptor));
        self.pass_target_player_id = None;
        self.flags.in_flight_state = 0;
        self.claim_cooldown = 15;
        self.cached_shot_target = None;
        let tick = self.current_tick_cached;
        self.record_touch(interceptor.id, interceptor.team_id, tick, true);
        self.offside_snapshot = None;
        self.pass_origin_restart = PassOriginRestart::OpenPlay;
        events.add_ball_event(BallEvent::Intercepted(interceptor.id));
    }
}

#[cfg(test)]
mod interception_duel_tests {
    use super::InterceptionDuel;

    /// **The population interception rate must not be a function of the
    /// division.** This is the whole point of the contest: an evenly
    /// matched duel resolves to the same multiplier whether it is two
    /// fourth-tier players or two internationals, so the rate the 0.16
    /// coefficient was calibrated against survives everywhere.
    ///
    /// It is also the guard on a load-bearing number. The turnover volume
    /// this site produces is what keeps attacking sequences noisy, and
    /// cutting it has been measured driving goals to 8-11 a match — so a
    /// change here that quietly moves parity moves the whole engine.
    #[test]
    fn an_even_duel_resolves_identically_at_every_level() {
        for level in [0.20_f32, 0.35, 0.50, 0.66, 0.80, 0.95] {
            let even = InterceptionDuel::advantage(level, level);
            assert!(
                (even - InterceptionDuel::PARITY).abs() < 1e-6,
                "parity at {level} was {even}, expected {}",
                InterceptionDuel::PARITY
            );
        }
    }

    /// The reader of the game still beats the poor passer, and the good
    /// passer still beats the poor reader — the contest is a spread
    /// around parity, not a flattening of the skill axis.
    #[test]
    fn the_edge_still_decides_the_duel() {
        let sharp_vs_sloppy = InterceptionDuel::advantage(0.80, 0.40);
        let sloppy_vs_sharp = InterceptionDuel::advantage(0.40, 0.80);
        assert!(sharp_vs_sloppy > InterceptionDuel::PARITY);
        assert!(sloppy_vs_sharp < InterceptionDuel::PARITY);
        // Symmetric about parity, so neither side of the duel is
        // structurally favoured the way the old one-sided form was.
        let above = sharp_vs_sloppy - InterceptionDuel::PARITY;
        let below = InterceptionDuel::PARITY - sloppy_vs_sharp;
        assert!((above - below).abs() < 1e-6, "{above} vs {below}");
    }

    /// Monotone in both arguments, and bounded — a defender who cannot
    /// read the game at all still gets something, and the best reader
    /// alive against the worst delivery does not get a certainty.
    #[test]
    fn the_axis_is_monotone_and_bounded() {
        let mut previous = 0.0;
        for step in 0..=20 {
            let skill = step as f32 / 20.0;
            let v = InterceptionDuel::advantage(skill, 0.5);
            assert!(v >= previous, "not monotone at {skill}");
            assert!((0.0..=1.0).contains(&v), "out of range at {skill}: {v}");
            previous = v;
        }
        assert!(InterceptionDuel::advantage(0.0, 1.0) > 0.0);
        assert!(InterceptionDuel::advantage(1.0, 0.0) < 1.0);
    }
}

#[cfg(test)]
mod interception_contest_tests {
    use super::InterceptionContest;

    const READY: f32 = 100.0;

    /// A man who had to move to it: the ordinary case, and the one the
    /// read clock is written for.
    fn chance(miss: f32, speed: f32, ticks: f32, height: f32, read: f32, delivery: f32) -> f32 {
        InterceptionContest::chance(miss, speed, ticks, height, read, delivery, false)
    }

    /// …and one who was already standing in the lane when it was struck.
    fn chance_set(miss: f32, speed: f32, ticks: f32, height: f32, read: f32, delivery: f32) -> f32 {
        InterceptionContest::chance(miss, speed, ticks, height, read, delivery, true)
    }

    #[test]
    fn the_extra_control_is_for_a_roller_at_his_feet() {
        let rolled = |miss, height| chance_set(miss, 0.55, READY, height, 0.5, 0.5);
        let clean = rolled(0.0, 0.1);
        assert!(clean > 0.5 && clean < InterceptionContest::CAP);
        assert!(clean > 2.0 * rolled(0.0, 0.6));
        assert_eq!(rolled(4.0, 0.1), rolled(4.0, 0.6));
        assert_eq!(
            chance_set(0.0, 2.0, READY, 0.1, 0.5, 0.5),
            chance_set(0.0, 2.0, READY, 0.6, 0.5, 0.5)
        );
    }

    /// A ball through an even reader's feet is a real chance — not a
    /// certainty, and worth several times one he has to stretch for.
    /// The LEVEL is calibration and lives in `GAIN`, titrated on the
    /// level sweep, so this pins the shape and only bounds the level.
    #[test]
    fn a_ball_through_his_feet_is_a_real_chance() {
        let feet = chance(0.0, 1.0, READY, 1.0, 0.5, 0.5);
        assert!((0.05..=0.50).contains(&feet), "{feet}");
        let stretch = chance(InterceptionContest::REACH * 0.75, 1.0, READY, 1.0, 0.5, 0.5);
        assert!(feet > stretch * 2.0, "{feet} vs {stretch}");
    }

    /// The further he has to reach the less he gets, down to nothing at
    /// the edge of a stride and a leg.
    #[test]
    fn the_chance_falls_with_the_stretch_to_zero_at_the_edge() {
        let mut previous = f32::MAX;
        for step in 0..=12 {
            let miss = step as f32;
            let p = chance(miss, 1.0, READY, 1.0, 0.5, 0.5);
            assert!(p <= previous, "not monotone at {miss}u");
            previous = p;
        }
        assert_eq!(
            chance(InterceptionContest::REACH, 1.0, READY, 1.0, 1.0, 0.0),
            0.0
        );
        assert_eq!(
            chance(InterceptionContest::REACH + 5.0, 1.0, READY, 1.0, 1.0, 0.0),
            0.0
        );
    }

    /// A driven ball is harder to take cleanly than a rolled one.
    #[test]
    fn a_driven_ball_is_harder() {
        let rolled = chance(0.0, 0.5, READY, 1.0, 0.5, 0.5);
        let driven = chance(0.0, 2.5, READY, 1.0, 0.5, 0.5);
        assert!(rolled > driven * 1.3, "{rolled} vs {driven}");
    }

    /// Nothing at the instant of the strike, everything once he has read
    /// it: the presser the ball is played past is not an interceptor.
    ///
    /// Measured at a STRETCH, because a man the ball is rolled through
    /// runs the shorter clock — see the test below.
    #[test]
    fn he_needs_time_to_read_it() {
        let reach = InterceptionContest::REACH * 0.9;
        assert_eq!(chance(reach, 1.0, 0.0, 1.0, 1.0, 0.0), 0.0);
        assert_eq!(chance(reach, 1.0, 15.0, 1.0, 1.0, 0.0), 0.0);
        let early = chance(reach, 1.0, 30.0, 1.0, 0.5, 0.5);
        let late = chance(reach, 1.0, 100.0, 1.0, 0.5, 0.5);
        assert!(early < late * 0.2, "{early} vs {late}");
        assert_eq!(late, chance(reach, 1.0, 300.0, 1.0, 0.5, 0.5));
    }

    /// …and the man who was ALREADY IN THE LANE when it was struck is
    /// ready sooner than the man who had to go to it. The long clock
    /// prices a reaction and a step; he only has to move the foot.
    ///
    /// ⚠ The reading is his distance from the lane AT THE STRIKE, not at
    /// the crossing. Keyed to the crossing it is not a carve-out at all:
    /// a roll only happens inside `REACH`, so almost every roll in the
    /// match takes the short clock.
    #[test]
    fn a_man_already_in_the_lane_asks_less_of_his_read() {
        assert!(InterceptionContest::is_set_for_it(0.0));
        assert!(!InterceptionContest::is_set_for_it(
            InterceptionContest::REACH * 0.9
        ));
        // Same geometry at the crossing, same everything: only whether he
        // was standing there when it left the boot.
        let stood = chance_set(0.0, 1.0, 20.0, 1.0, 0.5, 0.5);
        let ran_in = chance(0.0, 1.0, 20.0, 1.0, 0.5, 0.5);
        assert!(stood > 0.0, "a man set for it had no chance at all");
        assert_eq!(ran_in, 0.0, "a man still closing is not ready that early");
    }

    /// The sharper reader is on it sooner — a third of a second for the
    /// best against seven tenths for the worst, and the ready curve
    /// follows. Quoted against his PEERS, so the clock is the same at
    /// every level of the pyramid.
    #[test]
    fn the_sharper_reader_is_ready_sooner() {
        assert!(InterceptionContest::read_delay(1.0) < InterceptionContest::read_delay(0.0));
        assert!((InterceptionContest::read_delay(1.0) - 35.0).abs() < 1e-6);
        assert!((InterceptionContest::read_delay(0.0) - 70.0).abs() < 1e-6);
        let reach = InterceptionContest::REACH * 0.9;
        let sharp = chance(reach, 1.0, 30.0, 1.0, 0.9, 0.5);
        let dull = chance(reach, 1.0, 30.0, 1.0, 0.3, 0.5);
        assert!(sharp > dull * 2.0, "{sharp} vs {dull}");
    }

    /// The best reader alive against the worst delivery, a ball rolled
    /// gently onto his boot: the top of the axis, and still not a
    /// certainty.
    #[test]
    fn nothing_is_a_certainty() {
        let best = chance(0.0, 0.25, READY, 1.0, 1.0, 0.0);
        assert!(best < InterceptionContest::CAP, "{best}");
        let worst = chance(0.0, 0.25, READY, 1.0, 0.0, 1.0);
        assert!(best > worst * 2.0, "{best} vs {worst}");
    }
}
