//! **One side's duty assignment pass** — the ranking that turns "where
//! is the line?" into "where is my man?".
//!
//! `DutyAssigner` runs once per defending side per refresh. It ranks
//! the opponents worth worrying about, nominates the presser, assigns
//! box runners before cover and other marks, and gives everybody left over
//! the zone. The reach / depth / bias constants that decide who is
//! eligible for what are the associated consts below; the ranking
//! primitive they are fed to lives in [`matcher`](super::matcher).
//!
//! See [`defence`](super::defence) for why any of this exists.

use crate::r#match::MatchPlayer;
use crate::r#match::engine::context::PenaltyArea;
use crate::r#match::engine::teamplay::plans::defence::{DefensiveDuty, DefensivePlan, MAX_UNIT};
use crate::r#match::player::strategies::team::KeeperVoice;
use crate::r#match::shared_states::MarkEngagement;
use crate::r#match::{MatchContext, MatchField, PlayerSide};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::DefenceDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperOrgDiag;
use nalgebra::Vector3;
#[cfg(feature = "match-logs")]
use std::sync::atomic::AtomicU64;

/// Most opponents worth ranking as threats.
const MAX_THREATS: usize = 10;

#[cfg(feature = "match-logs")]
static MARK_CENSUS: [AtomicU64; 11] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];

/// The defending unit this side can give jobs to.
struct DefensiveUnit {
    positions: [(u32, Vector3<f32>, bool, bool); MAX_UNIT],
    len: usize,
}

impl DefensiveUnit {
    fn members(&self) -> &[(u32, Vector3<f32>, bool, bool)] {
        &self.positions[..self.len]
    }
}

#[derive(Clone, Copy, Default)]
struct Threat {
    id: u32,
    position: Vector3<f32>,
    score: f32,
    box_runner: bool,
}

/// The ranked opponents worth marking, most dangerous first.
struct ThreatList {
    threats: [Threat; MAX_THREATS],
    len: usize,
}

impl ThreatList {
    fn ranked(&self) -> &[Threat] {
        &self.threats[..self.len]
    }
}

#[derive(Default)]
struct DutyCensus {
    #[cfg(feature = "match-logs")]
    markers: usize,
    #[cfg(feature = "match-logs")]
    press: usize,
    #[cfg(feature = "match-logs")]
    cover: usize,
    #[cfg(feature = "match-logs")]
    marks: usize,
    #[cfg(feature = "match-logs")]
    unreachable: usize,
    #[cfg(feature = "match-logs")]
    skipped_depth: usize,
}

/// One side's duty assignment pass.
pub(super) struct DutyAssigner<'a> {
    pub(super) field: &'a MatchField,
    pub(super) team_id: u32,
    /// How loud the man behind this back line is — see [`KeeperVoice`].
    pub(super) keeper_voice: f32,
    pub(super) tick: u64,
    pub(super) grip: f32,
}

