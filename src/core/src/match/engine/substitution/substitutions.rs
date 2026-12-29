use crate::r#match::engine::result::ExitReason;
use chrono::NaiveDate;
use nalgebra::Vector3;
use std::cmp::Ordering;
use std::mem::take;

use crate::club::staff::{CoachDecisionEngine, CoachLiveMatchContext};
use crate::r#match::engine::coach::TacticalNeed;
use crate::r#match::engine::flow::context::MATCH_TIME_INCREMENT_MS;
use crate::r#match::engine::flow::result::SubstitutionReason;
use crate::r#match::engine::flow::touchline::SubstitutionBreak;
use crate::r#match::engine::officiating::management::TimeWastingRestart;
use crate::r#match::engine::player::injury::MatchInjury;
use crate::r#match::engine::result::DeadTime;
use crate::r#match::engine::sub_scoring::{LiveSubstitutionStats, SubScoring};
use crate::r#match::engine::urgency::{BenchPressure, ChangeOpportunity, SubstitutionUrgency};
use crate::r#match::field::MatchField;
use crate::r#match::squad::selection::TacticalDuty;
use crate::r#match::{Bench, MatchContext, MatchPlayer};
use crate::{PlayerFieldPositionGroup, PlayerPositionType};

/// In-match youth-protection thresholds and the candidate predicate.
/// Encapsulates the "should this kid be hooked even though the manager
/// pinned him in?" decision so the substitution loop reads as one branch
/// and tests can pin behaviour without standing up a full
/// `MatchField`/`MatchContext` fixture.
///
/// Football model: real coaches pull young players off the pitch when
/// they look gone — even if a more experienced peer would be left on.
/// The thresholds match the in-game "Rst" status logic (jadedness > 7000
/// triggers the post-match rest flag) but apply during play so a 15yo
/// pinned into a top-flight first team still gets protected mid-match.
pub(super) struct YouthProtection;

impl YouthProtection {
    /// Condition (0-10000) below which an under-17 in a senior match is
    /// pulled off even if the manager force-selected them. Pushing a kid
    /// through 90 minutes on a dangerously low tank is how you end
    /// careers — the protection takes precedence over a roster pin.
    const CONDITION_THRESHOLD: i16 = 4500;

    /// Jadedness (0-10000) above which an under-17 is hooked for
    /// protection. Roughly the "Rst" threshold but applied during the
    /// match instead of post-match.
    const JADEDNESS_THRESHOLD: i16 = 8500;

    /// Age at or below which the protection thresholds override the
    /// manager's force-selection flag. 17 is the FIFA-standard age at
    /// which a player can be registered for senior international
    /// football, but until then the body is still maturing — and the
    /// in-match guardrails follow the body, not the paperwork.
    const MAX_AGE: u8 = 17;

    /// True when the player is young enough and drained enough that the
    /// force-selection flag should be ignored in favour of pulling him
    /// off the pitch. Goalkeepers and players already in the critical
    /// pass (condition < 2000) are excluded so the predicate does not
    /// double-fire.
    pub(super) fn is_candidate(player: &MatchPlayer, today: NaiveDate) -> bool {
        if player.tactical_position.current_position == PlayerPositionType::Goalkeeper {
            return false;
        }
        if player.player_attributes.condition < 2000 {
            return false; // critical pass owns it
        }
        if player.age_at(today) > Self::MAX_AGE {
            return false;
        }
        player.player_attributes.condition < Self::CONDITION_THRESHOLD
            || player.player_attributes.jadedness > Self::JADEDNESS_THRESHOLD
    }
}

/// Match-side helpers grouped under one namespace, and the entry point
/// itself. Bundling them keeps the pass readable, lets tests reach in via
/// stable `Substitutions::xxx` paths, and gives the file a single place to
/// grow per-difficulty / per-rule-set knobs later.
pub(crate) struct Substitutions;

impl Substitutions {
    /// Process substitutions for both teams.
    ///
    /// Three strategies, in priority order:
    /// 0. **Critical injury** — anyone (force-selected or not) with condition
    ///    < 2000 is pulled off; under-17 protection runs alongside. These
    ///    bypass the timing model entirely and ignore star protection: a man
    ///    who cannot continue comes off in whatever minute he got hurt in.
    /// 1. **Discretionary scored-pair subs** — fatigue / tactical /
    ///    development cases are evaluated as `(out, in)` pairs using
    ///    [`sub_off_score_protected`] + [`sub_in_score`] so goal scorers and
    ///    high-rated starters are protected unless the case for removing
    ///    them is strong. *Whether* the manager is reaching for the bench at
    ///    all is decided by [`BenchPressure`] — the scoreline, the legs, the
    ///    trouble on the pitch and his own temperament, with no minute
    ///    calendar anywhere in it. See [`urgency`](super::urgency).
    pub(crate) fn interval(field: &mut MatchField, context: &mut MatchContext) {
        context.substitution_windows.open_interval();
        Self::process_medical(field, context);
        Self::process(
            field,
            context,
            context.max_substitutions_per_pass,
            context.today,
        );
        context.substitution_windows.restart();
    }

    pub fn process(
        field: &mut MatchField,
        context: &mut MatchContext,
        max_subs_per_team: usize,
        today: NaiveDate,
    ) {
        // Take the snapshots by `mem::take`. The substitution layer needs
        // an immutable borrow of the snapshot to build the
        // `CoachDecisionEngine`, while `process_with_coaches` needs a
        // mutable borrow of `field` for the actual swap. Borrowing the
        // snapshot back at the end of the call (so a future substitution
        // pass on the same field still sees it) avoids cloning the memory
        // map twice per match. Empty snapshots (tests / dev_match /
        // wire-format reconstruction) keep the legacy memory-less path.
        let home_snapshot = take(&mut field.home_coach_snapshot);
        let away_snapshot = take(&mut field.away_coach_snapshot);
        let home_engine = home_snapshot.as_ref().map(|s| {
            CoachDecisionEngine::new(&s.memory, &s.profile, s.strategy)
                .with_player_intents(&s.player_intents)
        });
        let away_engine = away_snapshot.as_ref().map(|s| {
            CoachDecisionEngine::new(&s.memory, &s.profile, s.strategy)
                .with_player_intents(&s.player_intents)
        });
        Self::process_with_coaches(
            field,
            context,
            max_subs_per_team,
            today,
            home_engine.as_ref(),
            away_engine.as_ref(),
        );
        field.home_coach_snapshot = home_snapshot;
        field.away_coach_snapshot = away_snapshot;
    }
    /// Internal entry point that carries optional coach decision
    /// engines per side. Mirrors [`Self::process`]
    /// signature but adds the two `Option<&CoachDecisionEngine>`
    /// handles — used by the public wrapper above (with `None`) and
    /// by tests / wiring code that already holds the head coach.
    pub(crate) fn process_with_coaches(
        field: &mut MatchField,
        context: &mut MatchContext,
        max_subs_per_team: usize,
        today: NaiveDate,
        home_coach: Option<&CoachDecisionEngine<'_>>,
        away_coach: Option<&CoachDecisionEngine<'_>>,
    ) {
        Self::process_inner(
            field,
            context,
            max_subs_per_team,
            today,
            home_coach,
            away_coach,
        );
    }

    /// **May a substitution be made right now?**
    ///
    /// Only at a stoppage, which is both the Law and the only honest answer
    /// once a change takes twelve seconds of match clock: freezing a ball in
    /// flight for that long, or standing twenty men still around one that is
    /// being dribbled, is not a substitution, it is a bug with a reason.
    ///
    /// The test is a restart that has been awarded and whose ball has come to
    /// rest — throw-in, goal kick, corner, free kick. `settled` matters as
    /// much as the award does: a restart is armed on the tick the ball
    /// crosses the line and the ball keeps rolling out afterwards
    /// ([`RunOff`]), so the window would otherwise open on a ball in motion.
    ///
    /// There is one of these every forty seconds or so of football, which
    /// makes the wait invisible next to a substitution timer that fires every
    /// five to fifteen minutes.
    ///
    /// [`RunOff`]: super::super::ball::ball::RunOff
    pub fn play_is_stopped(field: &MatchField) -> bool {
        field
            .ball
            .awaiting_restart
            .is_some_and(|restart| restart.settled)
    }

    /// The in-match injury roll, on its own schedule.
    ///
    /// Split out from [`Self::process_medical`] so the replacements it
    /// creates can wait for a stoppage while the roll itself does not: it
    /// draws from [`MatchContext::rng`], and the stream is shared with every
    /// calibrated decision in the match, so moving WHEN it fires moves
    /// everything downstream of it.
    ///
    /// [`MatchContext::rng`]: super::super::flow::context::MatchContext::rng
    pub(crate) fn process_injuries(field: &mut MatchField, context: &mut MatchContext) {
        MatchInjury::roll_load(field, context);
    }

    /// Forced critical replacements, any period. The per-period scheduling
    /// lives in the match loop; the injury roll that feeds this is
    /// [`Self::process_injuries`], which keeps its own clock.
    pub(crate) fn process_medical(field: &mut MatchField, context: &mut MatchContext) {
        let team_ids = [field.home_team_id, field.away_team_id];
        for &team_id in &team_ids {
            if context.can_substitute(team_id)
                && field.substitutes.iter().any(|p| p.team_id == team_id)
            {
                // Forced injury subs are not bounded by the per-pass cap —
                // a side that loses two players to one collision replaces
                // both, spending from the match total like real football.
                Self::force_critical_subs(field, context, team_id, usize::MAX);
            }
            Self::carry_off_unreplaced(field, context, team_id);
        }

        // Goal integrity check per side — a team that lost its keeper
        // (red card) repairs it the way real teams do.
        for &team_id in &team_ids {
            Self::repair_missing_goalkeeper(field, context, team_id);
        }
    }

    /// A side with no functioning goalkeeper (sent off, typically)
    /// repairs it the way real teams do: burn a substitution to bring
    /// the bench keeper on for the weakest outfielder, or — with no
    /// bench keeper or no substitutions left — station the most
    /// suitable outfielder in goal and accept the consequences.
    fn repair_missing_goalkeeper(field: &mut MatchField, context: &mut MatchContext, team_id: u32) {
        let has_active_gk = field.players.iter().any(|p| {
            p.team_id == team_id
                && !p.off_pitch
                && p.tactical_position.current_position.position_group()
                    == PlayerFieldPositionGroup::Goalkeeper
        });
        if has_active_gk {
            return;
        }
        // Where the goal actually is: the departed keeper's start slot.
        let goal_start = field
            .players
            .iter()
            .find(|p| {
                p.team_id == team_id
                    && p.tactical_position.current_position.position_group()
                        == PlayerFieldPositionGroup::Goalkeeper
            })
            .map(|p| p.start_position);

        if context.can_substitute(team_id)
            && let Some(gk_in) = Self::find_goalkeeper_substitute(field, team_id)
        {
            // Sacrifice the weakest non-pinned outfielder; if the
            // whole XI is pinned, sacrifice the weakest regardless —
            // playing without a keeper is worse than any pin.
            let sacrifice = field
                .players
                .iter()
                .filter(|p| p.team_id == team_id && !p.off_pitch && !p.is_force_match_selection)
                .min_by(|a, b| {
                    Self::substitute_readiness(a)
                        .total_cmp(&Self::substitute_readiness(b))
                        .then_with(|| a.id.cmp(&b.id))
                })
                .or_else(|| {
                    field
                        .players
                        .iter()
                        .filter(|p| p.team_id == team_id && !p.off_pitch)
                        .min_by(|a, b| {
                            Self::substitute_readiness(a)
                                .total_cmp(&Self::substitute_readiness(b))
                                .then_with(|| a.id.cmp(&b.id))
                        })
                })
                .map(|p| p.id);
            if let Some(out_id) = sacrifice
                && Self::execute_substitution(
                    field,
                    context,
                    team_id,
                    out_id,
                    gk_in,
                    SubstitutionReason::GoalkeeperEmergency,
                )
            {
                Self::station_in_goal(field, context, gk_in, goal_start);
                return;
            }
        }

        // No bench keeper / no substitutions left: an outfielder goes
        // in goal — the classic bravest-volunteer moment. Springy,
        // brave players make the least-bad emergency keepers.
        let volunteer = field
            .players
            .iter()
            .filter(|p| p.team_id == team_id && !p.off_pitch)
            .max_by(|a, b| {
                let best = |p: &MatchPlayer| {
                    (
                        p.role_levels.level(PlayerPositionType::Goalkeeper),
                        p.bench_assessment.goalkeeper.map_or(0.0, |r| r.level),
                    )
                };
                let (af, al) = best(a);
                let (bf, bl) = best(b);
                af.total_cmp(&bf)
                    .then_with(|| al.total_cmp(&bl))
                    .then_with(|| b.id.cmp(&a.id))
            })
            .map(|p| p.id);
        if let Some(pid) = volunteer {
            Self::station_in_goal(field, context, pid, goal_start);
        }
    }

    /// Put an on-pitch player in goal: the goalkeeper's position, route
    /// and state (`MatchPlayer::take_position`), and his place at the goal.
    /// The player keeps his own (usually terrible) goalkeeping skills —
    /// that IS the emergency-keeper experience.
    fn station_in_goal(
        field: &mut MatchField,
        context: &mut MatchContext,
        player_id: u32,
        goal_start: Option<Vector3<f32>>,
    ) {
        if let Some(p) = field.get_player_mut(player_id) {
            p.take_position(PlayerPositionType::Goalkeeper);
            if let Some(gs) = goal_start {
                // An outfielder going in goal after the keeper is sent off
                // or injured with no substitutions left. Legitimate — but
                // counted, because it is a position write and an
                // uncounted position write is a hole in the census rather
                // than an absence of one.
                #[cfg(feature = "match-logs")]
                {
                    use crate::r#match::engine::ball::ball::teleport as tc;
                    tc::PlayerTeleportCensus::note_firing(tc::PSITE_EMERGENCY_KEEPER);
                    tc::PlayerTeleportCensus::note(tc::PSITE_EMERGENCY_KEEPER, p.position, gs);
                }
                p.start_position = gs;
                p.position = gs;
            }
            let updated = p.clone();
            context.players.update_player(player_id, updated);
            context.sync_roles(field);
        }
        context.invalidate_skill_aggregates();
    }

    /// Best bench goalkeeper for a like-for-like keeper swap, if any.
    fn find_goalkeeper_substitute(field: &MatchField, team_id: u32) -> Option<u32> {
        field
            .substitutes
            .iter()
            .filter(|p| p.team_id == team_id)
            .filter(|p| {
                p.tactical_position.current_position.position_group()
                    == PlayerFieldPositionGroup::Goalkeeper
            })
            .max_by(|a, b| {
                Self::substitute_readiness(a)
                    .total_cmp(&Self::substitute_readiness(b))
                    .then_with(|| b.id.cmp(&a.id))
            })
            .map(|p| p.id)
    }

    /// Pull every critical-condition (injured) outfielder off for the
    /// best positional replacement, up to `cap` subs this pass and the
    /// team's remaining match total. Returns how many subs were made.
    fn force_critical_subs(
        field: &mut MatchField,
        context: &mut MatchContext,
        team_id: u32,
        cap: usize,
    ) -> usize {
        let mut subs_made = 0;

        // Injured goalkeeper: like-for-like replacement with the bench
        // keeper first — losing the keeper is the most urgent problem
        // on the pitch. Without a bench keeper the hobbling keeper
        // stays between the posts, exactly like real football.
        let critical_gk: Option<u32> = field
            .players
            .iter()
            .find(|p| {
                p.team_id == team_id
                    && !p.off_pitch
                    && p.tactical_position.current_position.position_group()
                        == PlayerFieldPositionGroup::Goalkeeper
                    && p.needs_replacing()
            })
            .map(|p| p.id);
        if let Some(gk_out) = critical_gk
            && subs_made < cap
            && context.can_substitute(team_id)
            && let Some(gk_in) = Self::find_goalkeeper_substitute(field, team_id)
            && Self::execute_substitution(
                field,
                context,
                team_id,
                gk_out,
                gk_in,
                SubstitutionReason::CriticalInjury,
            )
        {
            subs_made += 1;
        }

        // The injured first, then the spent: a man who cannot go on
        // outranks a man who can barely run.
        let mut critical_candidates: Vec<(u32, bool, i16, PlayerPositionType)> = field
            .players
            .iter()
            .filter(|p| p.team_id == team_id && !p.off_pitch)
            .filter(|p| p.tactical_position.current_position != PlayerPositionType::Goalkeeper)
            .filter(|p| {
                p.needs_replacing()
                    || (p.injury.is_none() && p.player_attributes.condition < Self::SPENT_CONDITION)
            })
            .map(|p| {
                (
                    p.id,
                    p.needs_replacing(),
                    p.player_attributes.condition,
                    p.tactical_position.current_position,
                )
            })
            .collect();
        critical_candidates.sort_by_key(|&(_, injured, cond, _)| (!injured, cond));

        for (player_out_id, injured, _condition, position) in &critical_candidates {
            if subs_made >= cap || !context.can_substitute(team_id) {
                break;
            }
            let position_group = position.position_group();
            if let Some(player_in_id) = Self::find_best_substitute(field, team_id, position_group)
                && Self::execute_substitution(
                    field,
                    context,
                    team_id,
                    *player_out_id,
                    player_in_id,
                    if *injured {
                        SubstitutionReason::CriticalInjury
                    } else {
                        SubstitutionReason::Exhaustion
                    },
                )
            {
                subs_made += 1;
            }
        }
        subs_made
    }

    /// Below this a man is out on his feet and is replaced whatever else
    /// the manager wanted.
    const SPENT_CONDITION: i16 = 2000;

    /// A seriously injured man nobody can replace is carried off and his
    /// side plays on a man short.
    fn carry_off_unreplaced(field: &mut MatchField, context: &mut MatchContext, team_id: u32) {
        let unreplaced: Vec<u32> = field
            .players
            .iter()
            .filter(|p| p.team_id == team_id && !p.off_pitch && p.needs_replacing())
            .map(|p| p.id)
            .collect();
        for player_id in unreplaced {
            if let Some(player) = field.get_player(player_id) {
                context.record_departure(player, ExitReason::Injury);
            }
            field.take_off(player_id, context.coach_for_team(team_id).spare_line());
            context.players.remove_player(player_id);
            context.sync_roles(field);
        }
    }

    fn process_inner(
        field: &mut MatchField,
        context: &mut MatchContext,
        max_subs_per_team: usize,
        today: NaiveDate,
        home_coach: Option<&CoachDecisionEngine<'_>>,
        away_coach: Option<&CoachDecisionEngine<'_>>,
    ) {
        // Injury rolls live in the any-period medical pass
        // (`process_medical`); this pass still sweeps critical
        // candidates as a safety net for injuries that landed between
        // medical checks.
        let team_ids = [field.home_team_id, field.away_team_id];

        for &team_id in &team_ids {
            Self::process_team(
                field,
                context,
                max_subs_per_team,
                today,
                home_coach,
                away_coach,
                team_id,
            );
        }
        context.substitution_windows.close_interval();
    }

    /// One side's pass over its bench: the protective changes first, then
    /// the situation-driven discretionary rounds.
    fn process_team(
        field: &mut MatchField,
        context: &mut MatchContext,
        max_subs_per_team: usize,
        today: NaiveDate,
        home_coach: Option<&CoachDecisionEngine<'_>>,
        away_coach: Option<&CoachDecisionEngine<'_>>,
        team_id: u32,
    ) {
        if !context.can_substitute(team_id) {
            return;
        }
        if !field.substitutes.iter().any(|p| p.team_id == team_id) {
            return;
        }
        let is_home = team_id == field.home_team_id;

        // The bench sees the score from the goal, as the pitch does.
        let (own_goals, opp_goals) = if !context.bench_score_visible() {
            (0, 0)
        } else if team_id == context.field_home_team_id {
            (
                context.score.home_team.get() as i32,
                context.score.away_team.get() as i32,
            )
        } else {
            (
                context.score.away_team.get() as i32,
                context.score.home_team.get() as i32,
            )
        };
        let carry = if context.bench_score_visible() {
            i32::from(context.environment.first_leg_lead)
        } else {
            0
        };
        let carry = if team_id == context.field_home_team_id {
            carry
        } else {
            -carry
        };
        let own_goals = own_goals + carry.max(0);
        let opp_goals = opp_goals + (-carry).max(0);
        let goal_diff = own_goals - opp_goals;
        let match_minutes = context.total_match_time / 60_000;
        let coach = if team_id == context.field_home_team_id {
            home_coach
        } else {
            away_coach
        };

        let subs_made =
            Self::process_youth_protection(field, context, team_id, today, max_subs_per_team);

        // How badly this bench wants using, right now — the whole of the
        // timing decision, and the only thing that decides it. See
        // [`urgency`](super::urgency).
        let pressure = Self::bench_pressure(field, context, team_id, goal_diff);
        let need = Self::tactical_need(field, context, team_id, match_minutes);

        let pass = TeamSubstitutionPass {
            team_id,
            own_goals,
            opp_goals,
            match_minutes,
            max_subs_per_team,
            subs_made,
            need,
            pressure,
            // A change may be made at the interval, on a stoppage a
            // team-mate has already caused, or by interrupting play — and
            // the three cost the manager very different things. See
            // [`ChangeOpportunity`].
            at_half_time: context.substitution_windows.at_interval(),
            windows_spent: context.substitution_windows.spent(is_home),
        };
        Self::process_discretionary_rounds(field, context, today, coach, pass);
    }

    /// Youth protection and the safety-net critical sweep, in the order the
    /// bench sees them. Returns how many changes this phase made.
    fn process_youth_protection(
        field: &mut MatchField,
        context: &mut MatchContext,
        team_id: u32,
        today: NaiveDate,
        max_subs_per_team: usize,
    ) -> usize {
        let mut youth_protection_candidates: Vec<(u32, i16, PlayerPositionType)> = field
            .players
            .iter()
            .filter(|p| p.team_id == team_id)
            .filter(|p| YouthProtection::is_candidate(p, today))
            .map(|p| {
                (
                    p.id,
                    p.player_attributes.condition,
                    p.tactical_position.current_position,
                )
            })
            .collect();
        youth_protection_candidates.sort_by_key(|&(_, cond, _)| cond);

        // Safety-net critical sweep for injuries that landed between
        // medical passes; counts against this pass's cap.
        let mut subs_made = Self::force_critical_subs(field, context, team_id, max_subs_per_team);

        for (player_out_id, _condition, position) in &youth_protection_candidates {
            if subs_made >= max_subs_per_team || !context.can_substitute(team_id) {
                break;
            }
            if field.get_player(*player_out_id).is_none() {
                continue;
            }
            let position_group = position.position_group();
            if let Some(player_in_id) = Self::find_best_substitute(field, team_id, position_group)
                && Self::execute_substitution(
                    field,
                    context,
                    team_id,
                    *player_out_id,
                    player_in_id,
                    SubstitutionReason::YouthProtection,
                )
            {
                subs_made += 1;
            }
        }
        subs_made
    }

    /// After the hour the bench answers to the coach's read of the match;
    /// before it, everything is read as fatigue.
    fn tactical_need(
        field: &MatchField,
        context: &MatchContext,
        team_id: u32,
        match_minutes: u64,
    ) -> TacticalNeed {
        if match_minutes >= 45 {
            let match_coach = context.coach_for_team(team_id);
            let condition_avg = field
                .players
                .iter()
                .filter(|p| p.team_id == team_id)
                .map(|p| p.player_attributes.condition as f32 / 10000.0)
                .sum::<f32>()
                / field
                    .players
                    .iter()
                    .filter(|p| p.team_id == team_id)
                    .count()
                    .max(1) as f32;
            // The bench answers to the same coach as the pitch: his
            // stance and his read decide what it is asked for.
            TacticalNeed::from_coach(match_coach.stance(), match_coach.metrics, condition_avg)
        } else {
            TacticalNeed::Fatigue
        }
    }

    /// The discretionary rounds: repeat while the pressure model clears a
    /// change, the windows allow it, and a pair worth making exists.
    fn process_discretionary_rounds(
        field: &mut MatchField,
        context: &mut MatchContext,
        today: NaiveDate,
        coach: Option<&CoachDecisionEngine<'_>>,
        pass: TeamSubstitutionPass,
    ) {
        let mut subs_made = pass.subs_made;
        let pressure = pass.pressure;
        loop {
            if subs_made >= pass.max_subs_per_team || !context.can_substitute(pass.team_id) {
                break;
            }
            let used = context.subs_used_by_team(pass.team_id) as u8;
            // Three stoppages a side over normal time; the interval is
            // free and does not spend one. A window already open is
            // ridden by every further change in the same pass, which is
            // exactly how five changes fit into three windows.
            let riding_open_window = subs_made > 0
                || context
                    .substitution_windows
                    .charged(pass.team_id == field.home_team_id);
            if !pass.at_half_time
                && !riding_open_window
                && pass.windows_spent >= context.substitution_windows.allowance()
            {
                break;
            }
            let opportunity = ChangeOpportunity::new(
                pass.match_minutes as u32,
                pass.at_half_time,
                riding_open_window,
                pass.windows_spent,
                context
                    .max_substitutions_per_team
                    .saturating_sub(used as usize)
                    .min(u8::MAX as usize) as u8,
            );
            if !pressure.clears_at(used, &opportunity) {
                break;
            }

            // How badly he wants it, on a 0..1 scale — the same reading
            // that decided he wants it at all, reused to decide how
            // fussy he is about which change it is. A manager three
            // down with twenty minutes left takes a swap he would have
            // turned down at 1-1 on the hour.
            let (protection_dampening, threshold) =
                Self::pair_requirements(&pressure, used, &opportunity);

            let chosen = Self::best_discretionary_pair_with_coach(
                field,
                pass.team_id,
                pass.need,
                pass.own_goals as u8,
                pass.opp_goals as u8,
                context.total_match_time,
                today,
                protection_dampening,
                threshold,
                coach,
            );

            match chosen {
                Some((out_id, in_id)) => {
                    if !Self::execute_substitution(
                        field,
                        context,
                        pass.team_id,
                        out_id,
                        in_id,
                        SubstitutionReason::Discretionary,
                    ) {
                        break;
                    }
                    subs_made += 1;
                }
                None => break,
            }
        }
    }