impl DutyAssigner<'_> {
    /// Furthest a defender will travel to pick a man up (~19 m).
    ///
    /// Must not exceed `MARK_BREAK_DISTANCE`, the distance at which he
    /// actually breaks shape to go. An assignment beyond it is worse than
    /// no assignment: the marker holds the duty and never acts on it,
    /// while the exclusivity that makes this module work stops anybody
    /// else being given the same man. Measured at 175u against a 150u
    /// break: midfielders sat **13 m** from the defender nominally
    /// marking them, unmarked in every sense that matters, and free to
    /// carry and shoot — which is most of why they took 75% of all shots.
    const MARK_REACH: f32 = 150.0;
    /// How heavily an assignment that would pull a defender UPFIELD out of
    /// his line counts against him, per unit of displacement. 0.9 nearly
    /// doubles the depth term in the matcher's distance, so a man in front
    /// of the back four goes to whoever is already in front of the back
    /// four. See the note in `nearest_free`.
    const LAYER_BIAS: f32 = 0.9;
    /// The presser has to be able to actually get there (~25 m).
    pub(super) const PRESS_REACH: f32 = 200.0;
    /// What a candidate for the PRESS duty is charged for being on a
    /// tackle cooldown, in the same units as the distance he is ranked
    /// by. 60u ≈ 7.5 m — comfortably more than the incumbency discount
    /// (32u), so a man who has just gone to ground is displaced by any
    /// team-mate who is genuinely in the picture, and keeps the job when
    /// he is the only one there.
    pub(super) const NOT_READY_SURCHARGE: f32 = 60.0;
    /// Cover sits within this of the carrier (~17 m).
    const COVER_REACH: f32 = 140.0;
    /// How far from our own goal an opponent can be and still be somebody
    /// the BACK LINE takes responsibility for, as a fraction of the pitch
    /// length. 0.34 ≈ 36 m — the defensive third and the approach to it.
    ///
    /// Was 0.62, which is 65 m: two thirds of the pitch. That made every
    /// central midfielder standing in midfield a "threat" a centre-back
    /// was assigned to, and because assignments are exclusive it did so
    /// at the cost of somebody who was actually in the box. It did not
    /// even produce marking — a defender will not follow a midfielder
    /// upfield of the ball (the goal-side guarantee in `DefensiveRecovery`
    /// correctly refuses to), so the assignment resolved as a man
    /// standing **10.9 m** from the player he was nominally marking while
    /// that player carried the ball and shot.
    ///
    /// Midfield is picked up by midfielders. A back four marks the people
    /// in and around its own box, and leaving the deep-lying passer to
    /// somebody else is the correct answer rather than a concession.
    const THREAT_DEPTH: f32 = 0.34;

    /// …and how near the BALL an opponent has to be to be somebody's
    /// problem wherever on the pitch he is standing.
    ///
    /// # Why depth alone is not enough
    ///
    /// [`Self::THREAT_DEPTH`] answers "is he dangerous to our goal",
    /// which is one half of what a defending team marks. The other half
    /// is the press: when the ball is in midfield the men who matter are
    /// the ones the carrier can find with his next pass, and they are
    /// 30-40 m from our goal, not 10.
    ///
    /// With depth as the only door, a side defending in midfield had
    /// **one presser, one cover and nobody else with a job at all** —
    /// measured, 2.8 of 8 unit members on an individual duty, and every
    /// state-level press entry is additionally gated on being the single
    /// best chaser. The opposition passed and carried through the centre
    /// completely unopposed: `prog_carries` 38 per midfielder per match
    /// against a real 1-2, `succ_dribbles` 9.2 against ~0.5, and 58% of
    /// attackers in our own third with nobody within 3 m. From the stands
    /// that is "nobody presses, they just run at the goal and shoot",
    /// which is exactly how it was reported.
    ///
    /// 200u = 25 m — the radius a pressing unit really covers around the
    /// ball. Deliberately generous: the assignment is exclusive and every
    /// marker still has to be within [`Self::MARK_REACH`] of his man, so
    /// a threat nobody can reach costs a ranking slot and nothing else.
    const BALL_THREAT_RADIUS: f32 = 200.0;

    /// What the keeper's shout is worth in the threat ranking.
    ///
    /// `threat_score` tops out a little under 2.0 (1.0 for standing on
    /// the goal line, +0.45 for running at it, +0.35 for being next to
    /// the ball, +0.18 for being a forward), so 4.0 is decisive by
    /// construction. That is deliberate and it is the football: a keeper
    /// shouting about the man nobody has picked up on his six-yard line
    /// is not one input among several to be weighed, he is telling
    /// somebody to go.
    const KEEPER_CALL_BONUS: f32 = 4.0;

    pub(super) fn assign(&self, plan: &mut DefensivePlan, owner_team: Option<u32>) {
        let previous = *plan;
        *plan = DefensivePlan::idle();

        let Some(side) = self
            .field
            .players
            .iter()
            .find(|p| p.team_id == self.team_id && !p.off_pitch)
            .and_then(|p| p.side)
        else {
            return;
        };
        let field_width = self.field.size.width as f32;
        let own_goal = Vector3::new(
            match side {
                PlayerSide::Left => 0.0,
                PlayerSide::Right => field_width,
            },
            self.field.size.height as f32 / 2.0,
            0.0,
        );
        // Toward the opponent goal — the axis an assignment can pull a
        // defender along, and the one `nearest_free` charges for.
        let forward = side.forward_dir_x();

        let mut _census = DutyCensus::default();
        let Some(unit) = self.build_unit(&mut _census) else {
            return;
        };
        plan.active = true;

        let mut taken = [false; MAX_UNIT];
        // A keeper with the ball in his hands carries nothing anybody can
        // close — the states' own definition of a carrier.
        let carrier = owner_team
            .filter(|t| *t != self.team_id)
            .and(self.field.ball.current_owner)
            .filter(|_| !self.field.ball.held_in_hands)
            .and_then(|id| self.field.players.iter().find(|p| p.id == id))
            .filter(|p| p.team_id != self.team_id);

        let point_of_attack = self.attack_point(carrier, plan);

        let area = PenaltyArea::on_pitch(&self.field.size, side == PlayerSide::Left);
        let threats = self.rank_threats(plan, own_goal, area, &mut _census);
        // A cutback in flight has no carrier to tackle. Keep the markers
        // goal-side of the receivers and send a spare player to the ball.
        // As soon as someone controls it, closing him comes first again.
        let ball = &self.field.ball;
        let protect_runners = carrier.is_none()
            && ball.pass_target_player_id.is_some()
            && area.contains(&ball.position);
        for (duty, urgent) in [(DefensiveDuty::Press, true), (DefensiveDuty::Cover, false)] {
            let mark_first = protect_runners && urgent;
            if !mark_first && let Some(point) = point_of_attack {
                self.assign_pressure(plan, &unit, &mut taken, point, previous, duty, &mut _census);
            }
            self.assign_marks(
                plan,
                &unit,
                &mut taken,
                threats.ranked().iter().filter(|t| t.box_runner == urgent),
                previous,
                forward,
                &mut _census,
            );
            if mark_first && let Some(point) = point_of_attack {
                self.assign_pressure(plan, &unit, &mut taken, point, previous, duty, &mut _census);
            }
        }
        #[cfg(feature = "match-logs")]
        self.note_mark_retention(plan, previous, &threats);
        self.hold_zones(plan, &unit, &taken);
        plan.press_since = if previous.presser() == plan.presser() {
            previous.press_since
        } else {
            self.tick
        };

        #[cfg(feature = "match-logs")]
        DefenceDiag::note_plan_shape(
            _census.markers,
            threats.len,
            _census.skipped_depth,
            _census.unreachable,
            _census.press,
            _census.cover,
            _census.marks,
        );
    }

    fn build_unit(&self, _census: &mut DutyCensus) -> Option<DefensiveUnit> {
        // The defensive unit: the back line AND the midfield.
        //
        // It was defenders only, and that turned out to be the single
        // biggest distortion in the attacking half of the game. A back
        // four cannot mark five attacking players, so the threat ranking
        // spent its exclusive slots on whoever scored highest — the
        // forwards — and every opposing MIDFIELDER was left completely
        // unmarked. Measured: forwards held at 4.0 m by an assigned
        // marker, midfielders at 10.9 m by nobody, and midfielders
        // consequently took **74% of every shot in the game** against a
        // real 32% while forwards took 23% against a real 58%.
        //
        // Midfield is marked by midfielders. Including them is what lets
        // the ranking cover the whole attacking side instead of running
        // out of bodies after the front line.
        //
        // ── …and the FORWARDS are here for the press only ─────────────
        //
        // `can_mark` is what keeps a striker out of his own box: he can
        // never be given a man, ranked as cover, or told to hold a zone.
        // He can be the presser, because that duty is not a marking
        // assignment at all — it is "you are nearest the ball, go".
        //
        // Leaving the front line out of the pool entirely meant it had no
        // defensive job in the model whatsoever. The only door left into
        // `Forward: Pressing` was `is_best_player_to_chase_ball`, a
        // single-player election run across the whole team, and the state
        // measured **0.3% of all AI ticks — 2.2% of a forward's own
        // match**. From the stands that is a front two watching the
        // opposition play out from the back, which is how it was
        // reported.
        let mut positions = [(0u32, Vector3::<f32>::zeros(), false, true); MAX_UNIT];
        let mut len = 0usize;
        for p in self.field.players.iter() {
            if p.team_id != self.team_id || p.off_pitch || !p.can_play_ball() || len == MAX_UNIT {
                continue;
            }
            let pos = p.tactical_position.current_position;
            if pos.is_goalkeeper() {
                continue;
            }
            let can_mark = pos.is_defender() || pos.is_midfielder();
            if !can_mark && MatchContext::press_off() {
                continue; // A/B control — see `MatchContext::press_off`.
            }
            positions[len] = (p.id, p.position, can_mark, p.can_attempt_tackle());
            len += 1;
            #[cfg(feature = "match-logs")]
            {
                _census.markers += can_mark as usize;
            }
        }
        (len > 0).then_some(DefensiveUnit { positions, len })
    }

    fn attack_point(
        &self,
        carrier: Option<&MatchPlayer>,
        plan: &mut DefensivePlan,
    ) -> Option<Vector3<f32>> {
        // ── Where the next touch is going to happen ──────────────────
        //
        // With an opponent on the ball this is simply the man. Without
        // one it is the man the ball is on its way to — and that case is
        // most of a match: measured over 24 fixtures the plan was live on
        // 80% of refreshes but nominated a presser on only **25%**,
        // because `carrier` is `None` for every pass in flight and every
        // loose ball, and with ~1 700 passes a match at ~1.5 s of flight
        // each nobody owns the ball for well over half the game. For all
        // of that time the plan said press 0.00 / cover 0.00 and handed
        // the whole side marks and zones, which is the model literally
        // not pressing.
        //
        // A ball travelling to an opponent is the moment a press is FOR —
        // you go with the pass, not after it lands.
        //
        // Two cases are deliberately NOT pressed:
        //
        //   * a ball on its way to one of our own players. That is a
        //     reception, and the receiver's own states handle it.
        //   * a ball that has come to REST. Nobody is about to receive
        //     it; it is a race, and the engine already elects exactly one
        //     chaser per side for a race (`should_force_takeball`, with
        //     hysteresis). Nominating a presser on top of that election
        //     puts a second and third body on the same square metre, and
        //     the ownership contest between them is what produces the
        //     standing knot this pass exists to remove.
        //
        // ⚠ THE TARGET IS THE BALL, NOT THE MAN ABOUT TO GET IT. Aiming
        // the press at the receiver instead reads better on paper — you
        // close the man down, somebody else races for the ball — and it
        // measured worse on every axis, over 3×40 fixtures per arm:
        // tackles/team 22.5 → 28.9 (real 18), fouls 19.7 → 21.6 (real
        // 12), yellows 5.92 → 6.80, goals 5.30 → 6.36. Sending the
        // presser THROUGH the receiver puts him touch-tight to a man who
        // has not got the ball yet, and the engagement models
        // (`ContactFoul`, `TackleDecision`) then roll once a second for
        // as long as he stays there. Aiming at the ball makes him arrive
        // WITH it, which is what pressing a pass looks like.
        //
        // Measured, off vs on over 3×40 fixtures: press duties per
        // refresh 0.25 → 0.61, cover 0.21 → 0.53, unit holding a zone
        // 2.9 → 2.3; the carrier's nearest opponent 3.67 → 3.53 m and the
        // opponents within 10 m of him 1.87 → 2.00. Calibration-neutral:
        // goals 5.89 → 5.76, fouls 19.5 → 18.6, yellows 5.85 → 5.86,
        // penalties 0.33 → 0.23, tackles 22.7 → 24.4, stalled-ball time
        // 15.3 → 16.9 s/match.
        let ball = &self.field.ball;
        let our_reception = ball
            .pass_target_player_id
            .and_then(|id| self.field.players.iter().find(|p| p.id == id))
            .is_some_and(|p| p.team_id == self.team_id);
        // 0.2 u/tick ≈ 2.5 m/s — quicker than a ball trundling to a stop
        // and far slower than any pass. (NB the ball's speed is in
        // u/tick, where a hard pass is ~1.2 and the fastest loose ball
        // ever measured is 3.19; `force_claim_if_deadlock`'s own
        // "stopped" threshold of 3.0 is therefore always true and cannot
        // be borrowed for this.)
        let travelling = ball.velocity.norm() > 0.2;
        plan.carrier = carrier.map(|c| c.id);
        match carrier {
            Some(c) => Some(c.position),
            // A/B control — see `MatchContext::press_off`.
            None if travelling && !our_reception && !MatchContext::press_off() => {
                Some(ball.position)
            }
            None => None,
        }
    }

    fn assign_pressure(
        &self,
        plan: &mut DefensivePlan,
        unit: &DefensiveUnit,
        taken: &mut [bool; MAX_UNIT],
        point_of_attack: Vector3<f32>,
        previous: DefensivePlan,
        duty: DefensiveDuty,
        _census: &mut DutyCensus,
    ) {
        let press = duty == DefensiveDuty::Press;
        let (reach, incumbent) = if press {
            (Self::PRESS_REACH, previous.presser())
        } else {
            (Self::COVER_REACH, previous.cover())
        };
        // Anyone can press. Only a defender or midfielder provides cover.
        let projected = if press {
            plan.carrier
                .and_then(|id| self.field.get_player(id))
                .and_then(|owner| self.meet_run(owner, unit.members(), previous))
        } else {
            None
        };
        if let Some(i) = projected.or_else(|| {
            self.nearest_free(
                unit.members(),
                taken,
                point_of_attack,
                reach,
                incumbent,
                0.0,
                0.0,
                !press,
                true,
            )
        }) {
            taken[i] = true;
            #[cfg(feature = "match-logs")]
            {
                _census.press += usize::from(press);
                _census.cover += usize::from(!press);
            }
            Self::push(plan, unit.members()[i].0, duty);
        }
    }

    fn rank_threats(
        &self,
        plan: &mut DefensivePlan,
        own_goal: Vector3<f32>,
        area: PenaltyArea,
        _census: &mut DutyCensus,
    ) -> ThreatList {
        // ── Man-mark the rest, most dangerous first ──────────────────
        // Ranked once, assigned exclusively. This is the whole point: the
        // ranking decides WHO is dangerous, and the assignment guarantees
        // that each of them is somebody's problem and nobody's twice.
        let mut threats = [Threat::default(); MAX_THREATS];
        let mut threat_len = 0usize;
        let depth_limit = self.field.size.width as f32 * Self::THREAT_DEPTH;
        for p in self.field.players.iter() {
            if p.team_id == self.team_id
                || p.off_pitch
                || !p.can_play_ball()
                || threat_len == MAX_THREATS
            {
                continue;
            }
            if p.tactical_position.current_position.is_goalkeeper() {
                continue;
            }
            if Some(p.id) == plan.carrier {
                continue; // the presser has him
            }
            // Dangerous to our goal, OR near the ball — see
            // `BALL_THREAT_RADIUS`. Either makes him somebody's man.
            let near_goal = (p.position.x - own_goal.x).abs() <= depth_limit;
            let near_ball =
                (p.position - self.field.ball.position).magnitude() <= Self::BALL_THREAT_RADIUS;
            if !near_goal && !near_ball {
                #[cfg(feature = "match-logs")]
                {
                    _census.skipped_depth += 1;
                }
                continue; // not a threat yet
            }
            threats[threat_len] = Threat {
                id: p.id,
                position: p.position,
                score: self.threat_score(p, own_goal),
                box_runner: MarkEngagement::box_threat(
                    area,
                    self.field.ball.position,
                    p.position,
                    p.velocity,
                ),
            };
            threat_len += 1;
        }
        // ── "PICK HIM UP!" — the keeper re-ranks one man ─────────────
        //
        // Everything above scores the situation from the FIELD's point of
        // view. The keeper's contribution is the one thing his position
        // gives him that nobody else has: he can see who is genuinely
        // unattended in front of his goal, and the whole of his job in a
        // settled defensive phase is to say so.
        //
        // The call moves that man to the FRONT of the ranking rather than
        // adding a marker, because the assignment is exclusive and the
        // scarce thing is the best-placed defender, not the duty. Ranked
        // first, he gets first pick; the men behind him shuffle down by
        // one, which is precisely what happens when a keeper shouts.
        //
        // ⚠ Applied to the SCORE, not by reordering the array, so the
        // deterministic tie-break below still owns the order and the plan
        // stays reproducible run to run.
        let call = KeeperVoice::free_man(
            self.field,
            self.team_id,
            own_goal,
            KeeperVoice::organise_reach_from(self.keeper_voice),
        );
        #[cfg(feature = "match-logs")]
        KeeperOrgDiag::note(
            self.keeper_voice,
            call.reach,
            call.in_zone,
            call.free,
            call.mean_gap,
            call.man.is_some(),
        );
        // A/B control — see `MatchContext::box_defence_off`. The census
        // above still runs (it changes nothing), the RE-RANKING does not.
        plan.keeper_call = call.man.filter(|_| !MatchContext::box_defence_off());
        if let Some(called) = plan.keeper_call {
            for t in threats[..threat_len].iter_mut() {
                if t.id == called {
                    // Bigger than any score `threat_score` can produce,
                    // so the call is decisive rather than a nudge — a
                    // keeper shouting at you about the man on the six-yard
                    // line is not one input among several.
                    t.score += Self::KEEPER_CALL_BONUS;
                }
            }
        }

        // Insertion sort, most dangerous first; ties by id so the
        // assignment is reproducible run to run.
        for i in 1..threat_len {
            let item = threats[i];
            let mut j = i;
            while j > 0
                && (threats[j - 1].score < item.score
                    || (threats[j - 1].score == item.score && threats[j - 1].id > item.id))
            {
                threats[j] = threats[j - 1];
                j -= 1;
            }
            threats[j] = item;
        }
        ThreatList {
            threats,
            len: threat_len,
        }
    }

    fn assign_marks<'a>(
        &self,
        plan: &mut DefensivePlan,
        unit: &DefensiveUnit,
        taken: &mut [bool; MAX_UNIT],
        threats: impl Iterator<Item = &'a Threat>,
        previous: DefensivePlan,
        forward: f32,
        _census: &mut DutyCensus,
    ) {
        for threat in threats {
            // Incumbency: whoever had this man keeps him if he is still
            // in range. A defender who swaps his man every refresh is not
            // marking anybody.
            let incumbent = previous.duties[..previous.len]
                .iter()
                .find(|(_, d)| d.target() == Some(threat.id))
                .map(|(id, _)| *id);
            let Some(i) = self.nearest_free(
                unit.members(),
                taken,
                threat.position,
                Self::MARK_REACH,
                incumbent,
                forward,
                Self::LAYER_BIAS,
                true,
                false,
            ) else {
                #[cfg(feature = "match-logs")]
                {
                    _census.unreachable += 1;
                }
                continue;
            };
            taken[i] = true;
            #[cfg(feature = "match-logs")]
            {
                _census.marks += 1;
            }
            Self::push(plan, unit.members()[i].0, DefensiveDuty::Mark(threat.id));
        }
    }

    #[cfg(feature = "match-logs")]
    fn note_mark_retention(
        &self,
        plan: &DefensivePlan,
        previous: DefensivePlan,
        threats: &ThreatList,
    ) {
        // ── TEMPORARY MARK-RETENTION CENSUS (additive, no behaviour) ──
        use std::sync::atomic::Ordering as CensusOrd;
        for (d_id, duty) in previous.duties[..previous.len].iter() {
            let Some(t_id) = duty.target() else { continue };
            let Some(dpos) = self
                .field
                .players
                .iter()
                .find(|p| p.id == *d_id)
                .map(|p| p.position)
            else {
                continue;
            };
            let Some(tpos) = self
                .field
                .players
                .iter()
                .find(|p| p.id == t_id)
                .map(|p| p.position)
            else {
                continue;
            };
            let gap = (dpos - tpos).magnitude();
            let was_threat = threats.ranked().iter().any(|t| t.id == t_id);
            let new_duty = plan.duties[..plan.len]
                .iter()
                .find(|(id, _)| id == d_id)
                .map(|(_, d)| *d);
            let man_marked_by_other = plan.duties[..plan.len]
                .iter()
                .any(|(id, d)| id != d_id && d.target() == Some(t_id));
            MARK_CENSUS[0].fetch_add(1, CensusOrd::Relaxed);
            if new_duty == Some(DefensiveDuty::Mark(t_id)) {
                MARK_CENSUS[1].fetch_add(1, CensusOrd::Relaxed);
            } else if matches!(new_duty, Some(DefensiveDuty::Mark(_))) {
                MARK_CENSUS[2].fetch_add(1, CensusOrd::Relaxed);
                if was_threat && gap <= Self::MARK_REACH {
                    MARK_CENSUS[3].fetch_add(1, CensusOrd::Relaxed);
                }
            } else if matches!(
                new_duty,
                Some(DefensiveDuty::Press) | Some(DefensiveDuty::Cover)
            ) {
                MARK_CENSUS[4].fetch_add(1, CensusOrd::Relaxed);
            } else if !was_threat {
                MARK_CENSUS[5].fetch_add(1, CensusOrd::Relaxed);
            } else if gap > Self::MARK_REACH {
                MARK_CENSUS[6].fetch_add(1, CensusOrd::Relaxed);
            } else {
                MARK_CENSUS[7].fetch_add(1, CensusOrd::Relaxed);
            }
            if man_marked_by_other {
                MARK_CENSUS[8].fetch_add(1, CensusOrd::Relaxed);
            }
        }
        let n = MARK_CENSUS[10].fetch_add(1, CensusOrd::Relaxed) + 1;
        if n.is_multiple_of(20_000) {
            let g = |i: usize| MARK_CENSUS[i].load(CensusOrd::Relaxed);
            let tot = g(0).max(1) as f64;
            eprintln!(
                "MARKCENSUS refreshes={} prev_pairs={} retained={:.1}% steal_same_def={:.2}% (reachable {:.2}%) to_press_cover={:.2}% man_left_threatset={:.2}% out_of_reach={:.2}% dropped_idle={:.2}% man_to_other_def={:.2}%",
                n,
                g(0),
                100.0 * g(1) as f64 / tot,
                100.0 * g(2) as f64 / tot,
                100.0 * g(3) as f64 / tot,
                100.0 * g(4) as f64 / tot,
                100.0 * g(5) as f64 / tot,
                100.0 * g(6) as f64 / tot,
                100.0 * g(7) as f64 / tot,
                100.0 * g(8) as f64 / tot,
            );
        }
    }

    fn hold_zones(&self, plan: &mut DefensivePlan, unit: &DefensiveUnit, taken: &[bool; MAX_UNIT]) {
        // ── Everyone else holds the zone ─────────────────────────────
        //
        // Markers only. A forward the press did not need is not "holding
        // a zone" in any defensive sense — he is up the pitch waiting for
        // the ball back, and giving him the duty would only make the
        // zone-holding census lie.
        for (i, (id, _, can_mark, _)) in unit.members().iter().enumerate() {
            if !taken[i] && *can_mark {
                Self::push(plan, *id, DefensiveDuty::HoldZone);
            }
        }
    }
}