    /// Star protection and the pair bar the chosen swap has to clear.
    ///
    /// Star protection follows COMFORT, not urgency, and the two are not
    /// the same thing. A side two goals down wants a change badly and
    /// still would not dream of hooking the man who scored — it hooks the
    /// passengers. A side three up with ten minutes left has no urgency at
    /// all and takes its scorer off to a standing ovation. So the thing
    /// that softens the protection is the lead being killed, which is
    /// exactly what [`BenchPressure::close_out`] measures.
    ///
    /// Squared so a one-goal lead barely touches it: at 2-1 on 78' the
    /// scorer keeps nine-tenths of his protection, which is the behaviour
    /// `process_substitutions_removes_tired_winger_over_high_rated_scorer`
    /// exists to hold.
    fn pair_requirements(
        pressure: &BenchPressure,
        used: u8,
        opportunity: &ChangeOpportunity,
    ) -> (f32, f32) {
        let comfort = pressure.close_out_share();
        let protection_dampening = (1.0 - 0.65 * comfort * comfort).clamp(0.35, 1.0);
        let conviction = pressure.conviction_at(used, opportunity);
        let mut threshold = Self::PAIR_BAR_RELUCTANT
            - (Self::PAIR_BAR_RELUCTANT - Self::PAIR_BAR_DESPERATE) * conviction;
        // Once pressure warrants a change, the value of saving the entire
        // bench falls with the time left to use it. Even a medical or
        // half-time change restores the usual standard for the next pair.
        if used == 0 {
            threshold = threshold.min(opportunity.match_left);
        }
        (protection_dampening, threshold)
    }
}

/// A side's bench state for one discretionary pass.
struct TeamSubstitutionPass {
    team_id: u32,
    own_goals: i32,
    opp_goals: i32,
    match_minutes: u64,
    max_subs_per_team: usize,
    subs_made: usize,
    need: TacticalNeed,
    pressure: BenchPressure,
    at_half_time: bool,
    windows_spent: u8,
}

/// The timing half of the substitution decision — everything that answers
/// "is the board going up?", as opposed to "whose number is on it?".
impl Substitutions {
    /// Pair score a manager demands when he does not much want a change.
    /// The old fixed ladder's top rung, kept: a swap that clears this is
    /// worth making on its merits alone.
    const PAIR_BAR_RELUCTANT: f32 = 0.88;

    /// Usual minimum pair score under high pressure. Only a first change
    /// late in the game can clear a lower bar.
    const PAIR_BAR_DESPERATE: f32 = 0.42;

    /// Read this side's appetite for a change.
    ///
    /// Builds the live snapshots the trouble term needs from the same
    /// outfield starters the pair scorer will look at, in the same order,
    /// so the two agree about who is on the pitch. The snapshots are the
    /// expensive part of the read — each one runs the rating model — which
    /// is why the whole thing is built once per team per pass rather than
    /// once per candidate.
    ///
    /// **And that is cheap enough to leave alone.** The pass now runs at
    /// every dead ball rather than at the four or five scheduled moments the
    /// old timer allowed, which looks like it ought to matter. Measured, 200
    /// fixtures: 96.9 s with an exact short-circuit that skipped the
    /// snapshots whenever the bar was out of reach even with the worst
    /// possible trouble reading, 98.0 s without it. One percent, which is
    /// run-to-run noise — so the short-circuit was taken back out and this
    /// note stands in its place, for whoever next reads the call site and
    /// worries about the same thing.
    fn bench_pressure(
        field: &MatchField,
        context: &MatchContext,
        team_id: u32,
        goal_diff: i32,
    ) -> BenchPressure {
        let starters: Vec<&MatchPlayer> = field
            .players
            .iter()
            .filter(|p| p.team_id == team_id && !p.off_pitch)
            .collect();
        // The scoreline the snapshots are rated against is the one the
        // bench is allowed to see, so a blinded pass rates a level game.
        let (own, opp) = if goal_diff >= 0 {
            (goal_diff as u8, 0)
        } else {
            (0, (-goal_diff) as u8)
        };
        let now = context.total_match_time;
        let live: Vec<LiveSubstitutionStats> = starters
            .iter()
            .map(|p| LiveSubstitutionStats::from_player(p, now, own, opp))
            .collect();
        SubstitutionUrgency::read(
            (90.0 - context.minutes_left()).max(0.0) as u32,
            goal_diff,
            &starters,
            &live,
            &context.coach_for_team(team_id).card,
            context.rng.seed(),
            team_id,
        )
    }

    /// Check the whole exchange before recording a departure. The replay
    /// can discard a departing player long before the next stoppage.
    fn can_exchange(
        field: &MatchField,
        context: &MatchContext,
        out: &MatchPlayer,
        incoming: u32,
        reason: SubstitutionReason,
    ) -> bool {
        if !context.can_substitute(out.team_id) || field.get_player(incoming).is_some() {
            return false;
        }
        if reason == SubstitutionReason::Discretionary
            && !Self::can_rotate(out, Self::started(field, out), context.total_match_time)
        {
            return false;
        }
        if context.substitutions.iter().any(|change| {
            change.player_out_id == out.id
                || change.player_out_id == incoming
                || change.player_in_id == incoming
                || (change.player_in_id == out.id && change.match_time == context.total_match_time)
        }) {
            return false;
        }
        field
            .substitutes
            .iter()
            .find(|p| p.id == incoming)
            .is_some_and(|p| p.team_id == out.team_id && !p.off_pitch)
    }

    /// Execute a single substitution: save stats, swap players, update
    /// context, and open the window the change is PLAYED OUT in.
    ///
    /// The roster half is unchanged and still happens here, on the tick the
    /// decision is made — see the module note on
    /// [`changeover`](super::super::flow::touchline::changeover) for
    /// why the two halves cannot be reordered. What is new is the last block:
    /// the two men are left standing at either end of a walk, play is stopped
    /// for the beats the camera spends on them, and nothing else on the pitch
    /// moves while it does.
    fn execute_substitution(
        field: &mut MatchField,
        context: &mut MatchContext,
        team_id: u32,
        player_out_id: u32,
        player_in_id: u32,
        reason: SubstitutionReason,
    ) -> bool {
        let Some(outgoing) = field
            .get_player(player_out_id)
            .filter(|p| p.team_id == team_id && !p.off_pitch)
        else {
            return false;
        };
        if !Self::can_exchange(field, context, outgoing, player_in_id, reason) {
            return false;
        }
        let departure = outgoing.start_position;
        let dawdle = context.time_wasting_delay_ms(
            team_id,
            outgoing.skills.mental.aggression,
            TimeWastingRestart::Substitution,
        );
        context.record_departure(outgoing, ExitReason::Substitution);

        // Where he stands and waits, if the change is being played out: his
        // own place at the fourth official's shoulder, spaced along from any
        // team-mate already standing there. Both halves of the change need
        // the same point — he waits on it and the man he is replacing runs to
        // it — so it is worked out once, here, where the window is in reach.
        let is_home = team_id == field.home_team_id;
        let waits_at = (!context.substitution_windows.at_interval()
            && !MatchContext::sub_walk_off())
        .then(|| {
            let waiting = context
                .substitution_break
                .as_ref()
                .map_or(0, |window| window.waiting_for(is_home));
            Bench::entry_gate(&field.size, is_home, waiting)
        });
        if !field.substitute_player(player_out_id, player_in_id, waits_at) {
            return false;
        }

        // Stamp the incoming player's entry tick so their end-of-match
        // minute count reflects only the time they were actually on the
        // pitch. Also re-stamp `starting_condition` to the value the
        // sub is bringing onto the pitch — without this, the engine
        // would compare their final energy against a kickoff-time
        // starting_condition that was never relevant for this player
        // (a sub coming on at 80 min started AT 80 min, not at
        // kickoff).
        //
        // Note: `starting_recovery_debt` is intentionally NOT re-stamped
        // here. The field is copied once from `Player::load::recovery_debt`
        // when the `MatchPlayer` is built (see
        // `MatchPlayer::from_player`), and nothing during the match
        // mutates `MatchPlayer::starting_recovery_debt` between
        // construction and the substitution swap. The bench-warming
        // sub's `starting_recovery_debt` therefore already holds the
        // pre-match persisted value — re-stamping from
        // `player_in.player_attributes.condition` would not make sense
        // (those are different scales), and reaching back through
        // `PlayerLoad` would duplicate the work already done at squad
        // build time. If a future change ever lets bench-debt drift
        // during a match, this is the place that needs to learn how to
        // pull the authoritative value.
        if let Some(player_in) = field.get_player_mut(player_in_id) {
            player_in.entry_match_time_ms = context.total_match_time;
            player_in.starting_condition = player_in.player_attributes.condition;
            // Planned subs were warming the touchline before the board
            // went up; a forced medical / emergency replacement walks
            // on cold and pays a larger settling penalty.
            player_in.entered_cold = reason.is_forced();
        }
        if let Some(player_in) = field.get_player(player_in_id) {
            context.seed_psychology(player_in);
        }

        context.substitution_windows.open(is_home);
        context.record_substitution(
            team_id,
            player_out_id,
            player_in_id,
            context.total_match_time,
            reason,
        );
        if reason.is_forced() {
            context.coach_for_team_mut(team_id).on_forced_change();
        }
        // A side ahead late takes its time coming off, and the restart
        // waits for it.
        Self::allow_for_change(field, context, team_id, dawdle);
        context.players.remove_player(player_out_id);
        if let Some(field_player) = field.get_player(player_in_id) {
            context
                .players
                .update_player(player_in_id, field_player.clone());
        }
        context.sync_roles(field);

        let slot = field
            .get_player(player_in_id)
            .map(|p| p.tactical_position.current_position);
        if let Some(slot) = slot
            && let Some(squad) = [&mut field.left_side_players, &mut field.right_side_players]
                .into_iter()
                .flatten()
                .find(|s| s.team_id == team_id)
        {
            squad.substitute_entered(player_in_id, slot);
        }

        // And now the part anybody watching actually sees. The roster has
        // changed; the two men have not moved yet. Open a window if this is
        // the first change of the stoppage — a double change on the same
        // whistle shares one — and put the pair in it.
        if let Some(gate) = waits_at {
            let now = context.total_match_time;
            if context.substitution_break.is_none() {
                context.substitution_break = Some(SubstitutionBreak::open(now));
            }
            if let Some(window) = context.substitution_break.as_mut() {
                window.stage(is_home, player_out_id, player_in_id, gate, departure);
                // Play stops until the window closes, which is when the last
                // man is on — the pause is armed for the ceiling and pulled
                // back by `close`. Same field the post-goal pause uses, and
                // the two can never overlap: the substitution pass sits below
                // that pause's `continue` in the match loop, and no goal can
                // be scored inside a window with no ball physics in it.
                context.dead_ball_until_ms = context.dead_ball_until_ms.max(window.resume_at_ms());
            }
        }

        true
    }

    /// The camera leaves the substitute after his first strides. The
    /// restart still needs the referee's signal. Concurrent changes share
    /// one stoppage, including any time already spent on a booking.
    fn allow_for_change(
        field: &mut MatchField,
        context: &mut MatchContext,
        team_id: u32,
        dawdle: u64,
    ) {
        let Some(restart) = field.ball.awaiting_restart.as_mut() else {
            return;
        };
        if context.substitution_windows.at_interval() {
            return;
        }
        let hurry = context.restart_hurry(team_id);
        let routine = (24_000.0 - 10_000.0 * hurry) as u64;
        let until = context.current_tick() + (routine + dawdle) / MATCH_TIME_INCREMENT_MS;
        if restart.hold.is_none_or(|hold| until > hold.until_tick) {
            let reason = if dawdle > 0 {
                DeadTime::Delay
            } else {
                DeadTime::Substitution
            };
            restart.hold_until(reason, until);
        }
        if dawdle > 0 {
            context
                .time_wasting
                .note_delay(team_id == field.home_team_id, dawdle);
        }
    }

    /// Position-fit score in [0.0, 1.0] for putting `sub` into the slot
    /// vacated by `out`. Exact position-group match → 1.0; adjacent
    /// groups (DEF↔MID, MID↔FWD) get partial credit; cross-group fits
    /// (DEF↔FWD) are heavily discounted.
    pub(crate) fn position_fit(out: &MatchPlayer, sub: &MatchPlayer) -> f32 {
        let out_group = out.tactical_position.current_position.position_group();
        let sub_group = sub.tactical_position.current_position.position_group();
        if sub_group == PlayerFieldPositionGroup::Goalkeeper {
            return 0.0;
        }
        if out_group == sub_group {
            return 1.0;
        }
        use PlayerFieldPositionGroup::*;
        match (out_group, sub_group) {
            (Midfielder, Forward) | (Forward, Midfielder) => 0.65,
            (Defender, Midfielder) | (Midfielder, Defender) => 0.55,
            (Defender, Forward) | (Forward, Defender) => 0.25,
            _ => 0.30,
        }
    }

    /// Disruption penalty for hollowing out a thin position group.
    /// Returns ∞ when removing the player would leave the group empty
    /// (so the pair is impossible) and a modest penalty when only one
    /// would remain. Keepers are always treated as fixed.
    fn disruption_penalty(
        field: &MatchField,
        team_id: u32,
        out: &MatchPlayer,
        sub: &MatchPlayer,
    ) -> f32 {
        let out_group = out.tactical_position.current_position.position_group();
        let sub_group = sub.tactical_position.current_position.position_group();

        // If we're replacing with the same group, the swap doesn't
        // change shape supply — no disruption.
        if sub_group == out_group {
            return 0.0;
        }

        let in_group_count = field
            .players
            .iter()
            .filter(|p| p.team_id == team_id && !p.off_pitch)
            .filter(|p| p.tactical_position.current_position.position_group() == out_group)
            .count();

        // Removing the last representative of a group → forbidden.
        if in_group_count <= 1 {
            return f32::INFINITY;
        }
        // Reducing a thin group (down to 1) → measurable penalty.
        if in_group_count == 2 {
            return 0.25;
        }
        0.0
    }

    /// Small additive bonus when the swap shape matches the tactical
    /// need — chasing pulls a defender for a forward, protecting a
    /// lead pulls a forward for a defender, etc. The point of this
    /// bonus is to break ties between equally tired pairs in favour
    /// of the one that actually shifts the team toward the need.
    fn tactical_fit_bonus(out: &MatchPlayer, sub: &MatchPlayer, need: TacticalNeed) -> f32 {
        let out_group = out.tactical_position.current_position.position_group();
        let sub_group = sub.tactical_position.current_position.position_group();
        use PlayerFieldPositionGroup::*;
        match need {
            TacticalNeed::Chasing => {
                if sub_group == Forward && matches!(out_group, Defender | Midfielder) {
                    0.15
                } else {
                    0.0
                }
            }
            TacticalNeed::ProtectingLead => {
                if sub_group == Defender && matches!(out_group, Forward | Midfielder) {
                    0.15
                } else {
                    0.0
                }
            }
            TacticalNeed::LosingMidfield | TacticalNeed::BeingPressed => {
                if sub_group == Midfielder && matches!(out_group, Forward | Midfielder) {
                    0.12
                } else {
                    0.0
                }
            }
            TacticalNeed::NeedingCrosses => {
                if sub_group == Midfielder
                    || matches!(
                        sub.tactical_position.current_position,
                        PlayerPositionType::WingbackLeft
                            | PlayerPositionType::WingbackRight
                            | PlayerPositionType::ForwardLeft
                            | PlayerPositionType::ForwardRight
                    )
                {
                    0.10
                } else {
                    0.0
                }
            }
            TacticalNeed::Fatigue => 0.0,
        }
    }

    /// A change of ends or role never changes the kickoff eleven. Some
    /// standalone evaluations have only the players' entry times.
    fn started(field: &MatchField, player: &MatchPlayer) -> bool {
        field
            .left_side_players
            .iter()
            .chain(&field.right_side_players)
            .find(|side| side.team_id == player.team_id)
            .map_or(player.entry_match_time_ms == 0, |side| {
                side.main.contains(&player.id)
            })
    }

    /// Routine changes rotate starters. Hurt players who are playing on
    /// diminished still need the coach's assessment after settling in.
    fn can_rotate(player: &MatchPlayer, started: bool, now: u64) -> bool {
        started
            || (player.is_hurt() && player.minutes_played_at(now) >= SubScoring::STINT_SETTLES_BY)
    }

    /// Score every legal `(out, in)` pair and return the highest-
    /// scoring one that clears the threshold. Goalkeepers, force-
    /// selected starters, sent-off players, and substitutes that
    /// would leave the side without a position group are all filtered
    /// out. The score is:
    ///
    /// ```text
    /// pair_score = sub_off_score_protected(out, need, dampening)
    ///            + sub_in_score(sub, need, fit, dev)
    ///            + tactical_fit_bonus(out, sub, need)
    ///            - disruption_penalty(out, sub)
    /// ```
    ///
    /// Position fit enters *inside* `sub_in_score` (a 0.30-weighted
    /// component), so a great fresh forward still can't get crowned as
    /// the "best replacement" for an exhausted centre-back — and the
    /// `disruption_penalty` forbids emptying a position group outright.
    /// Star protection comes from `sub_off_score_protected` and is
    /// dampened by `protection_dampening` (1.0 = full protection in
    /// ordinary states, 0.5 in a late comfortable lead).
    /// Back-compat thin wrapper without coach handles. Used by the
    /// substitution layer's existing tests and any caller that
    /// doesn't yet hold a coach engine — passes `None` straight
    /// through. Marked `allow(dead_code)` because the public match
    /// loop calls the `_with_coach` variant directly; this wrapper
    /// exists for the existing test surface only.
    #[allow(dead_code)]
    fn best_discretionary_pair(
        field: &MatchField,
        team_id: u32,
        need: TacticalNeed,
        own_goals: u8,
        opp_goals: u8,
        total_match_time_ms: u64,
        today: NaiveDate,
        protection_dampening: f32,
        min_threshold: f32,
    ) -> Option<(u32, u32)> {
        Self::best_discretionary_pair_with_coach(
            field,
            team_id,
            need,
            own_goals,
            opp_goals,
            total_match_time_ms,
            today,
            protection_dampening,
            min_threshold,
            None,
        )
    }

    /// Coach-aware variant of [`best_discretionary_pair`]. When
    /// `coach` is `Some`, the pair score folds in two small memory-
    /// driven nudges: a sub-off urgency nudge derived from the
    /// coach's read of the on-field player, and a sub-in preference
    /// nudge derived from the coach's read of the candidate
    /// substitute. The nudges are bounded by
    /// [`AssessmentMath::LIVE_SCALE`] inside the coach module, so a
    /// fresh coach with no memory cannot move the pair score by more
    /// than a fraction. When `coach` is `None`, the behaviour matches
    /// the legacy `best_discretionary_pair` exactly.
    fn best_discretionary_pair_with_coach(
        field: &MatchField,
        team_id: u32,
        need: TacticalNeed,
        own_goals: u8,
        opp_goals: u8,
        total_match_time_ms: u64,
        today: NaiveDate,
        protection_dampening: f32,
        min_threshold: f32,
        coach: Option<&CoachDecisionEngine<'_>>,
    ) -> Option<(u32, u32)> {
        let outfielders = field
            .players
            .iter()
            .filter(|p| p.team_id == team_id)
            .filter(|p| !p.off_pitch)
            .filter(|p| !p.is_force_match_selection)
            .filter(|p| !p.tactical_position.current_position.is_goalkeeper());

        let bench: Vec<&MatchPlayer> = field
            .substitutes
            .iter()
            .filter(|p| p.team_id == team_id && !p.off_pitch)
            .filter(|p| !p.tactical_position.current_position.is_goalkeeper())
            .filter(|p| p.player_attributes.condition >= Self::SPENT_CONDITION)
            .filter(|p| !p.needs_replacing() && !YouthProtection::is_candidate(p, today))
            .collect();

        if bench.is_empty() {
            return None;
        }

        let mut best: Option<(u32, u32, f32)> = None;

        for out in outfielders {
            let started = Self::started(field, out);
            if !Self::can_rotate(out, started, total_match_time_ms) {
                continue;
            }
            let live =
                &LiveSubstitutionStats::from_player(out, total_match_time_ms, own_goals, opp_goals);

            let local_dampening = if live.errors_leading_to_goal >= 1 || live.red_cards >= 1 {
                0.0
            } else {
                protection_dampening
            };
            let out_score = SubScoring::sub_off_score_protected(out, live, need, local_dampening);
            let coach_off_nudge = coach
                .map(|c| {
                    c.sub_off_adjustment(
                        out.id,
                        &CoachLiveAdapter::live_ctx(out, live, started, today),
                    )
                })
                .unwrap_or(0.0);

            for sub in &bench {
                let fit = Self::position_fit(out, sub);
                if fit <= 0.0 {
                    continue;
                }

                let disruption = Self::disruption_penalty(field, team_id, out, sub);
                if !disruption.is_finite() {
                    continue;
                }

                let in_score = SubScoring::sub_in_score(sub, need, fit, 0.0);
                let tactical_bonus = Self::tactical_fit_bonus(out, sub, need);

                // Live coach memory adapter — read tactical_trust / big-
                // match flags for both the on-field and bench players.
                let coach_in_nudge = coach
                    .map(|c| {
                        c.sub_in_adjustment(
                            sub.id,
                            &CoachLiveAdapter::live_ctx_sub(sub, live, today),
                        )
                    })
                    .unwrap_or(0.0);

                // Each nudge is individually bounded by LIVE_SCALE
                // (±0.30), but the pair sums two of them — cap the
                // combined memory influence at one LIVE_SCALE so coach
                // memory can swing a borderline swap without ever
                // dominating the physical/tactical case outright.
                let coach_nudge = (coach_off_nudge + coach_in_nudge).clamp(-0.30, 0.30);
                let planned_cameo = coach
                    .and_then(|c| c.player_intents)
                    .and_then(|intents| intents.get(&sub.id))
                    .map(|intent| {
                        intent.cameo_for(
                            out.tactical_position.current_position,
                            live.match_minute,
                            live.goal_diff,
                            fit,
                            out.id,
                        )
                    })
                    .unwrap_or(0.0);
                let pair_score =
                    out_score + in_score + tactical_bonus + coach_nudge + planned_cameo
                        - disruption;
                if pair_score < min_threshold {
                    continue;
                }

                match best {
                    Some((_, _, current)) if current >= pair_score => {}
                    _ => best = Some((out.id, sub.id, pair_score)),
                }
            }
        }

        best.map(|(out, in_id, _)| (out, in_id))
    }

    fn find_best_substitute(
        field: &MatchField,
        team_id: u32,
        position_group: PlayerFieldPositionGroup,
    ) -> Option<u32> {
        let team_subs: Vec<&MatchPlayer> = field
            .substitutes
            .iter()
            .filter(|p| p.team_id == team_id)
            .collect();

        if team_subs.is_empty() {
            return None;
        }

        let best = |pool: &mut dyn Iterator<Item = &&MatchPlayer>| -> Option<u32> {
            pool.max_by(|a, b| {
                Self::substitute_readiness(a)
                    .partial_cmp(&Self::substitute_readiness(b))
                    .unwrap_or(Ordering::Equal)
            })
            .map(|p| p.id)
        };

        // Try to find a sub with matching position group
        let position_match =
            best(&mut team_subs.iter().filter(|p| {
                p.tactical_position.current_position.position_group() == position_group
            }));

        if let Some(sub) = position_match {
            return Some(sub);
        }

        // Fallback: best available outfield sub (never use GK as outfield replacement)
        best(&mut team_subs.iter().filter(|p| {
            p.tactical_position.current_position.position_group()
                != PlayerFieldPositionGroup::Goalkeeper
        }))
    }

    /// Ability as the man can actually deliver it this afternoon.
    ///
    /// The forced paths used to reach for the highest-rated body on the
    /// bench and nothing else, so a better player with an empty tank beat a
    /// fit one — and a bench player below the critical line walked on and
    /// was pulled straight back off by the same pass that had just sent him
    /// there. Pricing the tank into the choice settles both without a
    /// threshold anywhere: a man who cannot run is not the best option on
    /// the bench, however good he is when fresh.
    fn substitute_readiness(sub: &MatchPlayer) -> f32 {
        let condition = (sub.player_attributes.condition as f32 / 10_000.0).clamp(0.0, 1.0);
        sub.bench_assessment.level(TacticalDuty::Support) * condition
    }
}

/// Tiny adapter mapping the substitution scorer's per-player snapshot
/// onto the [`CoachLiveMatchContext`] the coach engine consumes.
/// Bundled in its own struct so the conversion is in one place and the
/// pair scorer reads as orchestration.
struct CoachLiveAdapter;

impl CoachLiveAdapter {
    fn live_ctx(
        player: &MatchPlayer,
        live: &LiveSubstitutionStats,
        is_starter: bool,
        date: NaiveDate,
    ) -> CoachLiveMatchContext {
        CoachLiveMatchContext {
            date,
            match_minute: live.match_minute,
            goal_diff: live.goal_diff,
            live_rating: live.live_rating,
            goals: live.goals,
            assists: live.assists,
            errors_leading_to_goal: live.errors_leading_to_goal,
            yellow_cards: live.yellow_cards,
            red_cards: live.red_cards,
            condition_pct: (player.player_attributes.condition as f32 / 10_000.0).clamp(0.0, 1.0),
            is_starter,
        }
    }

    /// Build a neutral live context for a bench player — the sub-in
    /// scorer doesn't have a live rating for him; the coach engine
    /// reads memory only.
    fn live_ctx_sub(
        sub: &MatchPlayer,
        live: &LiveSubstitutionStats,
        date: NaiveDate,
    ) -> CoachLiveMatchContext {
        CoachLiveMatchContext {
            date,
            match_minute: live.match_minute,
            goal_diff: live.goal_diff,
            live_rating: 6.7,
            goals: 0,
            assists: 0,
            errors_leading_to_goal: 0,
            yellow_cards: 0,
            red_cards: 0,
            condition_pct: (sub.player_attributes.condition as f32 / 10_000.0).clamp(0.0, 1.0),
            is_starter: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::builder::PlayerBuilder;
    use crate::r#match::engine::environment::EnvModifiers;
    use crate::r#match::{CoachCard, MatchRng};
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositions, PlayerSkills,
    };

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn build_match_player(birth: NaiveDate, pos: PlayerPositionType) -> MatchPlayer {
        let attrs = PlayerAttributes {
            condition: 9000,
            jadedness: 1000,
            ..Default::default()
        };
        let player = PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("T".to_string(), "P".to_string()))
            .birth_date(birth)
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: pos,
                    level: 18,
                }],
            })
            .player_attributes(attrs)
            .build()
            .unwrap();
        MatchPlayer::from_player(1, &player, pos, false, None)
    }

    fn today() -> NaiveDate {
        d(2025, 6, 1)
    }

    #[test]
    fn youth_protection_fires_for_under_17_with_low_condition() {
        let mut p = build_match_player(d(2010, 1, 1), PlayerPositionType::ForwardLeft); // 15
        p.player_attributes.condition = 4000;
        assert!(YouthProtection::is_candidate(&p, today()));
    }

    #[test]
    fn youth_protection_fires_for_under_17_with_high_jadedness() {
        let mut p = build_match_player(d(2009, 1, 1), PlayerPositionType::MidfielderCenter); // 16
        p.player_attributes.condition = 6000;
        p.player_attributes.jadedness = 9000;
        assert!(YouthProtection::is_candidate(&p, today()));
    }

    #[test]
    fn youth_protection_silent_for_under_17_with_normal_condition() {
        let mut p = build_match_player(d(2010, 1, 1), PlayerPositionType::ForwardLeft);
        p.player_attributes.condition = 7000;
        p.player_attributes.jadedness = 3000;
        assert!(!YouthProtection::is_candidate(&p, today()));
    }

    #[test]
    fn youth_protection_silent_for_18yo_with_low_condition() {
        let mut p = build_match_player(d(2007, 1, 1), PlayerPositionType::ForwardLeft); // 18
        p.player_attributes.condition = 3000;
        assert!(!YouthProtection::is_candidate(&p, today()));
    }

    #[test]
    fn youth_protection_skips_goalkeepers() {
        let mut p = build_match_player(d(2010, 1, 1), PlayerPositionType::Goalkeeper);
        p.player_attributes.condition = 3000;
        assert!(!YouthProtection::is_candidate(&p, today()));
    }

    #[test]
    fn youth_protection_skips_critical_pass_owners() {
        // Below 2000 → critical-injury pass owns it; predicate must
        // defer to that to avoid double-firing.
        let mut p = build_match_player(d(2010, 1, 1), PlayerPositionType::ForwardLeft);
        p.player_attributes.condition = 1500;
        assert!(!YouthProtection::is_candidate(&p, today()));
    }

    #[test]
    fn youth_protection_fires_even_when_force_selected() {
        // The force-selection flag must NOT make the predicate skip the
        // player — that's the whole point.
        let mut p = build_match_player(d(2010, 1, 1), PlayerPositionType::ForwardLeft);
        p.player_attributes.condition = 4000;
        p.is_force_match_selection = true;
        assert!(YouthProtection::is_candidate(&p, today()));
    }

    /// Sub-test for the comment in [`super`] explaining that
    /// `starting_recovery_debt` is NOT re-stamped at substitution
    /// time — the bench-warm value the `MatchPlayer` was built with
    /// IS the value the engine should read for the sub's in-match
    /// drain. This test pins that contract: two identical incoming
    /// subs with the only difference being `starting_recovery_debt`
    /// must drain condition at materially different rates once on
    /// the pitch. If a future change ever zeroed out the field at
    /// swap time (or accidentally re-stamped it to 0.0), this test
    /// would catch it.
    #[test]
    fn higher_starting_recovery_debt_drains_condition_faster_in_match() {
        use crate::r#match::ConditionContext;
        use crate::r#match::defenders::states::shared::{ActivityIntensity, DefenderCondition};
        use nalgebra::Vector3;

        let mut fresh = build_match_player(d(1998, 1, 1), PlayerPositionType::MidfielderCenter);
        let mut heavy_legs =
            build_match_player(d(1998, 1, 1), PlayerPositionType::MidfielderCenter);

        // Identical condition / stamina / NF / jadedness on both —
        // only `starting_recovery_debt` differs. Sub coming on with
        // fresh legs vs sub coming on with chronic accumulated debt.
        fresh.player_attributes.condition = 9_000;
        heavy_legs.player_attributes.condition = 9_000;
        fresh.starting_recovery_debt = 50.0;
        heavy_legs.starting_recovery_debt = 1_400.0;

        // Set both moving at a clearly-running pace so the
        // ConditionProcessor's positive-fatigue branch (where the
        // debt multiplier actually applies) fires. The exact speed
        // isn't load-bearing, just has to land above the running
        // threshold for the `low_fatigue / moderate / high` curve.
        let running_speed = 6.0;
        fresh.velocity = Vector3::new(running_speed, 0.0, 0.0);
        heavy_legs.velocity = Vector3::new(running_speed, 0.0, 0.0);

        // Run a comparable number of ticks through the condition
        // processor — enough that the per-tick deltas accumulate
        // into a measurable difference. The processor reads
        // `starting_recovery_debt` every tick, so the
        // heavy-legs sub should accumulate a larger fatigue
        // total. 400 → 2500 ticks after the 2026-06-11 fatigue
        // normalization (FATIGUE_RATE_MULTIPLIER 0.024 → 0.0035)
        // rescaled per-tick drain ~7× down; the debt mechanism is
        // unchanged, so the same visible gap just needs a
        // proportionally longer running stretch (~25 sim-seconds).
        for tick in 0..2500 {
            let fresh_ctx = ConditionContext {
                in_state_time: tick,
                player: &mut fresh,
                conditions: &EnvModifiers::default(),
                match_progress: 0.5,
                side_on_ball: false,
                ball_dead: false,
            };
            DefenderCondition::new(ActivityIntensity::High).process(fresh_ctx);

            let heavy_ctx = ConditionContext {
                in_state_time: tick,
                player: &mut heavy_legs,
                conditions: &EnvModifiers::default(),
                match_progress: 0.5,
                side_on_ball: false,
                ball_dead: false,
            };
            DefenderCondition::new(ActivityIntensity::High).process(heavy_ctx);
        }

        assert!(
            heavy_legs.player_attributes.condition < fresh.player_attributes.condition,
            "heavy-legs sub ({}) must drain faster than fresh sub ({})",
            heavy_legs.player_attributes.condition,
            fresh.player_attributes.condition
        );
        // And the gap must be meaningful — a 1-point drift would
        // technically pass `<` but wouldn't reflect the design
        // intent. The debt_mult curve produces a 1.0..1.35 range,
        // so a few hundred ticks at full running should leave a
        // visible gap.
        let gap = fresh.player_attributes.condition - heavy_legs.player_attributes.condition;
        assert!(
            gap >= 30,
            "fresh-vs-heavy gap {} too small — starting_recovery_debt isn't moving the needle",
            gap
        );
    }

    // ─────────────────────────────────────────────────────────────────
    // Scored-pair substitution behaviour — covers Section "Improve
    // fatigue / tactical / development logic" from the rework brief.
    // The scenarios are taken from the acceptance criteria: a goal
    // scorer is protected from routine removal; critical condition
    // still wins; late comfortable leads can rest stars; tactical
    // need (chasing) lifts the right replacement type; thin groups
    // are not hollowed out.
    // ─────────────────────────────────────────────────────────────────

    use crate::Tactics;
    use crate::club::team::tactics::MatchTacticType;
    use crate::r#match::ball::Ball;
    use crate::r#match::engine::ball::ball::GoalOrigin;
    use crate::r#match::engine::result::{Score, TeamScore};
    use crate::r#match::squad::squad::MatchSquad;
    use crate::r#match::{MatchContext, MatchField, MatchFieldSize, MatchPlayerCollection};

    /// Build an outfield `MatchPlayer` with the given id, team, age,
    /// position, and condition. Sensible defaults for everything else
    /// — fresh stamina, 14.0 across all skills, no traits, age 24 by
    /// default (so the development-priority bonus is small).
    fn build_player(
        id: u32,
        team_id: u32,
        birth: NaiveDate,
        pos: PlayerPositionType,
        condition: i16,
    ) -> MatchPlayer {
        let attrs = PlayerAttributes {
            condition,
            jadedness: 1000,
            current_ability: 150,
            ..Default::default()
        };

        // Mid-tier skills across the board so trait_fit / need_fit
        // scores are stable, not zeroed out by missing skill data.
        let mut skills = PlayerSkills::default();
        skills.technical.finishing = 14.0;
        skills.technical.passing = 14.0;
        skills.technical.first_touch = 14.0;
        skills.technical.technique = 14.0;
        skills.technical.dribbling = 14.0;
        skills.technical.tackling = 14.0;
        skills.technical.marking = 14.0;
        skills.technical.crossing = 14.0;
        skills.mental.composure = 14.0;
        skills.mental.decisions = 14.0;
        skills.mental.vision = 14.0;
        skills.mental.anticipation = 14.0;
        skills.mental.concentration = 14.0;
        skills.mental.positioning = 14.0;
        skills.mental.off_the_ball = 14.0;
        skills.mental.work_rate = 14.0;
        skills.mental.determination = 14.0;
        skills.mental.aggression = 10.0;
        skills.physical.pace = 14.0;
        skills.physical.acceleration = 14.0;
        skills.physical.agility = 14.0;
        skills.physical.balance = 14.0;
        skills.physical.strength = 14.0;
        skills.physical.stamina = 14.0;
        skills.physical.natural_fitness = 14.0;

        let player = PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("T".to_string(), format!("P{}", id)))
            .birth_date(birth)
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(skills)
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: pos,
                    level: 18,
                }],
            })
            .player_attributes(attrs)
            .build()
            .unwrap();
        MatchPlayer::from_player(team_id, &player, pos, false, None)
    }

    /// Stamp the player with `goals` goals and `assists` assists in
    /// the statistics log so `to_match_end_stats` reports the values
    /// and `LiveSubstitutionStats::from_player` picks them up.
    fn record_goals_and_assists(player: &mut MatchPlayer, goals: u16, assists: u16) {
        for _ in 0..goals {
            player.statistics.add_goal(60, false, GoalOrigin::OpenPlay);
        }
        for _ in 0..assists {
            player.statistics.add_assist(60);
        }
    }

    /// Roster of 11 outfield positions matching `MatchTacticType::T442`
    /// (minus the goalkeeper, which the test inserts separately).
    const T442_OUTFIELD: [PlayerPositionType; 10] = [
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];

    /// Build a fresh 11-player roster for `team_id`. Players are ids
    /// `base_id..base_id + 11`. Tests mutate specific slots after the
    /// fact to set up the scenario they care about.
    fn build_roster(team_id: u32, base_id: u32, birth: NaiveDate) -> Vec<MatchPlayer> {
        let mut roster = Vec::with_capacity(11);
        roster.push(build_player(
            base_id,
            team_id,
            birth,
            PlayerPositionType::Goalkeeper,
            9000,
        ));
        for (i, pos) in T442_OUTFIELD.iter().enumerate() {
            roster.push(build_player(
                base_id + 1 + i as u32,
                team_id,
                birth,
                *pos,
                9000,
            ));
        }
        roster
    }

    fn build_bench(team_id: u32, base_id: u32, birth: NaiveDate) -> Vec<MatchPlayer> {
        // One sub per outfield group, plus a backup GK. Conditions
        // start fresh — the "incoming player" picture.
        vec![
            build_player(
                base_id,
                team_id,
                birth,
                PlayerPositionType::Goalkeeper,
                9500,
            ),
            build_player(
                base_id + 1,
                team_id,
                birth,
                PlayerPositionType::DefenderCenter,
                9500,
            ),
            build_player(
                base_id + 2,
                team_id,
                birth,
                PlayerPositionType::MidfielderCenter,
                9500,
            ),
            build_player(
                base_id + 3,
                team_id,
                birth,
                PlayerPositionType::ForwardCenter,
                9500,
            ),
        ]
    }

    fn make_squad(team_id: u32, main: Vec<MatchPlayer>, subs: Vec<MatchPlayer>) -> MatchSquad {
        MatchSquad {
            team_id,
            team_name: format!("Team{}", team_id),
            tactics: Tactics::new(MatchTacticType::T442),
            main_squad: main,
            substitutes: subs,
            captain_id: None,
            vice_captain_id: None,
            penalty_taker_id: None,
            free_kick_taker_id: None,
            selection_omissions: vec![],
            overlooked: vec![],
            selection: Default::default(),
            coach_snapshot: None,
            coach_card: None,
            familiarity: None,
        }
    }

    /// Build a struct-literal `MatchField` straight from two rosters.
    /// The full `MatchField::new` path runs formation-position
    /// assignment which would drop our hand-built players if their
    /// `tactical_position` doesn't match the formation slots — these
    /// tests sidestep that by writing the struct directly, since
    /// `best_discretionary_pair` only reads `players` / `substitutes`.
    fn make_test_field(
        home_main: Vec<MatchPlayer>,
        home_subs: Vec<MatchPlayer>,
        away_main: Vec<MatchPlayer>,
        away_subs: Vec<MatchPlayer>,
    ) -> MatchField {
        let players: Vec<MatchPlayer> = home_main.into_iter().chain(away_main).collect();
        let substitutes: Vec<MatchPlayer> = home_subs.into_iter().chain(away_subs).collect();
        MatchField {
            penalty_takers: [None; 2],
            size: MatchFieldSize::new(840, 545),
            ball: Ball::with_coord(840.0, 545.0),
            players,
            substitutes,
            departed: Vec::new(),
            vacated: Vec::new(),
            home_team_id: 1,
            away_team_id: 2,
            left_side_players: None,
            left_team_tactics: Tactics::new(MatchTacticType::T442),
            right_side_players: None,
            right_team_tactics: Tactics::new(MatchTacticType::T442),
            home_coach_snapshot: None,
            away_coach_snapshot: None,
        }
    }

    fn adult_birth() -> NaiveDate {
        // 26-year-old — past the development-priority threshold so
        // the dev bonus on bench players is 0.0 by default.
        d(1999, 1, 1)
    }

    #[test]
    fn planned_cameo_changes_the_live_choice_only_when_the_match_allows_it() {
        use crate::club::staff::{
            CoachMemoryStore, CoachProfile, CoachStrategy, PlayerMatchIntent,
        };
        let pos = PlayerPositionType::MidfielderCenterLeft;
        let mut home = build_roster(1, 100, adult_birth());
        for p in &mut home {
            p.is_force_match_selection = p.tactical_position.current_position != pos;
            if !p.is_force_match_selection {
                p.player_attributes.condition = 5000;
            }
        }
        let bench = vec![
            build_player(200, 1, adult_birth(), pos, 9500),
            build_player(201, 1, adult_birth(), pos, 9500),
        ];
        let field = make_test_field(home, bench, build_roster(2, 300, adult_birth()), vec![]);
        let memory = CoachMemoryStore::new();
        let profile = CoachProfile::from_staff(&crate::StaffStub::build());
        let intents = rustc_hash::FxHashMap::from_iter([(
            201,
            PlayerMatchIntent {
                owed: 1.0,
                room: 1.0,
                development: true,
                cameo_from: 70,
                minimum_lead: 2,
                ..Default::default()
            },
        )]);
        let coach = CoachDecisionEngine::new(&memory, &profile, CoachStrategy::DevelopYouth)
            .with_player_intents(&intents);
        let chosen = |minute: u64, lead| {
            Substitutions::best_discretionary_pair_with_coach(
                &field,
                1,
                TacticalNeed::Fatigue,
                lead,
                0,
                minute * 60_000,
                today(),
                1.0,
                0.0,
                Some(&coach),
            )
            .unwrap()
            .1
        };
        assert_eq!(chosen(75, 2), 201);
        assert_eq!(chosen(88, 2), 201);
        assert_eq!(chosen(89, 0), 200);
    }

    #[test]
    fn scoring_striker_at_60pct_protected_from_routine_fatigue_sub() {
        // ForwardLeft on the home team has scored, has a high live
        // rating, and 60% condition. The team also has a knackered
        // anonymous winger (MidfielderLeft) at 35% who is the real
        // candidate for hooking. The ordinary-threshold pair scorer
        // must NOT pick the scorer over the tired winger.
        let mut home = build_roster(1, 100, adult_birth());
        let bench = build_bench(1, 200, adult_birth());
        let away = build_roster(2, 300, adult_birth());

        // Anonymous tired winger.
        let winger_idx = home
            .iter()
            .position(|p| {
                p.tactical_position.current_position == PlayerPositionType::MidfielderLeft
            })
            .unwrap();
        home[winger_idx].player_attributes.condition = 3500;

        // Star scorer — 1 goal, high rating, 60% condition.
        let scorer_idx = home
            .iter()
            .position(|p| p.tactical_position.current_position == PlayerPositionType::ForwardLeft)
            .unwrap();
        record_goals_and_assists(&mut home[scorer_idx], 1, 1);
        let scorer_id = home[scorer_idx].id;
        home[scorer_idx].player_attributes.condition = 6000;
        // Pretend the scorer played 70 minutes.
        home[scorer_idx].entry_match_time_ms = 0;

        let field = make_test_field(home, bench, away, vec![]);

        // Match minute 75, scoreline 1-0 (winning by one — adds
        // decisive protection on top of the goal protection).
        let total_ms = 75 * 60_000;
        let pair = Substitutions::best_discretionary_pair(
            &field,
            1,
            TacticalNeed::Fatigue,
            1,
            0,
            total_ms,
            d(2025, 1, 1),
            1.0,  // full star protection (ordinary state)
            0.85, // ordinary discretionary threshold
        );

        if let Some((out_id, _)) = pair {
            assert_ne!(
                out_id, scorer_id,
                "scorer with 60% condition + 1G/1A + decisive lead should be protected; \
                 instead the engine picked them as the sub-off candidate"
            );
        }
        // The tired winger pair clearing the threshold is fine, but
        // the *scorer* must never be chosen here.
    }

    #[test]
    fn star_scorer_can_be_rested_in_late_comfortable_lead() {
        // Same scorer setup, but the team is 3-0 up at minute 78. The
        // production loop drops protection_dampening to 0.5 in that
        // state and uses a 0.60 threshold — resting the star is OK.
        let mut home = build_roster(1, 100, adult_birth());
        let bench = build_bench(1, 200, adult_birth());
        let away = build_roster(2, 300, adult_birth());

        let scorer_idx = home
            .iter()
            .position(|p| p.tactical_position.current_position == PlayerPositionType::ForwardLeft)
            .unwrap();
        record_goals_and_assists(&mut home[scorer_idx], 1, 0);
        home[scorer_idx].player_attributes.condition = 3500;
        home[scorer_idx].entry_match_time_ms = 0;

        let field = make_test_field(home, bench, away, vec![]);

        // Match minute 78, 3-0 up — late_comfort branch.
        let total_ms = 78 * 60_000;
        let pair = Substitutions::best_discretionary_pair(
            &field,
            1,
            TacticalNeed::Fatigue,
            3,
            0,
            total_ms,
            d(2025, 1, 1),
            0.5,  // late_comfort dampening from production
            0.60, // late_comfort threshold from production
        );

        // The scorer at 35% with halved protection should be eligible.
        assert!(
            pair.is_some(),
            "in a late comfortable lead the engine should be willing \
             to make at least one rest sub"
        );
    }

    #[test]
    fn chasing_a_goal_picks_attacker_pair_over_defender_pair() {
        // Team is chasing. Best pair should bring on a forward to
        // sacrifice a tired midfielder/defender — not the other way
        // around. We seed one tired defender and one tired forward
        // and confirm the forward bench player is selected.
        let mut home = build_roster(1, 100, adult_birth());
        let bench = build_bench(1, 200, adult_birth());
        let away = build_roster(2, 300, adult_birth());

        // Tired defender (DefenderLeft) and a tired midfielder.
        let def_idx = home
            .iter()
            .position(|p| p.tactical_position.current_position == PlayerPositionType::DefenderLeft)
            .unwrap();
        home[def_idx].player_attributes.condition = 3500;

        let mid_idx = home
            .iter()
            .position(|p| {
                p.tactical_position.current_position == PlayerPositionType::MidfielderCenterLeft
            })
            .unwrap();
        home[mid_idx].player_attributes.condition = 4000;

        let bench_fwd_id = bench
            .iter()
            .find(|p| p.tactical_position.current_position == PlayerPositionType::ForwardCenter)
            .unwrap()
            .id;

        let field = make_test_field(home, bench, away, vec![]);

        // Match minute 78, trailing 0-1.
        let total_ms = 78 * 60_000;
        let pair = Substitutions::best_discretionary_pair(
            &field,
            1,
            TacticalNeed::Chasing,
            0,
            1,
            total_ms,
            d(2025, 1, 1),
            1.0,
            0.85,
        );

        let (_, in_id) = pair.expect("a discretionary chase sub should fire");
        assert_eq!(
            in_id, bench_fwd_id,
            "chasing a goal should bring on the bench forward; got {}",
            in_id
        );
    }

    #[test]
    fn a_substitute_is_not_taken_back_off_in_the_pass_that_sent_him_on() {
        // The reported bug, at its smallest: a side makes a change, the man
        // who walks on is the emptiest tank on the pitch (a bench player who
        // was tired when he was picked), and the very next look at the same
        // stoppage reads that tank as the strongest case on the field and
        // takes him straight back off. Two of five changes spent to put one
        // extra player on the pitch.
        let mut home = build_roster(1, 100, adult_birth());
        let bench = build_bench(1, 200, adult_birth());
        let away = build_roster(2, 300, adult_birth());

        let total_ms = 61 * 60_000;

        // Everybody else has run an hour and is tired with it.
        for p in home.iter_mut() {
            p.player_attributes.condition = 6000;
        }

        // The man who came on a moment ago, on an emptier tank than anyone.
        let arrival_idx = home
            .iter()
            .position(|p| {
                p.tactical_position.current_position == PlayerPositionType::MidfielderCenterLeft
            })
            .unwrap();
        home[arrival_idx].player_attributes.condition = 2500;
        home[arrival_idx].starting_condition = 2500;
        home[arrival_idx].entry_match_time_ms = total_ms;
        let arrival_id = home[arrival_idx].id;

        let field = make_test_field(home, bench, away, vec![]);

        let pair = Substitutions::best_discretionary_pair(
            &field,
            1,
            TacticalNeed::Fatigue,
            1,
            0,
            total_ms,
            d(2025, 1, 1),
            1.0,
            0.85,
        );

        if let Some((out_id, _)) = pair {
            assert_ne!(
                out_id, arrival_id,
                "the engine hooked the substitute it had just sent on"
            );
        }
    }

    #[test]
    fn a_substitutes_case_builds_across_his_stint() {
        // The same man, the same tank, judged twice: once the minute he walks
        // on and once a quarter of an hour later. The first reading is not a
        // reading at all; the second is his football.
        let mut home = build_roster(1, 100, adult_birth());
        let bench = build_bench(1, 200, adult_birth());
        let away = build_roster(2, 300, adult_birth());

        let arrival_idx = home
            .iter()
            .position(|p| {
                p.tactical_position.current_position == PlayerPositionType::MidfielderCenterLeft
            })
            .unwrap();
        home[arrival_idx].player_attributes.condition = 3000;
        home[arrival_idx].starting_condition = 3000;
        home[arrival_idx].entry_match_time_ms = 61 * 60_000;
        let arrival = home[arrival_idx].clone();

        let _ = make_test_field(home, bench, away, vec![]);

        let score_at = |now: u64| {
            let live = LiveSubstitutionStats::from_player(&arrival, now, 1, 0);
            SubScoring::sub_off_score_protected(&arrival, &live, TacticalNeed::Fatigue, 1.0)
        };

        let on_arrival = score_at(61 * 60_000);
        let settled = score_at(80 * 60_000);
        assert!(
            on_arrival < -1.0,
            "a man who has just walked on is not a candidate: {on_arrival}"
        );
        assert!(
            settled > 0.0,
            "nineteen minutes later the empty tank is his own: {settled}"
        );
    }

    #[test]
    fn a_starter_is_judged_on_his_football_once_the_match_is_under_way() {
        // The settling ramp is the man's stint, not a gate on the match, so a
        // starter carries no protection from it by the time anybody would
        // consider changing him.
        let mut home = build_roster(1, 100, adult_birth());
        let bench = build_bench(1, 200, adult_birth());
        let away = build_roster(2, 300, adult_birth());

        let tired_idx = home
            .iter()
            .position(|p| {
                p.tactical_position.current_position == PlayerPositionType::MidfielderCenterLeft
            })
            .unwrap();
        home[tired_idx].player_attributes.condition = 3000;
        let tired_id = home[tired_idx].id;

        let field = make_test_field(home, bench, away, vec![]);

        let total_ms = 70 * 60_000;
        let pair = Substitutions::best_discretionary_pair(
            &field,
            1,
            TacticalNeed::Fatigue,
            1,
            0,
            total_ms,
            d(2025, 1, 1),
            1.0,
            0.85,
        );

        let (out_id, _) = pair.expect("a spent starter on 70' is a change worth making");
        assert_eq!(
            out_id, tired_id,
            "the emptiest tank among the settled players should come off"
        );
    }

    #[test]
    fn a_forced_replacement_picks_the_man_who_can_play() {
        // The forced paths used to reach for the best body on the bench and
        // nothing else, so an exhausted star beat a fit squad player — and
        // walked on already below the line the same pass pulls men off at.
        let home = build_roster(1, 100, adult_birth());
        let away = build_roster(2, 300, adult_birth());
        let mut bench = build_bench(1, 200, adult_birth());

        let spent = bench
            .iter_mut()
            .find(|p| p.tactical_position.current_position == PlayerPositionType::MidfielderCenter)
            .unwrap();
        spent.player_attributes.current_ability = 190;
        spent.player_attributes.condition = 1500;

        let fit = bench
            .iter_mut()
            .find(|p| p.tactical_position.current_position == PlayerPositionType::ForwardCenter)
            .unwrap();
        fit.player_attributes.current_ability = 120;
        fit.player_attributes.condition = 9500;
        let fit_id = fit.id;

        let field = make_test_field(home, bench, away, vec![]);

        let chosen =
            Substitutions::find_best_substitute(&field, 1, PlayerFieldPositionGroup::Forward)
                .expect("the bench has an outfield option");
        assert_eq!(
            chosen, fit_id,
            "a 190-rated player on an empty tank is not the best option on the bench"
        );
    }

    #[test]
    fn disruption_penalty_blocks_emptying_a_thin_group() {
        // The "thin group" guard only matters when the bench has no
        // like-for-like sub: pulling the last Forward to bring on a
        // Midfielder would empty the Forward group. We strip the
        // bench Forward to force that situation; the disruption
        // penalty of ∞ should keep the surviving forward on the
        // pitch even though their 2500 condition would otherwise
        // make them an obvious fatigue candidate.
        let mut home = build_roster(1, 100, adult_birth());
        let bench: Vec<MatchPlayer> = build_bench(1, 200, adult_birth())
            .into_iter()
            .filter(|p| {
                p.tactical_position.current_position.position_group()
                    != PlayerFieldPositionGroup::Forward
            })
            .collect();
        let away = build_roster(2, 300, adult_birth());

        // ForwardRight is sent off → only ForwardLeft remains in the
        // Forward group on the pitch.
        let fr_idx = home
            .iter()
            .position(|p| p.tactical_position.current_position == PlayerPositionType::ForwardRight)
            .unwrap();
        home[fr_idx].off_pitch = true;

        let fl_idx = home
            .iter()
            .position(|p| p.tactical_position.current_position == PlayerPositionType::ForwardLeft)
            .unwrap();
        home[fl_idx].player_attributes.condition = 2500;
        let fl_id = home[fl_idx].id;

        let field = make_test_field(home, bench, away, vec![]);

        let total_ms = 75 * 60_000;
        let pair = Substitutions::best_discretionary_pair(
            &field,
            1,
            TacticalNeed::Fatigue,
            1,
            0,
            total_ms,
            d(2025, 1, 1),
            1.0,
            0.85,
        );

        if let Some((out_id, _)) = pair {
            assert_ne!(
                out_id, fl_id,
                "engine pulled the last forward off the pitch despite the \
                 disruption-penalty guard"
            );
        }
    }

    #[test]
    fn one_goal_lead_scorer_protected_against_routine_removal() {
        // Spec: "Protecting a one-goal lead does not remove the only
        // goal scorer unless condition/card risk is high." The decisive
        // bonus (+0.15 when leading by exactly one) keeps the scorer
        // off the candidate list at the ordinary threshold.
        let mut home = build_roster(1, 100, adult_birth());
        let bench = build_bench(1, 200, adult_birth());
        let away = build_roster(2, 300, adult_birth());

        let scorer_idx = home
            .iter()
            .position(|p| p.tactical_position.current_position == PlayerPositionType::ForwardLeft)
            .unwrap();
        record_goals_and_assists(&mut home[scorer_idx], 1, 0);
        let scorer_id = home[scorer_idx].id;
        // Decent condition — no fatigue case to override protection.
        home[scorer_idx].player_attributes.condition = 7000;

        let field = make_test_field(home, bench, away, vec![]);

        let total_ms = 70 * 60_000;
        let pair = Substitutions::best_discretionary_pair(
            &field,
            1,
            TacticalNeed::ProtectingLead,
            1,
            0,
            total_ms,
            d(2025, 1, 1),
            1.0,
            0.85,
        );

        if let Some((out_id, _)) = pair {
            assert_ne!(
                out_id, scorer_id,
                "engine pulled the 1-0 scorer despite decisive-lead protection"
            );
        }
    }

    /// The regression this whole rewrite exists for: the minute a side
    /// reaches for its bench must depend on what the match is doing.
    ///
    /// The old gate was `allowed_in_window(slot, minute)` — a step function
    /// of the minute hand and nothing else, which is why 400 measured
    /// fixtures put the first change of a *losing* side at 71.9' and of a
    /// *winning* side at 72.0'.
    #[test]
    fn willingness_moves_with_the_match_not_the_clock() {
        // An average manager: the seeded temperament is neutralised so the
        // test measures the match, not the man.
        let quiet = |m: u32, gd: i32| {
            let mut p = SubstitutionUrgency::read(m, gd, &[], &[], &CoachCard::neutral(), 0, 0);
            p.total -= p.temperament;
            p
        };
        let first_change_minute = |gd: i32| {
            (20..=95)
                .find(|&m| {
                    quiet(m, gd).clears_at(0, &ChangeOpportunity::new(m, false, false, 0, 5))
                })
                .unwrap_or(120)
        };

        let chasing = first_change_minute(-2);
        let level = first_change_minute(0);
        let protecting = first_change_minute(2);

        assert!(
            chasing + 10 <= level,
            "a side two goals down must change at least ten minutes earlier \
             than a level one: {chasing}' vs {level}'"
        );
        assert!(
            protecting < level,
            "a side protecting a two-goal lead spends a change to kill the \
             game: {protecting}' vs level {level}'"
        );
        assert!(
            chasing < protecting,
            "and chasing must still be the more urgent of the two: \
             {chasing}' vs {protecting}'"
        );
    }

    /// Half-time is a real substitution moment and the busiest single
    /// minute in the real game. The old model could not produce one at all:
    /// discretionary changes were gated to the second half and the first
    /// window opened on 55'.
    #[test]
    fn a_side_with_a_reason_changes_at_the_interval() {
        let pressure = |gd: i32| {
            let mut p = SubstitutionUrgency::read(45, gd, &[], &[], &CoachCard::neutral(), 0, 0);
            p.total -= p.temperament;
            p
        };
        assert!(
            pressure(-2).clears_at(0, &ChangeOpportunity::new(45, true, false, 0, 5)),
            "two down at the break is a half-time change"
        );
        assert!(
            !pressure(0).clears_at(0, &ChangeOpportunity::new(45, true, false, 0, 5)),
            "a level, uneventful first half is not"
        );
        assert!(
            !pressure(-2).clears_at(0, &ChangeOpportunity::new(45, false, false, 0, 5)),
            "and the same pressure in open play on 45' is not enough — \
             the interval is what makes the change cheap"
        );
    }

    /// The bar rises with each change already made, so a side does not
    /// unload its whole bench on one stoppage.
    #[test]
    fn each_change_costs_more_than_the_last() {
        let mut late = SubstitutionUrgency::read(85, -1, &[], &[], &CoachCard::neutral(), 0, 0);
        late.total -= late.temperament;
        let highest_slot = (0..5u8)
            .filter(|&s| late.clears_at(s, &ChangeOpportunity::new(85, false, false, 0, 5)))
            .count();
        assert!(
            highest_slot >= 1,
            "a side a goal down at 85' should be making changes"
        );
        assert!(
            highest_slot < 5,
            "but not all five on the same stoppage: cleared {highest_slot}"
        );
    }

    // ─────────────────────────────────────────────────────────────────
    // End-to-end: process_substitutions integrates the new pair
    // scorer with the existing critical / youth / window gating.
    // Build a real MatchField via MatchField::new and a real
    // MatchContext so the rule-set + sub bookkeeping all run.
    // ─────────────────────────────────────────────────────────────────

    fn make_match_context(
        score_home: u8,
        score_away: u8,
        total_match_time: u64,
    ) -> (MatchField, MatchContext) {
        let home = build_roster(1, 100, adult_birth());
        let home_subs = build_bench(1, 200, adult_birth());
        let away = build_roster(2, 300, adult_birth());
        let away_subs = build_bench(2, 400, adult_birth());

        let home_squad = make_squad(1, home, home_subs);
        let away_squad = make_squad(2, away, away_subs);
        let players = MatchPlayerCollection::from_squads(&home_squad, &away_squad);
        let field = MatchField::new(840, 545, home_squad, away_squad);
        let mut context = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        // Pin the seed. `MatchContext::new` takes one from entropy, and the
        // match seed is what
        // [`SubstitutionUrgency::temperament`](super::urgency::SubstitutionUrgency)
        // draws each side's manager from — so without this every one of
        // these fixtures gets a different coach every run, and a case
        // sitting near the bar passes or fails on the draw. The value is
        // arbitrary; what matters is that it is the same one every time.
        context.rng = MatchRng::from_seed(0x5EED_0F17);
        context.score.home_team = TeamScore::new_with_score(1, score_home);
        context.score.away_team = TeamScore::new_with_score(2, score_away);
        context.total_match_time = total_match_time;
        (field, context)
    }

    fn after_half_time_change() -> (MatchField, MatchContext) {
        let (mut field, mut context) = make_match_context(0, 2, 45 * 60_000);
        context.substitution_windows.open_interval();
        assert!(Substitutions::execute_substitution(
            &mut field,
            &mut context,
            1,
            105,
            201,
            SubstitutionReason::Discretionary,
        ));
        context.substitution_windows.restart();
        field.swap_squads();
        context.players.change_ends();
        (field, context)
    }

    #[test]
    fn a_healthy_substitute_cannot_be_rotated_even_in_extra_time() {
        use crate::r#match::MatchState;

        let (mut field, mut context) = after_half_time_change();
        for player in &mut field.players {
            player.is_force_match_selection = player.id != 201;
        }
        field
            .get_player_mut(201)
            .unwrap()
            .player_attributes
            .condition = 2500;
        context.state.match_state = MatchState::ExtraTimeSecond;
        context.total_match_time = 115 * 60_000;
        Substitutions::process(&mut field, &mut context, 3, today());

        assert_eq!(context.subs_used_by_team(1), 1);
        assert_eq!(context.substitution_windows.spent(true), 0);
        assert!(context.can_substitute(1));
        assert!(context.substitution_break.is_none());
        assert!(field.get_player(201).is_some());
    }

    #[test]
    fn repeat_change_attempts_leave_the_original_exchange_intact() {
        let (mut field, mut context) = after_half_time_change();
        let participation = context.participation.clone();
        assert!(!Substitutions::execute_substitution(
            &mut field,
            &mut context,
            1,
            201,
            202,
            SubstitutionReason::Exhaustion,
        ));

        context.total_match_time = 80 * 60_000;
        field.settle_touchline(60_000);
        assert!(field.departed.is_empty());
        // Even a stale bench listing cannot put a departed or active player back on.
        for id in [105, 201] {
            field.substitutes.push(build_player(
                id,
                1,
                adult_birth(),
                PlayerPositionType::MidfielderLeft,
                9000,
            ));
        }
        let bench: Vec<_> = field.substitutes.iter().map(|p| p.id).collect();
        for (out, incoming) in [(105, 202), (106, 105), (106, 201), (201, 202)] {
            assert!(!Substitutions::execute_substitution(
                &mut field,
                &mut context,
                1,
                out,
                incoming,
                SubstitutionReason::Discretionary,
            ));
        }
        assert_eq!(
            bench,
            field.substitutes.iter().map(|p| p.id).collect::<Vec<_>>()
        );
        assert!(field.get_player(105).is_none());
        assert!(field.get_player(106).is_some());
        assert!(field.get_player(201).is_some());
        assert!(field.departed.is_empty());
        assert!(context.substitution_break.is_none());
        assert_eq!(context.substitution_windows.spent(true), 0);
        assert_eq!(context.subs_used_by_team(1), 1);
        assert_eq!(context.substituted_out_stats.len(), 1);
        assert_eq!(context.substituted_out_physical_snapshots.len(), 1);
        assert_eq!(context.participation, participation);
    }

    #[test]
    fn only_a_hurt_substitute_can_be_considered_after_settling() {
        use crate::r#match::engine::player::injury::InjuryGrade;

        for (grade, minutes, replaced) in [
            (InjuryGrade::Knock, 22, false),
            (InjuryGrade::Hurt, 14, false),
            (InjuryGrade::Hurt, 15, true),
        ] {
            let (mut field, mut context) = after_half_time_change();
            for player in &mut field.players {
                player.is_force_match_selection = player.id != 201;
            }
            let sub = field.get_player_mut(201).unwrap();
            sub.player_attributes.condition = 3000;
            sub.on_injury(grade, context.total_match_time + 60_000);
            context.total_match_time += minutes * 60_000;
            Substitutions::process(&mut field, &mut context, 1, today());
            assert_eq!(
                field.get_player(201).is_none(),
                replaced,
                "{grade:?}, {minutes}'"
            );
        }
    }

    #[test]
    fn a_serious_injury_ends_a_substitutes_stint_once() {
        use crate::r#match::engine::player::injury::InjuryGrade;

        let (mut field, mut context) = after_half_time_change();
        context.total_match_time += 4 * 60_000;
        field
            .get_player_mut(201)
            .unwrap()
            .on_injury(InjuryGrade::Serious, context.total_match_time);
        Substitutions::process_medical(&mut field, &mut context);
        Substitutions::process_medical(&mut field, &mut context);

        assert_eq!(context.subs_used_by_team(1), 2);
        let second = &context.substitutions[1];
        assert_eq!((second.player_out_id, second.player_in_id), (201, 202));
        assert_eq!(second.reason, SubstitutionReason::CriticalInjury);
        assert_eq!(context.substitution_windows.spent(true), 1);
        assert_eq!(context.participation.duration_ms(1, 201), Some(4 * 60_000));
        assert_eq!(context.substituted_out_stats[1].1.minutes_played, 4);
        let snapshot = &context.substituted_out_physical_snapshots[1];
        assert_eq!(snapshot.player_id, 201);
        assert_eq!(snapshot.minutes_played, 4.0);
        assert_eq!(snapshot.injury, Some(InjuryGrade::Serious));
    }

    #[test]
    fn the_real_bench_treats_the_keeper_first_and_takes_care_of_the_tired_teenager() {
        use crate::r#match::engine::player::injury::InjuryGrade;
        let (mut field, mut context) = make_match_context(0, 0, 58 * 60_000);
        let keeper = field
            .players
            .iter_mut()
            .find(|p| {
                p.team_id == 1
                    && p.tactical_position.current_position == PlayerPositionType::Goalkeeper
            })
            .unwrap();
        let keeper_id = keeper.id;
        keeper.on_injury(InjuryGrade::Serious, context.total_match_time);
        let young = field
            .players
            .iter_mut()
            .find(|p| {
                p.team_id == 1
                    && p.tactical_position.current_position == PlayerPositionType::ForwardLeft
            })
            .unwrap();
        let young_id = young.id;
        young.birth_date = d(2009, 1, 1);
        young.player_attributes.condition = 4000;
        Substitutions::process(&mut field, &mut context, 2, today());
        let changes: Vec<_> = context
            .substitutions
            .iter()
            .filter(|s| s.team_id == 1)
            .map(|s| (s.player_out_id, s.reason))
            .collect();
        assert_eq!(
            changes,
            [
                (keeper_id, SubstitutionReason::CriticalInjury),
                (young_id, SubstitutionReason::YouthProtection)
            ]
        );
        assert_eq!(
            field
                .get_player(200)
                .unwrap()
                .tactical_position
                .current_position,
            PlayerPositionType::Goalkeeper
        );
    }

    #[test]
    fn the_real_bench_reconsiders_the_cameo_after_an_equaliser_and_obeys_the_last_window() {
        use crate::club::staff::perception::RoleReading;
        use crate::club::staff::{
            CoachMatchSnapshot, CoachMemoryStore, CoachProfile, CoachStrategy, PlayerMatchIntent,
        };
        use crate::r#match::squad::selection::TacticalDuty;
        let choose =
            |lead: u8, equalised: bool, spent: bool, remaining: usize, attacking_form: bool| {
                let time = 88 * 60_000;
                let (mut field, mut context) = make_match_context(lead, 0, time);
                if equalised {
                    context.score.away_team = TeamScore::new_with_score(2, lead);
                }
                context.max_substitutions_per_team = remaining;
                if spent {
                    for _ in 0..context.substitution_windows.allowance() {
                        context.substitution_windows.open(true);
                        context.substitution_windows.restart();
                    }
                }
                let shirt = if attacking_form {
                    PlayerPositionType::ForwardLeft
                } else {
                    PlayerPositionType::MidfielderCenterLeft
                };
                for p in field.players.iter_mut().filter(|p| p.team_id == 1) {
                    p.is_force_match_selection = p.tactical_position.current_position != shirt;
                    p.player_attributes.condition = if p.is_force_match_selection {
                        9100
                    } else {
                        3500
                    };
                }
                field.substitutes.retain(|p| p.team_id != 1);
                let mut first = build_player(231, 1, adult_birth(), shirt, 9500);
                let mut prospect = build_player(
                    232,
                    1,
                    today() - chrono::Duration::days(18 * 365),
                    shirt,
                    9500,
                );
                for duty in [TacticalDuty::Attack, TacticalDuty::Support] {
                    first.bench_assessment.duties[duty as usize] = Some(RoleReading {
                        level: 126.0,
                        confidence: 0.8,
                    });
                    prospect.bench_assessment.duties[duty as usize] = Some(RoleReading {
                        level: if attacking_form { 153.0 } else { 112.0 },
                        confidence: 0.6,
                    });
                }
                field.substitutes.extend([first, prospect]);
                let mut coach = CoachMatchSnapshot::new(
                    CoachMemoryStore::new(),
                    CoachProfile::neutral(),
                    CoachStrategy::DevelopYouth,
                    today(),
                );
                coach.player_intents.insert(
                    232,
                    PlayerMatchIntent {
                        development: true,
                        room: 1.0,
                        owed: 1.0,
                        cameo_from: 75,
                        minimum_lead: 2,
                        succeeds: None,
                        trial: None,
                    },
                );
                field.home_coach_snapshot = Some(coach);
                Substitutions::process(&mut field, &mut context, 1, today());
                context
                    .substitutions
                    .iter()
                    .find(|s| s.team_id == 1)
                    .map(|s| s.player_in_id)
            };
        assert_eq!(choose(2, false, false, 5, false), Some(232));
        assert_eq!(choose(2, true, false, 5, false), Some(231));
        assert_eq!(choose(0, false, false, 5, true), Some(232));
        assert_eq!(choose(2, false, true, 5, false), None);
        assert_eq!(choose(2, false, false, 0, false), None);
    }

    #[test]
    fn a_double_change_shares_the_stoppage_and_respects_treatment() {
        use crate::r#match::engine::ball::ball::{AwaitedRestart, PassOriginRestart, RestartQuiet};
        let (mut field, mut context) = make_match_context(1, 1, 66 * 60_000);
        let now = context.current_tick();
        field.ball.awaiting_restart = Some(AwaitedRestart {
            taker_id: 109,
            spot: Vector3::zeros(),
            take_from: None,
            settled: true,
            carrying: false,
            origin: PassOriginRestart::DirectFreeKick,
            awarded_tick: now,
            patience_ticks: AwaitedRestart::PATIENCE_TICKS,
            settled_tick: None,
            hold: None,
            quiet: RestartQuiet::default(),
        });
        Substitutions::allow_for_change(&mut field, &mut context, 1, 0);
        let first = field.ball.awaiting_restart.as_ref().unwrap().hold.unwrap();
        assert!(first.until_tick >= now + 1400);
        Substitutions::allow_for_change(&mut field, &mut context, 1, 0);
        let restart = field.ball.awaiting_restart.as_mut().unwrap();
        assert_eq!(restart.hold.unwrap().until_tick, first.until_tick);
        restart.hold_until(DeadTime::Treatment, now + 6000);
        Substitutions::allow_for_change(&mut field, &mut context, 1, 0);
        assert!(
            field
                .ball
                .awaiting_restart
                .as_ref()
                .unwrap()
                .is_held(now + 5999)
        );
    }

    #[test]
    fn process_substitutions_removes_tired_winger_over_high_rated_scorer() {
        // Integration: a non-scoring tired winger should be picked
        // for substitution before a high-rated scoring forward. The
        // pair scorer's star protection makes the scorer-pair score
        // far less than the winger-pair score, so the loop pulls the
        // winger off when it fires the first sub.
        let (mut field, mut context) = make_match_context(2, 1, 78 * 60_000);

        // Set up the home roster's interesting players.
        let scorer_id = field
            .players
            .iter()
            .find(|p| {
                p.team_id == 1
                    && p.tactical_position.current_position == PlayerPositionType::ForwardLeft
            })
            .map(|p| p.id)
            .expect("home forward exists");
        let winger_id = field
            .players
            .iter()
            .find(|p| {
                p.team_id == 1
                    && p.tactical_position.current_position == PlayerPositionType::MidfielderLeft
            })
            .map(|p| p.id)
            .expect("home left mid exists");

        for p in field.players.iter_mut() {
            if p.id == scorer_id {
                record_goals_and_assists(p, 1, 0);
                p.player_attributes.condition = 7000;
            } else if p.id == winger_id {
                p.player_attributes.condition = 3500;
            }
        }

        Substitutions::process(&mut field, &mut context, 5, d(2025, 1, 1));

        // The scorer must not be on the substituted_out list. The
        // winger should be (the only discretionary sub-eligible
        // outfielder with deeply tired condition + no protection).
        let subbed_out_ids: Vec<u32> = context
            .substituted_out_stats
            .iter()
            .map(|(id, _)| *id)
            .collect();
        assert!(
            !subbed_out_ids.contains(&scorer_id),
            "process_substitutions removed the high-rated scorer ({}); subbed out = {:?}",
            scorer_id,
            subbed_out_ids
        );
        assert!(
            subbed_out_ids.contains(&winger_id),
            "process_substitutions should have removed the tired non-scoring winger \
             ({}); subbed out = {:?}",
            winger_id,
            subbed_out_ids
        );
    }

    #[test]
    fn process_substitutions_rotates_normalized_late_match_fatigue() {
        // After the fatigue-rate normalization, ordinary late-match
        // starters sit around 70-76% condition instead of falling into
        // the old 35%/floor range. A full-stint wide midfielder at that
        // level should still be a routine fatigue-sub candidate.
        let (mut field, mut context) = make_match_context(1, 1, 78 * 60_000);

        let winger_id = field
            .players
            .iter()
            .find(|p| {
                p.team_id == 1
                    && p.tactical_position.current_position == PlayerPositionType::MidfielderLeft
            })
            .map(|p| p.id)
            .expect("home left mid exists");

        for p in field.players.iter_mut() {
            if p.id == winger_id {
                p.player_attributes.condition = 7600;
            }
        }

        Substitutions::process(&mut field, &mut context, 5, d(2025, 1, 1));

        let subbed_out_ids: Vec<u32> = context
            .substituted_out_stats
            .iter()
            .map(|(id, _)| *id)
            .collect();
        assert!(
            subbed_out_ids.contains(&winger_id),
            "process_substitutions should rotate the normalized late-match fatigue case \
             ({}); subbed out = {:?}",
            winger_id,
            subbed_out_ids
        );
    }

    #[test]
    fn process_substitutions_uses_bench_late_despite_modest_fatigue_and_weak_bench() {
        use crate::club::staff::perception::RoleReading;
        use crate::club::staff::{
            CoachMatchSnapshot, CoachMemoryStore, CoachProfile, CoachStrategy,
        };
        // In 2026-08-15_1525_1529 the home side led 1-0 from the 19th
        // minute to the 83rd and made zero changes. Exercise the coach
        // and the reserve ratings the live pair scorer actually uses.
        let (mut field, mut context) = make_match_context(1, 0, 80 * 60_000);
        field.home_coach_snapshot = Some(CoachMatchSnapshot::new(
            CoachMemoryStore::new(),
            CoachProfile::neutral(),
            CoachStrategy::WinNow,
            today(),
        ));

        for p in field.players.iter_mut() {
            if p.team_id == 1
                && p.tactical_position.current_position != PlayerPositionType::Goalkeeper
            {
                // Persisted-condition reality: kickoff below 100%,
                // ordinary in-match drain — NOT the deep 35% fatigue
                // the old threshold effectively required.
                p.starting_condition = 8200;
                p.player_attributes.condition = 7600;
            }
        }
        for p in field.substitutes.iter_mut().filter(|p| p.team_id == 1) {
            p.bench_assessment.duties.fill(Some(RoleReading {
                level: 50.0,
                confidence: 0.8,
            }));
        }

        Substitutions::process(&mut field, &mut context, 5, today());

        assert!(
            context.subs_used_by_team(1) >= 1,
            "a leading team with ordinary late-match fatigue and a weaker \
             bench must still use its bench by the 80th minute; subs used = {}",
            context.subs_used_by_team(1)
        );
    }

    #[test]
    fn only_the_first_change_gets_easier_as_time_runs_out() {
        let (field, context) = make_match_context(1, 0, 85 * 60_000);
        let pressure = Substitutions::bench_pressure(&field, &context, 1, 1);
        let threshold = |minute, used| {
            let opportunity = ChangeOpportunity::new(minute, false, false, 0, 5 - used);
            Substitutions::pair_requirements(&pressure, used, &opportunity).1
        };
        assert!(threshold(85, 0) < threshold(75, 0));
        assert!(threshold(85, 0) < Substitutions::PAIR_BAR_DESPERATE);
        assert!(threshold(85, 1) >= Substitutions::PAIR_BAR_DESPERATE);
        assert!(threshold(45, 0) >= Substitutions::PAIR_BAR_DESPERATE);
    }

    #[test]
    fn late_pressure_cannot_force_an_unusable_reserve_onto_the_pitch() {
        use crate::r#match::engine::player::injury::InjuryGrade;

        let (mut field, mut context) = make_match_context(0, 2, 89 * 60_000);
        field.substitutes.retain(|p| p.team_id == 1);
        for p in &mut field.substitutes {
            match p.id {
                200 => {} // The reserve keeper is fit.
                201 => p.player_attributes.condition = 1500,
                202 => p.on_injury(InjuryGrade::Serious, context.total_match_time),
                203 => {
                    p.birth_date = d(2009, 1, 1);
                    p.player_attributes.jadedness = 9000;
                }
                _ => unreachable!(),
            }
        }
        Substitutions::process(&mut field, &mut context, 5, today());
        assert!(context.substitutions.is_empty());
        assert_eq!(context.substitution_windows.spent(true), 0);

        // With a fit outfielder available the same side would make a change.
        let reserve = field.substitutes.iter_mut().find(|p| p.id == 201).unwrap();
        reserve.player_attributes.condition = 9000;
        Substitutions::process(&mut field, &mut context, 5, today());
        assert_eq!(context.substitutions.len(), 1);
        assert_eq!(context.substitutions[0].player_in_id, 201);
    }

    #[test]
    fn process_substitutions_forces_off_critical_condition_scorer() {
        // Sanity check the critical-injury override: even a goal
        // scorer with high rating is pulled off when condition drops
        // below the CRITICAL_CONDITION threshold of 2000. The pair
        // scorer's star protection does NOT apply to this branch.
        let (mut field, mut context) = make_match_context(1, 0, 78 * 60_000);

        let scorer_id = field
            .players
            .iter()
            .find(|p| {
                p.team_id == 1
                    && p.tactical_position.current_position == PlayerPositionType::ForwardLeft
            })
            .map(|p| p.id)
            .expect("home forward exists");

        for p in field.players.iter_mut() {
            if p.id == scorer_id {
                record_goals_and_assists(p, 1, 0);
                // Simulates a mid-match injury — under the
                // CRITICAL_CONDITION = 2000 threshold.
                p.player_attributes.condition = 1500;
            }
        }

        Substitutions::process(&mut field, &mut context, 5, d(2025, 1, 1));

        let subbed_out_ids: Vec<u32> = context
            .substituted_out_stats
            .iter()
            .map(|(id, _)| *id)
            .collect();
        assert!(
            subbed_out_ids.contains(&scorer_id),
            "critical-condition scorer ({}) must be force-subbed; subbed out = {:?}",
            scorer_id,
            subbed_out_ids
        );
    }
}
