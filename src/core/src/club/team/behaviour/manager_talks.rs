//! Manager-driven passes: weekly talks to address transfer requests,
//! morale slumps, playing-time issues; player-initiated playing-time /
//! loan complaints; head-coach contract terminations for surplus
//! players. Tone selection (`pick_tone`) and personality-aware tone
//! modifiers also live here since they're only consumed by the talk
//! conduct functions.

use super::TeamBehaviour;
use crate::club::board::ClubBoard;
use crate::club::player::ManagerPromiseKind;
use crate::club::player::calculators::{
    AutomaticReleaseEligibility, FreeAgentReleaseReason, ReleaseEligibilityContext,
};
use crate::club::player::happiness::{PlayingTimeFrustrationConfig, PlayingTimeOpportunityContext};
use crate::club::player::interaction::{InteractionTone, InteractionTopic};
use crate::club::player::mind::{CareerArc, MindClock};
use crate::club::player::model::assurance::{AssuranceObservation, TalkReading};
use crate::club::staff::CoachPlayerBond;
use crate::club::staff::CoachProfile;
use crate::club::staff::perception::FootballObserver;
use crate::club::team::behaviour::{
    ContractTermination, ManagerTalkResult, ManagerTalkType, PraiseGrounds, TeamBehaviourResult,
};
use crate::club::team::squad::SquadAssetContext;
use crate::context::GlobalContext;
use crate::utils::DateUtils;
use crate::utils::random::engine::RandomEngine;
use crate::{
    ContractType, HappinessEventType, Player, PlayerCollection, PlayerFieldPositionGroup,
    PlayerStatusType, PrivateTalkReason, Staff, StaffCollection, TeamType,
};
use chrono::{Duration, NaiveDate};
use log::debug;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Reverse;

impl Player {
    fn talk_success_chance(&self, manager: &Staff, personal_promise_trust: f32) -> f32 {
        let player = self;
        let man_management = manager.staff_attributes.mental.man_management as f32;
        let motivating = manager.staff_attributes.mental.motivating as f32;
        let temperament = player.attributes.temperament;
        let professionalism = player.attributes.professionalism;
        let loyalty = player.attributes.loyalty;

        // Relationship bonus from existing relationship.
        let relationship_bonus = player
            .relations
            .get_staff(manager.id)
            .map(|r| (r.level / 100.0) * 0.2)
            .unwrap_or(0.0);

        // Rapport, kept-promise track record, and lived experience of the
        // coach's competence move success_chance on top of the raw attribute
        // formula. Trusted coaches have an easier time landing every kind of
        // talk; an exposed coach (low credibility, broken promises) is
        // fighting uphill.
        let rapport_score = player.rapport.score(manager.id) as f32;
        let rapport_chance = (rapport_score / 400.0).clamp(-0.125, 0.25);
        let promise_chance = personal_promise_trust / 100.0;
        let credibility_chance = player.happiness.factors.coach_credibility / 120.0;

        (0.5 + man_management / 40.0 + motivating / 60.0 - temperament / 60.0
            + professionalism / 80.0
            + loyalty / 80.0
            + relationship_bonus
            + rapport_chance
            + promise_chance
            + credibility_chance)
            .clamp(0.1, 0.95)
    }
}

impl TeamBehaviour {
    /// How close a man has to be to the deadline he gave his own plan
    /// before he takes it to the manager. Half of it: he asks while
    /// there is still time for an answer, not once it has run out.
    const PLAN_TALK_PRESSURE: f32 = 0.5;

    pub(super) fn process_manager_player_talks_dated(
        players: &PlayerCollection,
        staffs: &StaffCollection,
        result: &mut TeamBehaviourResult,
        today: Option<NaiveDate>,
    ) {
        // Head-coach lookup: Manager → CaretakerManager → AssistantManager →
        // FirstTeamCoach → Coach. A caretaker / assistant can run morale and
        // preventive talks while the manager seat is open.
        let Some(manager) = staffs.social_head_coach() else {
            return;
        };

        let candidates = Self::collect_talk_candidates(players, manager, today);
        let candidates = Self::cool_and_dedup_talk_candidates(candidates, players, today);

        // Max 4 talks per week, +1 emergency slot for influential players.
        for (player_id, talk_type, _) in candidates.iter().skip(5) {
            if talk_type.concerns_work()
                && let Some(day) = today
                && let Some(plan) = players.find(*player_id).and_then(Player::current_coaching)
                && plan.id.speaker == Some(manager.id)
                && plan.review <= day
            {
                result.delayed_reviews.push(plan.id);
            }
        }
        for (player_id, talk_type, _) in candidates.iter().take(5) {
            if let Some(player) = players.find(*player_id) {
                let speaker = match (talk_type, today) {
                    (ManagerTalkType::MoraleTalk, Some(day)) => {
                        staffs.morale_speaker(day).unwrap_or(manager)
                    }
                    _ => manager,
                };
                let talk_result =
                    Self::conduct_manager_talk(speaker, player, talk_type.clone(), today);
                result.manager_talks.push(talk_result);
            }
        }
    }

    fn collect_talk_candidates(
        players: &PlayerCollection,
        manager: &Staff,
        today: Option<NaiveDate>,
    ) -> Vec<(u32, ManagerTalkType, u8)> {
        let mut talk_candidates: Vec<(u32, ManagerTalkType, u8)> = Vec::new();
        for player in &players.players {
            Self::add_status_talk_candidates(player, today, &mut talk_candidates);
            Self::add_read_talk_candidates(player, manager, today, &mut talk_candidates);
        }
        talk_candidates
    }

    /// Status-driven conversations: transfer requests, unhappiness, the
    /// player's own knock on the door, and preventive morale work.
    fn add_status_talk_candidates(
        player: &Player,
        today: Option<NaiveDate>,
        talk_candidates: &mut Vec<(u32, ManagerTalkType, u8)>,
    ) {
        if let Some(date) = today
            && !player.statuses.has(PlayerStatusType::Req)
            && PrivateTalkInbox::pending_concern(player, date).is_none()
            && player.career_discussion_due(date)
        {
            talk_candidates.push((
                player.id,
                ManagerTalkType::Objective(PrivateTalkReason::TransferStatus),
                89,
            ));
            return;
        }
        // Highest priority: transfer request.
        if player.statuses.has(PlayerStatusType::Req) {
            talk_candidates.push((player.id, ManagerTalkType::TransferDiscussion, 100));
        }

        // High priority: unhappy players. A player the club is moving on has
        // had his conversation — he was told he is not in the plans when he
        // was listed — and the market owns him now. The weekly playing-time
        // talk would otherwise promise him minutes the manager cannot give,
        // and every successful one clears his unhappiness, so the six-month
        // clock behind his own transfer request never completes — seventeen
        // promises in a season to a keeper the board has listed three times.
        if player.statuses.has(PlayerStatusType::Unh) && !player.is_being_moved_on() {
            let talk_type = if player.happiness.factors.playing_time < -5.0 {
                ManagerTalkType::PlayingTimeTalk
            } else {
                ManagerTalkType::MoraleTalk
            };
            talk_candidates.push((player.id, talk_type, 90));
        }

        // Player-requested private talk: an unanswered
        // `AskedForPrivateTalk` routes straight into this week's queue, above
        // everything except a formal transfer request (a Req player's
        // conversation is already the transfer discussion). Priority ≥ 90
        // also bypasses the topic-cooldown gate, so the knock on the door
        // gets answered.
        if let Some(date) = today
            && !player.statuses.has(PlayerStatusType::Req)
            && let Some(reason) = PrivateTalkInbox::pending_reason(player, date)
        {
            let kind = PrivateTalkInbox::talk_type_for(reason, player);
            if !kind.concerns_work() {
                talk_candidates.push((player.id, kind, 95));
            } else if player.current_coaching().is_none() && player.can_discuss_work(date) {
                let priority = if player.has_supported_request(date) {
                    88
                } else {
                    80
                };
                talk_candidates.push((player.id, kind, priority));
            }
        }

        // Proactive: coach talks to high-ability players showing early
        // playing-time frustration BEFORE they become fully unhappy —
        // persuade them to stay patient. Only for developed players (CA >=
        // 80).
        let ability = player.player_attributes.current_ability;
        if ability >= 80
            && player.happiness.factors.playing_time < -3.0
            && !player.statuses.has(PlayerStatusType::Unh)
            && !player.statuses.has(PlayerStatusType::Req)
        {
            let priority = 75 + (ability.saturating_sub(80) / 10).min(15);
            talk_candidates.push((player.id, ManagerTalkType::PlayingTimeTalk, priority));
        }

        // Medium priority: very low morale.
        if player.happiness.morale < 30.0
            && !player.statuses.has(PlayerStatusType::Unh)
            && !player.statuses.has(PlayerStatusType::Req)
        {
            talk_candidates.push((player.id, ManagerTalkType::Motivational, 70));
        }
    }

    /// Conversations read from the manager's own tendencies and the player's
    /// form, praise grounds, and conflict risk.
    fn add_read_talk_candidates(
        player: &Player,
        manager: &Staff,
        today: Option<NaiveDate>,
        talk_candidates: &mut Vec<(u32, ManagerTalkType, u8)>,
    ) {
        // Discipline for poor behaviour + high ability.
        if player.behaviour.is_poor() && player.player_attributes.current_ability > 100 {
            talk_candidates.push((player.id, ManagerTalkType::Discipline, 60));
        }

        let mgr_motivating = manager.staff_attributes.mental.motivating;
        let mgr_discipline = manager.staff_attributes.mental.discipline;

        // A word for the man who has earned one. What the manager can point
        // to decides whether the conversation happens at all and what it is
        // about — a run of form, or the way he has been training. Nothing to
        // point to, no praise.
        if let Some(grounds) = PraiseGrounds::read(player)
            && player.happiness.morale < grounds.morale_ceiling()
        {
            talk_candidates.push((
                player.id,
                ManagerTalkType::Praise,
                grounds.talk_priority(mgr_motivating),
            ));
        }

        // Form-driven discipline — gate on the manager's personality. A
        // strong disciplinarian spots slumps. Read the regressed form so a
        // single stinker doesn't summon a meeting after three games.
        let pos = player.position().position_group();
        let form = player.statistics.average_rating_realistic(pos);
        let apps = player.statistics.total_games();
        if apps >= 3
            && mgr_discipline >= 14
            && form > 0.0
            && form < 5.5
            && player.player_attributes.current_ability >= 70
        {
            talk_candidates.push((player.id, ManagerTalkType::Discipline, 55));
        }

        // Conflict-risk gated preventive talks. The bond's `conflict_risk`
        // reads across staff relation, promise track-record, low rapport, low
        // authority and personality controversy — so a player whose risk has
        // crept above 0.65 is showing the warning signs of a dressing-room
        // incident before anything formal has happened. Catch it early.
        if let Some(date) = today {
            if let Some(priority) = player.work_priority(manager, date) {
                talk_candidates.push((
                    player.id,
                    ManagerTalkType::Objective(PrivateTalkReason::Development),
                    priority,
                ));
            }
            let bond = CoachPlayerBond::build(player, manager, date);
            if let Some(candidate) = ConflictTalkGate::candidate_for(player.id, bond.conflict_risk)
            {
                talk_candidates.push(candidate);
            }
        }
    }

    fn cool_and_dedup_talk_candidates(
        mut talk_candidates: Vec<(u32, ManagerTalkType, u8)>,
        players: &PlayerCollection,
        today: Option<NaiveDate>,
    ) -> Vec<(u32, ManagerTalkType, u8)> {
        // Sort by priority (highest first).
        talk_candidates.sort_by_key(|c| Reverse(c.2));

        // Cooldown gate — drop a candidate if the same topic for the same
        // player is still on cooldown from a previous talk. We can't
        // deduplicate solely on (player, talk_type) because different
        // talk_types map to the same topic; we collapse via the topic. Only
        // emergency talks (priority ≥ 90) may bypass the cooldown so
        // genuinely unhappy players still get attention.
        let mut cooled: Vec<(u32, ManagerTalkType, u8)> = talk_candidates
            .into_iter()
            .filter(|(player_id, talk_type, priority)| {
                if *priority >= 90 {
                    return true;
                }
                let Some(date) = today else { return true };
                let Some(player) = players.find(*player_id) else {
                    return true;
                };
                let topic = talk_type.topic();
                !player.interactions.topic_on_cooldown(topic, date)
            })
            .collect();

        // Dedup so we never emit two talks of the same topic to the same
        // player in one weekly batch.
        let mut seen: Vec<(u32, InteractionTopic)> = Vec::new();
        cooled.retain(|(player_id, talk_type, _)| {
            let topic = talk_type.topic();
            if seen
                .iter()
                .any(|(pid, t)| *pid == *player_id && *t == topic)
            {
                return false;
            }
            seen.push((*player_id, topic));
            true
        });
        cooled
    }

    fn conduct_manager_talk(
        manager: &Staff,
        player: &Player,
        talk_type: ManagerTalkType,
        today: Option<NaiveDate>,
    ) -> ManagerTalkResult {
        let kind = match talk_type {
            ManagerTalkType::PlayingTimeTalk | ManagerTalkType::PlayingTimeRequest => {
                Some(ManagerPromiseKind::PlayingTime)
            }
            ManagerTalkType::TransferDiscussion => Some(ManagerPromiseKind::TransferPermission),
            _ => None,
        };
        let personal_trust = player.personal_promise_trust(manager.id, kind, today);
        let credibility =
            kind.map(|kind| player.promise_credibility_for(kind, Some(manager.id), today));
        let success_chance = player.talk_success_chance(manager, personal_trust);
        let success = RandomEngine::gen_f32() < success_chance;

        // For transfer discussion, the talk going well doesn't guarantee the
        // coach agrees to consider a sale — there's only a 30% chance of
        // that. Either way the request stands: what ends it is a move, or his
        // reasons going away.
        let actual_success = if talk_type == ManagerTalkType::TransferDiscussion && success {
            RandomEngine::gen_f32() < 0.3
        } else {
            success
        };

        // Pick a tone based on talk_type + manager personality. A
        // discipline-heavy coach reaches for Authoritarian; a high
        // man-management coach for Supportive. Honest framing engages when
        // the underlying squad situation contradicts a successful outcome —
        // e.g. "you'll play more" for a player at the bottom of the depth
        // chart. The picker prefers honesty when the manager has high
        // man_management; weak coaches lie.
        let topic = talk_type.topic();
        if let (Some(date), Some(reader)) = (today, AssuranceObservation::reader()) {
            reader.talk_draw(
                player,
                manager,
                date,
                TalkReading {
                    topic,
                    chance: success_chance,
                    accepted: actual_success,
                    personal_trust,
                    credibility,
                },
            );
        }
        let tone = manager.pick_tone_for(&talk_type, player);
        let man_management = manager.staff_attributes.mental.man_management as f32;
        let discipline = manager.staff_attributes.mental.discipline as f32;

        // Honest framing if the talk is a "you'll play more" / "we'll sort it
        // out" promise but the squad situation makes that hard to deliver,
        // AND the manager is honest enough to admit it.
        let honest_framing =
            credibility.is_some_and(|c| c < 50) && (man_management + discipline) / 2.0 >= 12.0;

        let (mut morale_change, mut relationship_change) =
            Self::manager_talk_base_outcome(&talk_type, actual_success);

        // Credibility scaling for promise-bearing successful talks. A promise
        // the player half-believed lifts morale less; a not-credible promise
        // barely helps and primes a hard fall when it breaks.
        if actual_success && let Some(credibility) = credibility {
            let cred_factor = 0.4 + (credibility as f32 / 100.0) * 0.8; // 0.4..1.2
            morale_change *= cred_factor;
            // Honest framing softens the lift but improves rapport — the
            // player respects being told the truth.
            if honest_framing {
                morale_change *= 0.7;
                relationship_change += 0.15;
            }
        }

        // Tone modifier: matching tone with player personality lifts the
        // outcome; mismatch dampens or backfires.
        let (tone_morale_mul, tone_rel_mul) = player.tone_modifier(tone);
        morale_change *= tone_morale_mul;
        relationship_change *= tone_rel_mul;

        // Rapport reception — praise from a trusted coach lands harder,
        // criticism from an untrusted coach lands much harder. Decide tone
        // from the *outcome* (morale_change sign) rather than the talk type
        // alone: a failed playing-time talk that drops morale should read as
        // criticism even though the talk type is nominally "positive".
        // Discipline always reads negative unless the disciplined player
        // ended up morale-positive (rare — e.g. a pro who wanted clear
        // standards).
        let positive_tone = if matches!(talk_type, ManagerTalkType::Discipline) {
            morale_change > 0.0
        } else {
            morale_change >= 0.0
        };
        let rapport_mult = player
            .rapport
            .talk_reception_multiplier(manager.id, positive_tone);
        morale_change *= rapport_mult;

        debug!(
            "Manager talk: {} with player {} - type {:?}, tone {:?}, honest {}, success: {}, cred {:?}",
            manager.full_name,
            player.full_name,
            talk_type,
            tone,
            honest_framing,
            actual_success,
            credibility
        );

        ManagerTalkResult {
            player_id: player.id,
            staff_id: manager.id,
            talk_type,
            success: actual_success,
            morale_change,
            relationship_change,
            tone,
            honest_framing,
            mood_before: player.happiness.morale,
        }
    }

    fn manager_talk_base_outcome(talk_type: &ManagerTalkType, actual_success: bool) -> (f32, f32) {
        match (talk_type, actual_success) {
            (ManagerTalkType::PlayingTimeTalk, true) => (10.0, 0.3),
            (ManagerTalkType::PlayingTimeTalk, false) => (-5.0, -0.1),
            (ManagerTalkType::Objective(_), true) => (3.0, 0.2),
            (ManagerTalkType::Objective(_), false) => (-1.0, -0.1),
            (ManagerTalkType::MoraleTalk, true) => (8.0, 0.3),
            (ManagerTalkType::MoraleTalk, false) => (-3.0, -0.2),
            (ManagerTalkType::TransferDiscussion, true) => (5.0, 0.2),
            (ManagerTalkType::TransferDiscussion, false) => (0.0, 0.0),
            // The honest answer to a man the club is moving on carries no
            // lift and no promise; what it costs him lands as the
            // told-not-in-plans event when the result is applied.
            (ManagerTalkType::MovingOnTalk, _) => (0.0, 0.0),
            (ManagerTalkType::Praise, true) => (5.0, 0.5),
            (ManagerTalkType::Praise, false) => (1.0, 0.1),
            (ManagerTalkType::Discipline, true) => (-3.0, 0.1),
            (ManagerTalkType::Discipline, false) => (-8.0, -0.5),
            (ManagerTalkType::Motivational, true) => (6.0, 0.2),
            (ManagerTalkType::Motivational, false) => (-2.0, -0.1),
            (ManagerTalkType::PlayingTimeRequest, true) => (8.0, 0.3),
            (ManagerTalkType::PlayingTimeRequest, false) => (-5.0, -0.2),
            (ManagerTalkType::LoanRequest, true) => (5.0, 0.2),
            (ManagerTalkType::LoanRequest, false) => (-3.0, -0.1),
        }
    }

    pub(super) fn process_playing_time_complaints(
        players: &PlayerCollection,
        staffs: &StaffCollection,
        result: &mut TeamBehaviourResult,
        ctx: &GlobalContext<'_>,
    ) {
        let manager = match staffs.social_head_coach() {
            Some(m) => m,
            None => return,
        };

        let current_date = ctx.simulation.date.date();

        // Collect complaint candidates with priority score for sorting
        let mut candidates: Vec<(u32, ManagerTalkType, u32)> = players
            .players
            .iter()
            .filter_map(|player| {
                Self::playing_time_complaint(player, current_date)
                    .map(|(talk, priority)| (player.id, talk, priority))
            })
            .collect();

        // Sort by priority descending (most urgent first)
        candidates.sort_by_key(|c| Reverse(c.2));

        // Max 2 complaints per week
        for (player_id, talk_type, _) in candidates.iter().take(2) {
            if let Some(player) = players.find(*player_id) {
                let talk_result = Self::conduct_loan_or_playing_time_talk(
                    manager,
                    player,
                    talk_type.clone(),
                    current_date,
                );
                result.manager_talks.push(talk_result);
            }
        }
    }

    /// One player's playing-time / loan grievance for this week, if any:
    /// the talk he would raise and the urgency that ranks him in the queue.
    fn playing_time_complaint(
        player: &Player,
        current_date: NaiveDate,
    ) -> Option<(ManagerTalkType, u32)> {
        if player.player_attributes.is_injured {
            return None;
        }

        let age = DateUtils::age(player.birth_date, current_date);
        if age < 16 {
            return None;
        }

        // Already has a transfer request or loan status.
        //
        // The homesick youngster no longer needs an exception here:
        // `pursue_loan_home` writes his wants and stamps no `Req` at all
        // (`processing.rs`, fix (a)), so he arrives at this loop clean and
        // reaches the home route below.
        //
        // A man who has had his answer and is waiting for the window to act
        // on it does not go back to be told again.
        if player.statuses.has(PlayerStatusType::Req)
            || player.statuses.has(PlayerStatusType::Loa)
            || player.waits_on_the_window()
            || player.career_discussion_due(current_date)
            || player.mind.career.trial_in_progress(current_date)
            || player
                .mind
                .career
                .history
                .answer
                .is_some_and(|(_, _, next)| current_date < next)
        {
            return None;
        }

        // Skip players already on loan from another club
        if player.is_on_loan() {
            return None;
        }

        let ability = player.player_attributes.current_ability;

        // A player the club is moving on — not needed, or already put up
        // for sale — does not lobby the manager for minutes or a loan; the
        // market owns him, and his own transfer request (the
        // transfer-desire pass) is the channel left to him.
        let squad_status = player.contract.as_ref().map(|c| &c.squad_status);
        if player.is_being_moved_on() {
            return None;
        }

        // Match-opportunity gate — every playing-time grievance is judged
        // on the official fixtures the club has actually played since the
        // player joined, never on calendar days. The gate is `None` while
        // there are zero eligible matches, during the hard grace window,
        // or below the status-specific sample.
        let cfg = PlayingTimeFrustrationConfig::default();
        let opp = player.playing_time_opportunity(current_date);
        let loan_min = player
            .contract_loan
            .as_ref()
            .and_then(|c| c.loan_min_appearances);
        let gate = opp.can_judge(squad_status, &cfg, loan_min);

        // ── Check 1: what his own plan says ──
        //
        // One channel, and it is his. The arc he is living out already
        // knows what he wants and how loudly — its rung IS the goal's rung
        // — so the talk is simply the moment he takes it to the manager.
        let plan = player.mind.career.plan_view(MindClock::day(current_date));
        if let (Some(arc), Some(stage)) = (plan.arc, plan.stage) {
            let talk = match arc {
                CareerArc::ProveOnLoan if stage.is_asking() => Some(ManagerTalkType::LoanRequest),
                // He has outgrown the place. That is a conversation about
                // leaving, not about the team sheet.
                CareerArc::StepUp if stage.is_asking() => Some(ManagerTalkType::TransferDiscussion),
                // He came home with a record and the club has not acted on
                // it. He does not ask for another loan — that is the one
                // answer he has already given.
                CareerArc::ClaimMyPlace | CareerArc::BreakThroughHere
                    if plan.deadline_pressure >= Self::PLAN_TALK_PRESSURE =>
                {
                    Some(ManagerTalkType::PlayingTimeRequest)
                }
                CareerArc::StepDownToPlay if stage.is_asking() => {
                    Some(ManagerTalkType::PlayingTimeRequest)
                }
                _ => None,
            };
            if let Some(talk) = talk
                && (arc == CareerArc::StepUp || !player.willing_to_wait(current_date))
                && !player
                    .interactions
                    .topic_on_cooldown(talk.topic(), current_date)
            {
                // He pushes with what he holds it at, and the deadline he
                // gave himself sharpens it.
                let push = plan.strength.max(plan.deadline_pressure);
                let priority = (push * 100.0) as u32 + age as u32 * 10;
                return Some((talk, priority));
            }
        }

        // ── Check 2: Playing time complaints ──
        // Only skilled players complain.
        if ability < 60 {
            return None;
        }

        // No eligible matches / still in grace / below sample → the player
        // has no playing-time grievance to raise yet.
        let frustration_mult = gate?;

        let raw =
            ComplaintPlayingTime::deficit(player, &opp, &cfg, current_date) * frustration_mult;
        let playing_time_factor = player.response_to_shortfall(raw, current_date);

        if playing_time_factor <= cfg.complaint_threshold {
            // A young player normally asks for a development LOAN, not a
            // permanent exit. But a settled long-term backup — at the club
            // a couple of seasons already, old enough that another loan
            // back to the same bench won't unstick him — needs a PERMANENT
            // move to actually start somewhere. Without this a perpetual
            // #2 (e.g. a young keeper behind an entrenched starter) loans
            // out and returns to the bench indefinitely, never settling
            // anywhere he plays. The talk can still be resolved by giving
            // him minutes; only a genuine, unfixable block escalates to
            // Req → a permanent move.
            let settled_long_term_backup = age >= 21 && opp.days_since_join >= 540;
            let talk_type = if age < 23 && !settled_long_term_backup {
                ManagerTalkType::LoanRequest
            } else {
                ManagerTalkType::PlayingTimeRequest
            };
            // The queue is sorted by time served, so the same two men
            // would head it every week until one was refused.
            if player
                .interactions
                .topic_on_cooldown(talk_type.topic(), current_date)
            {
                return None;
            }

            let priority = opp.eligible_official_matches_since_join as u32 + 50;
            return Some((talk_type, priority));
        }

        None
    }

    /// Head coach reviews the squad for genuinely surplus players whose
    /// contracts can be torn up. This is now gated by the single central
    /// release policy [`AutomaticReleaseEligibility`] — the same gate the
    /// season-start surplus trim and the unresolved-salary fallback use —
    /// so a contracted senior is only mutually terminated when EVERY exit
    /// guard agrees: not on loan / pinned / listed, classified as genuine
    /// squad surplus, clearly below team level (or an old declining
    /// veteran), with negligible market value and a severance the club can
    /// shrug off. A player the market would pay for, an expensive contract,
    /// or anyone still useful is left for the sale / loan / listing systems
    /// instead of being walked for free.
    pub(super) fn process_coach_contract_terminations(
        players: &PlayerCollection,
        staffs: &StaffCollection,
        result: &mut TeamBehaviourResult,
        ctx: &GlobalContext<'_>,
    ) {
        if staffs.social_head_coach().is_none() {
            return;
        }

        let date = ctx.simulation.date.date();

        // Classify every player against the squad the head coach manages
        // (this team's roster). For the main team that is the first-team
        // squad; a reserve / youth coach measures his own deadwood against
        // his own squad's level. Built once and shared across candidates.
        let profile = CoachProfile::from_staff(staffs.head_coach());
        let observer = FootballObserver::Staff {
            profile: &profile,
            club: ctx.club.as_ref().map(|c| c.id),
            team: ctx.team.as_ref().map(|t| t.id),
        };
        let asset_ctx = SquadAssetContext::assess_squad(players, None, observer, date);
        let squad_avg_ability = asset_ctx.squad_avg_level();
        // The squad this coach manages. Below the first team, a "key
        // player" label is standing inside THIS dressing room, not a
        // first-team promise, so it must not shield a player from the
        // release gate the coach is applying to his own deadwood.
        let squad_tier = ctx
            .team
            .as_ref()
            .and_then(|t| t.team_type)
            .unwrap_or(TeamType::Main);

        // Evidence gate. At the very start of a season — before the club has
        // played a meaningful number of official matches — the head coach has
        // not yet seen this squad perform, and the full team-behaviour update
        // fires on the first simulated day (`last_full_update` is `None`) with
        // no warm-up. A mutual termination is a one-way door: the player is
        // walked for free. So it must wait for the season to produce evidence
        // rather than tear up a recognised senior's deal before a ball is
        // kicked. The asset classifier is deliberately early-season-robust for
        // *classification* (it reads prior-season minutes, never the tiny
        // current sample); this guards the *decision* to act on it. Once the
        // squad has accumulated enough matches the pass resumes normally and
        // the surplus is cleared then.
        if asset_ctx.is_early_season() {
            return;
        }

        // Severance / market-value caps scale with this squad's annual
        // wage bill (loanees excluded — they belong to their parent club).
        let annual_wage_bill: u32 = players
            .players
            .iter()
            .filter(|p| !p.is_on_loan())
            .filter_map(|p| p.contract.as_ref().map(|c| c.salary))
            .sum();

        // Reputation inputs for pricing the player exactly as the country
        // listing pass would: the real league reputation and the club's
        // blended market-value reputation, both carried on the context.
        let league_reputation = ctx.club_league_reputation();
        let club_reputation = ctx.club_main_reputation();

        // Per-position-group active headcount on this squad. A free release
        // must never thin a position group below safe match-day cover — the
        // "does not create unsafe squad depth" gate. Decremented as
        // terminations are emitted so two cuts in the same group this week
        // still respect the floor. Loanees / contractless players don't
        // count (they aren't this club's usable depth).
        let mut group_active: FxHashMap<PlayerFieldPositionGroup, usize> = FxHashMap::default();
        for p in &players.players {
            if p.is_on_loan() || p.contract.is_none() {
                continue;
            }
            *group_active
                .entry(p.position().position_group())
                .or_default() += 1;
        }
        // Releasing a player must leave at least this many in his group.
        const MIN_GROUP_AFTER_RELEASE: usize = 2;

        const MAX_TERMINATIONS_PER_WEEK: usize = 2;
        let mut emitted = 0;

        for player in &players.players {
            if emitted >= MAX_TERMINATIONS_PER_WEEK {
                break;
            }
            // Depth guard: never strip a position group below safe cover.
            let group = player.position().position_group();
            let active_in_group = group_active.get(&group).copied().unwrap_or(0);
            if active_in_group <= MIN_GROUP_AFTER_RELEASE {
                continue;
            }
            let market_value = player.value(date, league_reputation, club_reputation);
            let release_ctx = ReleaseEligibilityContext {
                date,
                squad_avg_ability,
                observed_level: asset_ctx.observed_level(player),
                market_value,
                annual_wage_bill,
                asset_class: asset_ctx.classify_in_squad(player, date, squad_tier),
                early_season: asset_ctx.is_early_season(),
                squad_tier,
            };
            if let Some(termination) = CoachTerminationReview::evaluate(player, date, &release_ctx)
            {
                result.contract_terminations.push(termination);
                if let Some(count) = group_active.get_mut(&group) {
                    *count = count.saturating_sub(1);
                }
                emitted += 1;
            }
        }
    }

    /// Player-forced mutual terminations — the other real-world exit door.
    /// A player who has formally asked to leave (or been ground down by a
    /// long playing-time grievance), is frozen out of the side, and cannot
    /// be sold — no buyer met the club's terms through a window — eventually
    /// agrees with the club to tear up the deal and leave on a free.
    ///
    /// This is the mirror image of [`Self::process_coach_contract_terminations`]:
    /// that path clears genuine *surplus* the club has given up on and is
    /// blocked by `AutomaticReleaseEligibility` for protected or valuable
    /// players. This path is *player-driven*, so it fires precisely for the
    /// protected-role / still-valuable player that path refuses to touch —
    /// when he is the one forcing the issue. Ambition and determination make
    /// him push sooner; a valuable player the club would rather keep trying
    /// to sell has to wait longer; a content squad player never triggers it.
    /// The club only agrees when the severance lump is not a cash-flow shock
    /// (tearing up a deal is by construction cheaper than paying it out), and
    /// never when it would strip a position group below safe match-day cover.
    pub(super) fn process_player_forced_terminations(
        players: &PlayerCollection,
        result: &mut TeamBehaviourResult,
        ctx: &GlobalContext<'_>,
    ) {
        let date = ctx.simulation.date.date();

        // A mutual termination is a one-way door; like the coach path, wait
        // until the season has produced evidence of who actually plays.
        let asset_ctx = SquadAssetContext::for_squad(players);
        if asset_ctx.is_early_season() {
            return;
        }

        let annual_wage_bill: u32 = players
            .players
            .iter()
            .filter(|p| !p.is_on_loan())
            .filter_map(|p| p.contract.as_ref().map(|c| c.salary))
            .sum();

        let league_reputation = ctx.club_league_reputation();
        let club_reputation = ctx.club_main_reputation();

        // Per-position-group active headcount — a forced exit must never thin
        // a group below safe cover. Decremented as exits are approved.
        let mut group_active: FxHashMap<PlayerFieldPositionGroup, usize> = FxHashMap::default();
        for p in &players.players {
            if p.is_on_loan() || p.contract.is_none() {
                continue;
            }
            *group_active
                .entry(p.position().position_group())
                .or_default() += 1;
        }
        const MIN_GROUP_AFTER_RELEASE: usize = 2;
        // Player-forced exits are rarer than routine deadwood clearance.
        const MAX_TERMINATIONS_PER_WEEK: usize = 1;
        let mut emitted = 0;

        // Never double-terminate a player the coach path already picked this
        // tick.
        let already: FxHashSet<u32> = result
            .contract_terminations
            .iter()
            .map(|t| t.player_id)
            .collect();

        for player in &players.players {
            if emitted >= MAX_TERMINATIONS_PER_WEEK {
                break;
            }
            if already.contains(&player.id) {
                continue;
            }
            let group = player.position().position_group();
            if group_active.get(&group).copied().unwrap_or(0) <= MIN_GROUP_AFTER_RELEASE {
                continue;
            }
            let market_value = player.value(date, league_reputation, club_reputation);
            if let Some(termination) = PlayerForcedTerminationReview::evaluate(
                player,
                date,
                market_value,
                annual_wage_bill,
            ) {
                result.contract_terminations.push(termination);
                if let Some(count) = group_active.get_mut(&group) {
                    *count = count.saturating_sub(1);
                }
                emitted += 1;
            }
        }
    }

    /// Loan/playing-time talk with enhanced success logic.
    /// For LoanRequest: success depends heavily on player ambition, determination,
    /// and manager's man_management. Ambitious players are harder to convince to stay.
    fn conduct_loan_or_playing_time_talk(
        manager: &Staff,
        player: &Player,
        talk_type: ManagerTalkType,
        date: NaiveDate,
    ) -> ManagerTalkResult {
        let man_management = manager.staff_attributes.mental.man_management as f32;
        let motivating = manager.staff_attributes.mental.motivating as f32;
        let professionalism = player.attributes.professionalism;
        let loyalty = player.attributes.loyalty;
        let ambition = player.attributes.ambition;
        let determination = player.skills.mental.determination;

        let relationship_bonus = player
            .relations
            .get_staff(manager.id)
            .map(|r| (r.level / 100.0) * 0.2)
            .unwrap_or(0.0);

        if talk_type == ManagerTalkType::LoanRequest {
            // For loan requests, "success" means the manager AGREES to loan the player.
            // High ambition/determination players are MORE convincing (harder to deny).
            // Good man_management coaches are more likely to agree to a sensible loan.
            let player_conviction = ambition / 20.0 * 0.4
                + determination / 20.0 * 0.3
                + professionalism / 20.0 * 0.2
                + 0.1;
            let coach_willingness = man_management / 20.0 * 0.5 + motivating / 20.0 * 0.3;

            // Same trio of modifiers as conduct_manager_talk: rapport
            // history, kept-promise track record, and lived coach
            // credibility. A player who trusts the coach tilts the
            // negotiation; a player who doesn't fights uphill.
            let rapport_score = player.rapport.score(manager.id) as f32;
            let rapport_chance = (rapport_score / 400.0).clamp(-0.125, 0.25);
            let personal_promise_trust = player.personal_promise_trust(
                manager.id,
                Some(ManagerPromiseKind::LoanDevelopment),
                Some(date),
            );
            let promise_chance = personal_promise_trust / 100.0;
            let credibility_chance = player.happiness.factors.coach_credibility / 120.0;

            // Base: 50% chance. Player conviction pushes it up, loyalty pulls it down.
            // Final clamp matches conduct_manager_talk so the two paths stay aligned.
            let success_chance = (0.50
                + player_conviction * 0.25
                + coach_willingness * 0.15
                - loyalty / 40.0  // loyal players are less insistent
                + relationship_bonus
                + rapport_chance
                + promise_chance
                + credibility_chance)
                .clamp(0.10, 0.95);

            let success = RandomEngine::gen_f32() < success_chance;
            if let Some(reader) = AssuranceObservation::reader() {
                reader.talk_draw(
                    player,
                    manager,
                    date,
                    TalkReading {
                        topic: talk_type.topic(),
                        chance: success_chance,
                        accepted: success,
                        personal_trust: personal_promise_trust,
                        credibility: None,
                    },
                );
            }

            let (mut morale_change, rel_change) = if success {
                (5.0, 0.2) // Player happy — loan agreed
            } else {
                // Denied loan — ambitious players take it harder
                let morale_hit = -3.0 - (ambition / 20.0) * 4.0; // -3 to -7
                (morale_hit, -0.15)
            };

            // Rapport reception — agreement from a trusted coach lands
            // harder; refusal from an untrusted coach lands much harder
            // (the player reads it as confirmation that the coach
            // doesn't rate them).
            let positive_tone = success;
            let rapport_mult = player
                .rapport
                .talk_reception_multiplier(manager.id, positive_tone);
            morale_change *= rapport_mult;

            let tone = manager.pick_tone_for(&talk_type, player);
            ManagerTalkResult {
                player_id: player.id,
                staff_id: manager.id,
                talk_type,
                success,
                morale_change,
                relationship_change: rel_change,
                tone,
                honest_framing: !success && manager.staff_attributes.mental.man_management >= 12,
                mood_before: player.happiness.morale,
            }
        } else {
            // Standard playing time talk — use existing logic
            Self::conduct_manager_talk(manager, player, talk_type, Some(date))
        }
    }
}

/// Head-coach squad-cleanup wrapper around the central release policy.
/// Builds nothing of its own: it defers entirely to
/// [`AutomaticReleaseEligibility`] (the single gate every club-driven
/// release path shares) and only converts a clean pass into a mutual
/// termination. A blocked player is left untouched here — the surplus
/// trim, the unresolved-salary fallback, and the country listing pass own
/// the sell / loan / keep-and-seek-a-buyer outcomes for him, so the coach
/// pass never tears up a deal those systems would rather monetise.
struct CoachTerminationReview;

impl CoachTerminationReview {
    /// Returns a [`ContractTermination`] only when the player is genuinely
    /// releasable for free; `None` keeps him (still useful, sellable,
    /// expensive to settle, listed, on loan, or contractless).
    fn evaluate(
        player: &Player,
        date: NaiveDate,
        release_ctx: &ReleaseEligibilityContext,
    ) -> Option<ContractTermination> {
        let contract = player.contract.as_ref()?;

        // Already on the market — the sale process owns this player. Never
        // convert a standing listing into a free walk-out.
        if contract.is_transfer_listed {
            return None;
        }

        // Central policy. Anything it blocks (protected role / asset,
        // near team level, valuable, expensive severance, on loan, pinned)
        // is not a free-release candidate.
        if let Some(block) = AutomaticReleaseEligibility::assess(player, release_ctx) {
            debug!(
                "coach termination skipped for {} (id={}): {:?} — CA {} vs squad avg {}, \
                 value={:.0}, severance={} → leaving for the sale/loan/listing systems",
                player.full_name,
                player.id,
                block,
                player.player_attributes.current_ability,
                release_ctx.squad_avg_ability,
                release_ctx.market_value,
                contract.termination_cost(date),
            );
            return None;
        }

        Some(ContractTermination {
            player_id: player.id,
            payout: contract.termination_cost(date),
            reason: FreeAgentReleaseReason::MutualTermination,
        })
    }
}

/// Player-driven counterpart to [`CoachTerminationReview`]. Decides whether a
/// frozen-out player who wants out and cannot be sold has forced a mutual
/// contract termination. See
/// [`TeamBehaviour::process_player_forced_terminations`] for the narrative.
struct PlayerForcedTerminationReview;

impl PlayerForcedTerminationReview {
    /// Base spell a formal transfer request (or long playing-time
    /// unhappiness) must persist before a player-forced mutual termination
    /// is on the table — long enough that a window has come and gone without
    /// a sale. Scaled per player below.
    const BASE_UNSOLD_DAYS: f32 = 180.0;
    /// Frozen out = getting less than this fraction of the matches his role
    /// (squad status) leads him to expect — the minutes share below which a
    /// player concludes he has no future in the side.
    const FROZEN_OUT_MAX_RATIO: f32 = 0.40;

    /// `Some(termination)` when every condition is met, else `None`.
    fn evaluate(
        player: &Player,
        date: NaiveDate,
        market_value: f64,
        annual_wage_bill: u32,
    ) -> Option<ContractTermination> {
        if player.is_on_loan() {
            return None;
        }
        let contract = player.contract.as_ref()?;
        // Only a real professional deal has something to mutually tear up;
        // loan / amateur / non-contract severance is zero and those exits are
        // handled elsewhere.
        if !matches!(
            contract.contract_type,
            ContractType::FullTime | ContractType::PartTime | ContractType::Youth
        ) {
            return None;
        }

        // Must be genuinely frozen out: a large, established playing-time
        // deficit versus what his (now honest) squad status expects. NotNeeded
        // players "accept their fate", so `can_judge` returning None here
        // correctly leaves them to the surplus-release path instead.
        let cfg = PlayingTimeFrustrationConfig::default();
        let opp = player.playing_time_opportunity(date);
        let status = &contract.squad_status;
        opp.can_judge(Some(status), &cfg, contract.loan_min_appearances)?;
        // Involvement as a fraction of what his (now honest) squad status
        // expects, off the same expected-share ladder the complaint model
        // uses so the two systems agree on what "frozen out" means.
        let eligible = opp.eligible_official_matches_since_join as f32;
        let expected =
            (eligible * PlayingTimeFrustrationConfig::expected_start_share(Some(status))).max(1.0);
        let involvement_ratio = (opp.actual_involvement_score(&cfg) / expected).clamp(0.0, 1.0);
        if involvement_ratio > Self::FROZEN_OUT_MAX_RATIO {
            return None;
        }

        // Must want out: a standing transfer request (the sale route has had
        // its chance) or a long-running unhappiness.
        let wants_out_days = player
            .statuses
            .held_for_days(PlayerStatusType::Req, date)
            .unwrap_or(0)
            .max(
                player
                    .statuses
                    .held_for_days(PlayerStatusType::Unh, date)
                    .unwrap_or(0),
            );
        if wants_out_days <= 0 {
            return None;
        }

        // How hard he pushes: ambition + determination shorten the wait; a
        // valuable player the club would rather keep trying to sell lengthens
        // it — it won't give a real asset away for free quickly.
        let push = ((player.attributes.ambition + player.skills.mental.determination) / 40.0)
            .clamp(0.0, 1.0);
        let value_factor = (market_value / 5_000_000.0).clamp(0.0, 2.0) as f32;
        let required_days =
            (Self::BASE_UNSOLD_DAYS * (1.0 + value_factor) / (0.5 + push)).clamp(90.0, 900.0);
        if (wants_out_days as f32) < required_days {
            return None;
        }

        // The club agrees only if the severance lump isn't a cash-flow shock.
        // The haircut settlement is by construction cheaper than paying the
        // deal out, so tearing up always saves net wages — the binding
        // constraint is the size of the one-off payment.
        let severance = contract.termination_cost(date);
        let lump_cap = ClubBoard::lump_sum_cap(annual_wage_bill);
        if severance > lump_cap {
            return None;
        }

        debug!(
            "player-forced mutual termination: {} (id={}) status {:?}, involvement {:.2}, \
             wants-out {}d >= required {:.0}d (value {:.0}, push {:.2}), severance {} <= cap {}",
            player.full_name,
            player.id,
            status,
            involvement_ratio,
            wants_out_days,
            required_days,
            market_value,
            push,
            severance,
            lump_cap,
        );

        Some(ContractTermination {
            player_id: player.id,
            payout: severance,
            reason: FreeAgentReleaseReason::MutualTermination,
        })
    }
}

/// Playing-time deficit for a complaint, on the match-opportunity model.
/// Compares the player's weighted involvement against what his own
/// expectation bar demands across the eligible official matches the
/// club has actually played since he joined.
struct ComplaintPlayingTime;

impl ComplaintPlayingTime {
    /// Returns a value in `[max_negative, 0]`; `0` when the player is
    /// meeting or beating expectations. The caller scales this by the
    /// grace `frustration_multiplier`.
    fn deficit(
        player: &Player,
        opp: &PlayingTimeOpportunityContext,
        cfg: &PlayingTimeFrustrationConfig,
        date: NaiveDate,
    ) -> f32 {
        let eligible = opp.eligible_official_matches_since_join as f32;
        if eligible <= 0.0 {
            return 0.0;
        }
        let status = player.contract.as_ref().map(|c| &c.squad_status);
        // Same bar as the morale factor — the player's own expectation of
        // himself, so the talk pass and the mood never disagree about
        // what he thinks he is owed.
        let expected_share = player.own_expected_start_share(status, date);
        let expected_raw = eligible * expected_share;
        let expected = expected_raw.max(1.0);
        let deficit_ratio = (player.matches_owed(opp, cfg, date) / expected).clamp(0.0, 1.0);
        (cfg.max_negative_playing_time_factor * deficit_ratio)
            .clamp(cfg.max_negative_playing_time_factor, 0.0)
    }
}

impl Staff {
    /// Choose a tone for a manager-player talk based on the talk type and
    /// the manager's mental attributes. The picker prefers tones the
    /// manager is comfortable with: a high-discipline coach reaches for
    /// `Authoritarian`, a high-man-management coach for `Supportive`. The
    /// player's personality isn't a hard gate here — the *modifier* below
    /// applies the matchup penalty instead.
    fn pick_tone_for(&self, talk_type: &ManagerTalkType, _player: &Player) -> InteractionTone {
        let manager = self;
        let man_mgmt = manager.staff_attributes.mental.man_management;
        let discipline = manager.staff_attributes.mental.discipline;
        let motivating = manager.staff_attributes.mental.motivating;

        match talk_type {
            ManagerTalkType::Discipline => {
                if discipline >= 15 {
                    InteractionTone::Authoritarian
                } else {
                    InteractionTone::Demanding
                }
            }
            ManagerTalkType::Praise => {
                if motivating >= 14 {
                    InteractionTone::Supportive
                } else {
                    InteractionTone::Calm
                }
            }
            ManagerTalkType::Motivational => {
                if motivating >= 14 {
                    InteractionTone::Supportive
                } else if discipline >= 14 {
                    InteractionTone::Demanding
                } else {
                    InteractionTone::Calm
                }
            }
            ManagerTalkType::PlayingTimeTalk
            | ManagerTalkType::PlayingTimeRequest
            | ManagerTalkType::TransferDiscussion
            | ManagerTalkType::MovingOnTalk
            | ManagerTalkType::LoanRequest => {
                if man_mgmt >= 15 {
                    InteractionTone::Honest
                } else if man_mgmt >= 11 {
                    InteractionTone::Calm
                } else {
                    InteractionTone::Evasive
                }
            }
            ManagerTalkType::Objective(_) | ManagerTalkType::MoraleTalk => {
                if man_mgmt >= 13 {
                    InteractionTone::Supportive
                } else {
                    InteractionTone::Calm
                }
            }
        }
    }
}

impl Player {
    /// Multipliers applied to (morale_change, relationship_change) given the
    /// chosen tone and the player's personality. Approximations of how each
    /// player type reacts: hot-headed temperaments rebel against
    /// authoritarian, low-pressure personalities retreat under demanding,
    /// honest tones land regardless of personality, evasive tones always
    /// blunt morale and corrode rapport.
    fn tone_modifier(&self, tone: InteractionTone) -> (f32, f32) {
        let player = self;
        let temperament = player.attributes.temperament;
        let pressure = player.attributes.pressure;
        let professionalism = player.attributes.professionalism;
        match tone {
            InteractionTone::Calm => (1.0, 1.0),
            InteractionTone::Demanding => {
                if professionalism >= 14.0 {
                    (1.1, 1.05)
                } else if pressure <= 8.0 {
                    (0.7, 0.7)
                } else {
                    (0.95, 0.9)
                }
            }
            InteractionTone::Supportive => {
                if pressure <= 10.0 {
                    (1.15, 1.1)
                } else {
                    (1.05, 1.05)
                }
            }
            InteractionTone::Honest => (0.9, 1.2),
            InteractionTone::Evasive => (0.6, 0.5),
            InteractionTone::Authoritarian => {
                if temperament <= 8.0 {
                    (0.7, 0.5)
                } else if professionalism >= 15.0 {
                    (1.05, 0.95)
                } else {
                    (0.85, 0.8)
                }
            }
            InteractionTone::Apologetic => (1.05, 1.15),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::club::player::rapport::PlayerRapport;
    use chrono::NaiveDate;

    fn d() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 4, 1).unwrap()
    }

    /// Polarity of `positive_tone` in `conduct_manager_talk` is now
    /// driven by the actual sign of the talk outcome, not the talk
    /// type. A failed PlayingTimeTalk produces morale_change = -5.0,
    /// which should read as negative tone — and through the rapport
    /// multiplier, low rapport should amplify the hit.
    #[test]
    fn failed_playing_time_talk_with_low_rapport_hurts_more_than_neutral() {
        let mut low_rapport = PlayerRapport::new();
        // 30 negative ticks → ramp lands the score around -45 (the
        // floor), the lowest meaningful rapport.
        low_rapport.on_negative(99, d(), 30);

        let neutral = PlayerRapport::new();

        // Replicate the polarity decision from conduct_manager_talk
        // for a failed playing-time talk.
        let morale_change: f32 = -5.0;
        let positive_tone = morale_change >= 0.0;
        assert!(!positive_tone);

        let low_rapport_mult = low_rapport.talk_reception_multiplier(99, positive_tone);
        let neutral_mult = neutral.talk_reception_multiplier(99, positive_tone);

        let low_rapport_morale = morale_change * low_rapport_mult;
        let neutral_morale = morale_change * neutral_mult;

        assert!(
            low_rapport_morale < neutral_morale,
            "failed talk with low rapport should hurt more ({} vs {})",
            low_rapport_morale,
            neutral_morale
        );
    }

    /// Refused LoanRequest with low rapport should likewise hurt
    /// more than the neutral-rapport baseline. The LoanRequest path
    /// already uses `let positive_tone = success;` so the multiplier
    /// is queried with `false` for refusals.
    #[test]
    fn refused_loan_request_with_low_rapport_hurts_more_than_neutral() {
        let mut low_rapport = PlayerRapport::new();
        low_rapport.on_negative(99, d(), 30);
        let neutral = PlayerRapport::new();

        // Default refused-loan morale hit for an ambition=14 player:
        // -3 - (14/20)*4 = -5.8.
        let morale_change: f32 = -5.8;
        let positive_tone = false;

        let low_rapport_morale =
            morale_change * low_rapport.talk_reception_multiplier(99, positive_tone);
        let neutral_morale = morale_change * neutral.talk_reception_multiplier(99, positive_tone);

        assert!(
            low_rapport_morale < neutral_morale,
            "refused loan with low rapport should hurt more ({} vs {})",
            low_rapport_morale,
            neutral_morale
        );
    }

    /// Discipline criticism still uses negative rapport reception
    /// even when the talk "succeeds" (morale_change = -3.0 in the
    /// successful Discipline branch). This is the polarity carve-out
    /// for Discipline — a stern talk that the player accepts is
    /// still criticism.
    #[test]
    fn successful_discipline_still_reads_as_criticism() {
        // Replicate the polarity decision from conduct_manager_talk
        // for a successful Discipline talk (morale_change = -3.0).
        let morale_change: f32 = -3.0;
        let is_discipline = true;
        let positive_tone = if is_discipline {
            morale_change > 0.0
        } else {
            morale_change >= 0.0
        };
        assert!(
            !positive_tone,
            "successful Discipline should still read negative"
        );
    }
}

/// Reads a player's pending `AskedForPrivateTalk` request off the
/// happiness event feed and routes it into the weekly talk queue. A
/// request is "pending" while it's recent and no manager interaction
/// has been logged since it was raised — any talk on any topic counts
/// as the door being answered, because the conversation the request
/// produces is itself logged and stops the routing next week.
struct PrivateTalkInbox;

impl PrivateTalkInbox {
    /// How long a request stays actionable. Matches the event's own
    /// 45-day re-emit cooldown so a stale request can't resurface
    /// after the moment has passed.
    const REQUEST_WINDOW_DAYS: u16 = 45;

    /// The pending request's dominant grievance, if the player has
    /// knocked on the door and nobody has talked to him since.
    fn pending_reason(player: &Player, today: NaiveDate) -> Option<PrivateTalkReason> {
        Self::pending_concern(player, today).or_else(|| player.objective_request(today))
    }

    fn pending_concern(player: &Player, today: NaiveDate) -> Option<PrivateTalkReason> {
        let event = player.happiness.recent_events.iter().find(|e| {
            e.event_type == HappinessEventType::AskedForPrivateTalk
                && e.days_ago <= Self::REQUEST_WINDOW_DAYS
        })?;
        let request_date = today - Duration::days(event.days_ago as i64);
        let answered = player
            .interactions
            .entries
            .iter()
            .any(|i| i.date >= request_date);
        if answered {
            return None;
        }
        let reason = event
            .context
            .as_ref()
            .and_then(|c| c.private_talk_context.as_ref())
            .map(|p| p.reason)
            .unwrap_or(PrivateTalkReason::ManagerRelationship);
        Some(reason)
    }

    /// Map the grievance axis onto the talk the manager actually holds.
    /// Playing time and transfer status have dedicated talk machinery;
    /// the relationship-shaped axes (contract anxiety, status, tactical
    /// role, eroded trust) all resolve through the morale-talk path,
    /// which carries tone selection, outcome recording, and follow-up
    /// promises.
    ///
    /// A man the club is moving on gets the truth instead of a promise:
    /// asked about his minutes or his future, the manager tells him the
    /// club is finding him a move ([`ManagerTalkType::MovingOnTalk`]),
    /// which answers the knock on the door without clearing the
    /// unhappiness a written-off player is entitled to.
    fn talk_type_for(reason: PrivateTalkReason, player: &Player) -> ManagerTalkType {
        let being_moved_on = player.is_being_moved_on();
        match reason {
            PrivateTalkReason::PlayingTime if being_moved_on => ManagerTalkType::MovingOnTalk,
            PrivateTalkReason::PlayingTime => ManagerTalkType::PlayingTimeTalk,
            PrivateTalkReason::ContinentalRegistration
            | PrivateTalkReason::Development
            | PrivateTalkReason::TacticalRole
            | PrivateTalkReason::SettlingIn => ManagerTalkType::Objective(reason),
            PrivateTalkReason::CaptaincyOrStatus | PrivateTalkReason::Contract
                if player.mind.career.objective.and_then(|aim| aim.request()) == Some(reason) =>
            {
                ManagerTalkType::Objective(reason)
            }
            PrivateTalkReason::TransferStatus
                if being_moved_on && !player.statuses.has(PlayerStatusType::Req) =>
            {
                ManagerTalkType::MovingOnTalk
            }
            PrivateTalkReason::TransferStatus => ManagerTalkType::TransferDiscussion,
            PrivateTalkReason::Contract
            | PrivateTalkReason::CaptaincyOrStatus
            | PrivateTalkReason::ManagerRelationship => ManagerTalkType::MoraleTalk,
        }
    }
}

/// Conflict-risk gated candidate generator for the weekly talk picker.
/// Translates the spec thresholds (>0.65 private talk, >0.80 morale
/// rescue) into the existing candidate format. Bundled under a named
/// type so the per-player branch in the talk-picker loop stays compact.
struct ConflictTalkGate;

impl ConflictTalkGate {
    /// Priority for a "soft warning" preventive talk — sits between
    /// the medium-priority Motivational candidate (70) and the
    /// proactive playing-time candidate band (75-90), reflecting "the
    /// coach has noticed but it's not yet on fire".
    const SOFT_WARNING_PRIORITY: u8 = 72;
    /// Priority for an "elevated risk" intervention — high enough to
    /// land above proactive playing-time but below the Unh / Req
    /// emergency band (90+). The coach is reading early signs of a
    /// genuine breakdown.
    const ELEVATED_RISK_PRIORITY: u8 = 85;

    /// Map `conflict_risk` onto a (player_id, talk_type, priority)
    /// candidate, or `None` when the risk sits in the suppress band
    /// (< 0.65). Routes through `MoraleTalk` so the talk picker's
    /// existing morale-talk delivery code (tone selection, outcome
    /// recording, follow-up promise) handles the conversation; the
    /// distinction is just that this candidate fires from a bond
    /// reading rather than from a status flag.
    fn candidate_for(player_id: u32, conflict_risk: f32) -> Option<(u32, ManagerTalkType, u8)> {
        if conflict_risk > 0.80 {
            Some((
                player_id,
                ManagerTalkType::MoraleTalk,
                Self::ELEVATED_RISK_PRIORITY,
            ))
        } else if conflict_risk > 0.65 {
            Some((
                player_id,
                ManagerTalkType::MoraleTalk,
                Self::SOFT_WARNING_PRIORITY,
            ))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod coach_termination_tests {
    //! The head-coach contract-cleanup pass now routes every decision
    //! through the central [`AutomaticReleaseEligibility`] gate, so a
    //! contracted senior is mutually terminated only when he is genuine,
    //! cheap, clearly-below-level surplus — and is otherwise left for the
    //! sale / loan / listing systems instead of being walked for free.
    use super::*;
    use crate::PlayerSquadStatus;
    use crate::club::StaffStub;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::club::staff::{StaffClubContract, StaffPosition, StaffStatus};
    use crate::club::team::squad::SquadAssetClass;
    use crate::context::SimulationContext;
    use crate::shared::fullname::FullName;
    use crate::{
        ContractType, PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPosition,
        PlayerPositionType, PlayerPositions, PlayerSkills,
    };
    use chrono::{Datelike, Duration};

    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 6, 12).unwrap()
        }

        /// Squad context with avg ability 100 and a 1.2M wage bill — the
        /// same calibration the release-gate fixtures use, so the
        /// FullTime severance cap sits at ~12.5K and the market-value cap
        /// at the 100K floor.
        fn ctx(market_value: f64, asset_class: SquadAssetClass) -> ReleaseEligibilityContext {
            ReleaseEligibilityContext {
                date: Self::date(),
                observed_level: None,
                squad_avg_ability: 100,
                market_value,
                annual_wage_bill: 1_200_000,
                asset_class,
                // Existing fixtures predate the ageing-unused exception;
                // an unreadable sample keeps them on the original gate.
                early_season: true,
                squad_tier: TeamType::Main,
            }
        }

        fn contract(
            salary: u32,
            contract_type: ContractType,
            months_remaining: u32,
            status: PlayerSquadStatus,
        ) -> PlayerClubContract {
            let expiration = Self::date() + Duration::days(months_remaining as i64 * 30);
            let mut c = PlayerClubContract::new(salary, expiration);
            c.contract_type = contract_type;
            c.squad_status = status;
            c
        }

        fn player(ability: u8, age: u8, contract: Option<PlayerClubContract>) -> Player {
            Self::player_with_id(1, ability, age, contract)
        }

        fn player_with_id(
            id: u32,
            ability: u8,
            age: u8,
            contract: Option<PlayerClubContract>,
        ) -> Player {
            let birth_year = Self::date().year() - age as i32;
            let attrs = PlayerAttributes {
                current_ability: ability,
                potential_ability: ability,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".to_string(), "Player".to_string()))
                .birth_date(NaiveDate::from_ymd_opt(birth_year, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(attrs)
                .contract(contract)
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, Self::date(), ability);
            player
        }

        /// A staff collection holding only a head coach (Manager seat) — the
        /// minimum `process_coach_contract_terminations` needs to run.
        fn head_coach_only() -> StaffCollection {
            let mut staff = StaffStub::build();
            staff.id = 1;
            staff.contract = Some(StaffClubContract::new(
                50_000,
                NaiveDate::from_ymd_opt(2030, 6, 30).unwrap(),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            StaffCollection::new(vec![staff])
        }

        /// A bare global context at the fixture date — no club attached, so
        /// the reputation lookups return 0, which is all the termination pass
        /// needs for pricing a near-worthless veteran.
        fn ctx_global<'a>() -> GlobalContext<'a> {
            let dt = Self::date().and_hms_opt(0, 0, 0).unwrap();
            GlobalContext::new(SimulationContext::new(dt))
        }

        /// A squad with one genuine cheap-old-surplus senior (id 10, NotNeeded,
        /// CA 60, age 36) behind two first-team regulars in the same position
        /// group. The regulars raise the squad level (so the veteran is clearly
        /// below it) and the wage bill (so the value / severance caps have
        /// headroom), and keep the group ≥3 so a release still leaves safe
        /// cover. `busiest_played` sets one regular's official appearances —
        /// the season-evidence proxy that drives the early-season gate.
        fn surplus_squad(busiest_played: u16) -> PlayerCollection {
            let surplus = Self::player_with_id(
                10,
                60,
                36,
                Some(Self::contract(
                    15_000,
                    ContractType::FullTime,
                    3,
                    PlayerSquadStatus::NotNeeded,
                )),
            );
            let mut reg_a = Self::player_with_id(
                11,
                130,
                25,
                Some(Self::contract(
                    5_000_000,
                    ContractType::FullTime,
                    24,
                    PlayerSquadStatus::FirstTeamRegular,
                )),
            );
            reg_a.statistics.played = busiest_played;
            let reg_b = Self::player_with_id(
                12,
                130,
                25,
                Some(Self::contract(
                    5_000_000,
                    ContractType::FullTime,
                    24,
                    PlayerSquadStatus::FirstTeamRegular,
                )),
            );
            PlayerCollection::new(vec![surplus, reg_a, reg_b])
        }
    }

    // Scenario 3: cheap old declining true-surplus senior — every gate
    // passes, so the coach negotiates a mutual termination, the contract
    // is cleared, Frt is stamped, and the explicit reason is recorded.
    #[test]
    fn cheap_declining_surplus_is_mutually_terminated() {
        let player = Fx::player(
            60,
            33,
            Some(Fx::contract(
                15_000,
                ContractType::FullTime,
                3,
                PlayerSquadStatus::NotNeeded,
            )),
        );
        let ctx = Fx::ctx(20_000.0, SquadAssetClass::TrueSurplus);

        let termination = CoachTerminationReview::evaluate(&player, Fx::date(), &ctx)
            .expect("cheap declining true-surplus senior must be terminable");
        assert_eq!(termination.player_id, player.id);
        assert_eq!(
            termination.reason,
            FreeAgentReleaseReason::MutualTermination
        );

        // Committing the termination clears the contract, stamps Frt, and
        // records the explicit reason in state + decision history.
        let mut p = player;
        p.on_contract_terminated(Fx::date(), termination.reason);
        assert!(p.contract.is_none(), "termination must clear the contract");
        assert!(
            p.statuses.has(PlayerStatusType::Frt),
            "termination must stamp Frt for the free-agent sweep"
        );
        assert_eq!(
            p.release_reason(),
            Some(FreeAgentReleaseReason::MutualTermination),
            "termination must record the explicit mutual-termination reason"
        );
        assert!(
            p.decision_history
                .items
                .iter()
                .any(|d| d.decision == "dec_reason_released_free"),
            "termination must be explained in decision history"
        );
    }

    // Scenario 2: a high-salary full-time player with expensive severance
    // is NOT torn up — the club would have to pay a settlement it won't.
    #[test]
    fn expensive_full_time_contract_is_not_terminated() {
        let player = Fx::player(
            60,
            33,
            Some(Fx::contract(
                2_000_000,
                ContractType::FullTime,
                24,
                PlayerSquadStatus::NotNeeded,
            )),
        );
        let ctx = Fx::ctx(20_000.0, SquadAssetClass::TrueSurplus);
        assert!(
            CoachTerminationReview::evaluate(&player, Fx::date(), &ctx).is_none(),
            "an expensive-to-settle contract must never be auto-terminated"
        );
    }

    // Scenario 1: a valuable surplus senior is a sale, not a free walk-out.
    #[test]
    fn valuable_surplus_senior_is_not_terminated() {
        let player = Fx::player(
            60,
            29,
            Some(Fx::contract(
                15_000,
                ContractType::FullTime,
                24,
                PlayerSquadStatus::NotNeeded,
            )),
        );
        // Market value above the cap → the gate blocks a free release.
        let ctx = Fx::ctx(400_000.0, SquadAssetClass::TrueSurplus);
        assert!(
            CoachTerminationReview::evaluate(&player, Fx::date(), &ctx).is_none(),
            "a player the market would pay for must be sold, not released"
        );
    }

    // Scenario 4: an already transfer-listed player is owned by the sale
    // process — the coach pass must never convert the listing into a free
    // termination, even when the numbers would otherwise clear the gate.
    #[test]
    fn transfer_listed_player_is_not_terminated() {
        let mut contract = Fx::contract(
            15_000,
            ContractType::FullTime,
            3,
            PlayerSquadStatus::NotNeeded,
        );
        contract.is_transfer_listed = true;
        let player = Fx::player(60, 33, Some(contract));
        let ctx = Fx::ctx(20_000.0, SquadAssetClass::TrueSurplus);
        assert!(
            CoachTerminationReview::evaluate(&player, Fx::date(), &ctx).is_none(),
            "a transfer-listed player's contract must not be torn up"
        );
    }

    // Scenario 7: a loaned-in player belongs to his parent club; the
    // borrowing club can never release him.
    #[test]
    fn loaned_player_is_not_terminated() {
        let mut player = Fx::player(
            60,
            33,
            Some(Fx::contract(
                15_000,
                ContractType::FullTime,
                3,
                PlayerSquadStatus::NotNeeded,
            )),
        );
        let mut loan = PlayerClubContract::new(15_000, Fx::date());
        loan.loan_from_club_id = Some(999);
        player.contract_loan = Some(loan);
        let ctx = Fx::ctx(20_000.0, SquadAssetClass::TrueSurplus);
        assert!(
            CoachTerminationReview::evaluate(&player, Fx::date(), &ctx).is_none(),
            "a loaned-in player must never be released by the borrowing club"
        );
    }

    #[test]
    fn force_selection_does_not_change_termination_review() {
        let mut player = Fx::player(
            60,
            33,
            Some(Fx::contract(
                15_000,
                ContractType::FullTime,
                3,
                PlayerSquadStatus::NotNeeded,
            )),
        );
        let ctx = Fx::ctx(20_000.0, SquadAssetClass::TrueSurplus);
        let ordinary = CoachTerminationReview::evaluate(&player, Fx::date(), &ctx).is_some();
        player.is_force_match_selection = true;
        assert_eq!(
            CoachTerminationReview::evaluate(&player, Fx::date(), &ctx).is_some(),
            ordinary
        );
    }

    // A still-useful, non-surplus senior (classified anything other than
    // TrueSurplus) is protected even when his bare numbers look thin — the
    // Zobnin guard, at the coach-termination layer.
    #[test]
    fn non_surplus_asset_class_is_not_terminated() {
        let player = Fx::player(
            60,
            29,
            Some(Fx::contract(
                15_000,
                ContractType::FullTime,
                3,
                PlayerSquadStatus::NotYetSet,
            )),
        );
        let ctx = Fx::ctx(20_000.0, SquadAssetClass::UnknownNeedsEvaluation);
        assert!(
            CoachTerminationReview::evaluate(&player, Fx::date(), &ctx).is_none(),
            "a not-yet-evaluated senior must not be walked for free"
        );
    }

    // The early-season evidence gate: a genuine cheap-old-surplus senior who
    // WOULD pass every release gate is nonetheless left alone while the season
    // is too young to judge the squad (no official matches played), and is
    // only mutually terminated once enough matches have accumulated. This is
    // the "veteran walked for free on simulated day 1" guard, exercised
    // through the full `process_coach_contract_terminations` pass.
    #[test]
    fn early_season_window_defers_coach_terminations_until_evidence() {
        let staffs = Fx::head_coach_only();
        let ctx = Fx::ctx_global();

        // Day 1 / low-evidence window — busiest player has zero appearances.
        let early = Fx::surplus_squad(0);
        let mut result = TeamBehaviourResult::new();
        TeamBehaviour::process_coach_contract_terminations(&early, &staffs, &mut result, &ctx);
        assert!(
            result.contract_terminations.is_empty(),
            "no contract may be torn up before the season has produced evidence"
        );

        // Established season — a squad-mate now has a full appearance sample,
        // so the evidence window has closed and the same veteran is released.
        let established = Fx::surplus_squad(20);
        let mut result = TeamBehaviourResult::new();
        TeamBehaviour::process_coach_contract_terminations(
            &established,
            &staffs,
            &mut result,
            &ctx,
        );
        assert_eq!(
            result.contract_terminations.len(),
            1,
            "once the season has evidence the surplus veteran is mutually terminated"
        );
        assert_eq!(result.contract_terminations[0].player_id, 10);
        assert_eq!(
            result.contract_terminations[0].reason,
            FreeAgentReleaseReason::MutualTermination
        );
    }
}

#[cfg(test)]
mod plan_escalation_tests {
    //! A player takes his own plan to the manager. One channel: the arc
    //! he is living out, at the rung he has said it out loud.
    use super::*;
    use crate::PlayerSquadStatus;
    use crate::club::StaffStub;
    use crate::club::player::interaction::{InteractionOutcome, ManagerInteraction};
    use crate::club::player::mind::{CareerPlan, GoalOrigin, PlanStage};
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::staff::{StaffClubContract, StaffPosition, StaffStatus};
    use crate::context::{GlobalContext, SimulationContext};
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, TeamType,
    };
    use chrono::Datelike;

    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 6, 12).unwrap()
        }

        fn ctx<'a>(team_type: TeamType) -> GlobalContext<'a> {
            let dt = Self::date().and_hms_opt(0, 0, 0).unwrap();
            GlobalContext::new(SimulationContext::new(dt)).with_team_typed(1, team_type)
        }

        fn head_coach_only() -> StaffCollection {
            let mut staff = StaffStub::build();
            staff.id = 1;
            staff.contract = Some(StaffClubContract::new(
                50_000,
                NaiveDate::from_ymd_opt(2030, 6, 30).unwrap(),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            StaffCollection::new(vec![staff])
        }

        /// A settled squad player with the personality to push. `plan`
        /// is the arc he is living out and the rung it has reached.
        fn player(age: u8, plan: Option<(CareerArc, PlanStage, f32)>) -> Player {
            let birth_year = Self::date().year() - age as i32;
            let attrs = PersonAttributes {
                ambition: 14.0,
                loyalty: 10.0,
                ..Default::default()
            };
            let mut skills = PlayerSkills::default();
            skills.mental.determination = 12.0;
            let mut contract =
                PlayerClubContract::new(30_000, NaiveDate::from_ymd_opt(2029, 6, 30).unwrap());
            contract.squad_status = PlayerSquadStatus::MainBackupPlayer;
            let pa = PlayerAttributes {
                current_ability: 90,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(7)
                .full_name(FullName::new("Stuck".to_string(), "Reserve".to_string()))
                .birth_date(NaiveDate::from_ymd_opt(birth_year, 1, 1).unwrap())
                .country_id(1)
                .attributes(attrs)
                .skills(skills)
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(pa)
                .contract(Some(contract))
                .build()
                .unwrap();
            if let Some((arc, stage, deadline_pressure)) = plan {
                let today = MindClock::day(Self::date());
                // A deadline this close is what `deadline_pressure`
                // resolves to; the plan holds the date, not the number.
                let left = ((1.0 - deadline_pressure) * CareerPlan::DEADLINE_HORIZON) as u16;
                let mut career_plan =
                    CareerPlan::new(arc, GoalOrigin::Survival, 0.7, today, left, 0.6);
                career_plan.escalate(stage);
                player.mind.career.plan = Some(career_plan);
            }
            player
        }

        fn run(players: &PlayerCollection, team_type: TeamType) -> TeamBehaviourResult {
            let staffs = Self::head_coach_only();
            let mut result = TeamBehaviourResult::new();
            TeamBehaviour::process_playing_time_complaints(
                players,
                &staffs,
                &mut result,
                &Self::ctx(team_type),
            );
            result
        }
    }

    #[test]
    fn a_man_who_wants_a_season_away_asks_for_the_loan() {
        let players = PlayerCollection::new(vec![Fx::player(
            21,
            Some((CareerArc::ProveOnLoan, PlanStage::Asking, 0.0)),
        )]);
        let result = Fx::run(&players, TeamType::Second);
        assert_eq!(result.manager_talks.len(), 1);
        assert_eq!(result.manager_talks[0].player_id, 7);
        assert_eq!(
            result.manager_talks[0].talk_type,
            ManagerTalkType::LoanRequest
        );
    }

    #[test]
    fn arrival_h08() {
        use crate::club::player::happiness::Arrival;
        let mut player = Fx::player(25, Some((CareerArc::StepUp, PlanStage::Asking, 0.0)));
        player.happiness.arrival = Some(Arrival::sole_offer(7, Fx::date() - Duration::days(120)));
        assert!(player.willing_to_wait(Fx::date()));
        let result = Fx::run(&PlayerCollection::new(vec![player]), TeamType::Main);
        assert_eq!(
            result.manager_talks[0].talk_type,
            ManagerTalkType::TransferDiscussion
        );
    }

    #[test]
    fn a_man_who_has_outgrown_the_place_asks_for_the_move() {
        let players = PlayerCollection::new(vec![Fx::player(
            25,
            Some((CareerArc::StepUp, PlanStage::Asking, 0.0)),
        )]);
        let result = Fx::run(&players, TeamType::Second);
        assert_eq!(result.manager_talks.len(), 1);
        assert_eq!(
            result.manager_talks[0].talk_type,
            ManagerTalkType::TransferDiscussion,
            "a man who has outgrown the club asks for the move, not for the team sheet"
        );
    }

    /// The end of the carousel arc. A returnee with a record gave the
    /// club a deadline; when it runs down he asks for the look he came
    /// home for — never another loan, which is the one answer he has
    /// already given.
    #[test]
    fn a_returnee_whose_deadline_is_running_out_asks_for_a_look() {
        let players = PlayerCollection::new(vec![Fx::player(
            22,
            Some((CareerArc::ClaimMyPlace, PlanStage::Committed, 0.8)),
        )]);
        let result = Fx::run(&players, TeamType::Main);
        assert_eq!(result.manager_talks.len(), 1);
        assert_eq!(
            result.manager_talks[0].talk_type,
            ManagerTalkType::PlayingTimeRequest,
            "sending him out again is the answer he already refused"
        );
    }

    #[test]
    fn no_plan_means_no_escalation() {
        let players = PlayerCollection::new(vec![Fx::player(25, None)]);
        let result = Fx::run(&players, TeamType::Second);
        assert!(
            result.manager_talks.is_empty(),
            "a man who has decided nothing has nothing to raise"
        );
    }

    #[test]
    fn a_plan_he_has_not_said_out_loud_stays_private() {
        let players = PlayerCollection::new(vec![Fx::player(
            21,
            Some((CareerArc::ProveOnLoan, PlanStage::Forming, 0.0)),
        )]);
        let result = Fx::run(&players, TeamType::Second);
        assert!(
            result.manager_talks.is_empty(),
            "the rung IS the escalation — an unspoken arc reaches nobody"
        );
    }

    #[test]
    fn arrival_h01() {
        use crate::club::player::happiness::Arrival;
        let day = Fx::date();
        let mut player = Fx::player(25, None);
        player.last_transfer_date = Some(day - Duration::days(130));
        for _ in 0..20 {
            player.happiness.note_official_non_appearance(true);
        }
        player.happiness.note_official_appearance(true);
        let cfg = PlayingTimeFrustrationConfig::default();
        let owed = |p: &Player| p.matches_owed(&p.playing_time_opportunity(day), &cfg, day);
        let before = owed(&player);
        assert!(TeamBehaviour::playing_time_complaint(&player, day).is_some());
        player.happiness.arrival = Some(Arrival::sole_offer(7, player.last_transfer_date.unwrap()));
        player.review_treatment(day);
        assert_eq!(before, owed(&player));
        assert!(TeamBehaviour::playing_time_complaint(&player, day).is_none());
    }

    #[test]
    fn a_benched_man_does_not_ask_again_while_his_last_talk_is_on_cooldown() {
        let mut benched = Fx::player(25, None);
        benched.happiness.eligible_official_matches_since_join = 20;
        let asked = Fx::run(
            &PlayerCollection::new(vec![benched.clone()]),
            TeamType::Main,
        );
        assert_eq!(asked.manager_talks.len(), 1);
        assert_eq!(
            asked.manager_talks[0].talk_type,
            ManagerTalkType::PlayingTimeRequest
        );

        benched.interactions.push(ManagerInteraction {
            date: Fx::date() - Duration::days(7),
            staff_id: 1,
            topic: InteractionTopic::PlayingTime,
            tone: InteractionTone::Calm,
            player_mood_before: 50.0,
            outcome: InteractionOutcome::PromiseMade,
            promise_created: true,
            relationship_delta: 0.0,
            morale_delta: 0.0,
            cooldown_until: Fx::date() + Duration::days(14),
        });
        let again = Fx::run(&PlayerCollection::new(vec![benched]), TeamType::Main);
        assert!(
            again.manager_talks.is_empty(),
            "a week after his last talk he is still waiting on its answer"
        );
    }

    #[test]
    fn a_refused_man_waits_for_the_window_without_asking_again() {
        let mut refused = Fx::player(25, None);
        refused.happiness.eligible_official_matches_since_join = 20;
        refused.on_playing_time_talk_refused(1);
        let result = Fx::run(&PlayerCollection::new(vec![refused]), TeamType::Main);
        assert!(result.manager_talks.is_empty());
    }

    #[test]
    fn a_returnee_with_time_left_on_his_deadline_waits() {
        let players = PlayerCollection::new(vec![Fx::player(
            22,
            Some((CareerArc::ClaimMyPlace, PlanStage::Committed, 0.0)),
        )]);
        let result = Fx::run(&players, TeamType::Main);
        assert!(
            result.manager_talks.is_empty(),
            "he gave the club a deadline and he means to honour it"
        );
    }
}

#[cfg(test)]
mod player_forced_termination_tests {
    //! The player-driven mutual-termination gate: a frozen-out player who
    //! has asked to leave and cannot be sold forces his contract to be torn
    //! up so he can leave on a free — the door the surplus-only coach path
    //! keeps shut for a protected or valuable player.
    use super::*;
    use crate::PlayerSquadStatus;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills,
    };

    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 6, 12).unwrap()
        }

        /// A 26-year-old full-time backup keeper who has played nothing (20
        /// eligible matches, zero involvement) and has carried a transfer
        /// request for `req_days`. Ambition/determination make him push.
        fn frozen_out_backup(req_days: i64) -> Player {
            let attrs = PersonAttributes {
                ambition: 14.0,
                loyalty: 10.0,
                ..Default::default()
            };
            let mut skills = PlayerSkills::default();
            skills.mental.determination = 12.0;

            let mut contract =
                PlayerClubContract::new(30_000, NaiveDate::from_ymd_opt(2028, 6, 30).unwrap());
            contract.squad_status = PlayerSquadStatus::MainBackupPlayer;

            let pa = PlayerAttributes {
                current_ability: 120,
                ..Default::default()
            };

            let mut player = PlayerBuilder::new()
                .id(9)
                .full_name(FullName::new("Frozen".to_string(), "Keeper".to_string()))
                .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
                .country_id(1)
                .attributes(attrs)
                .skills(skills)
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Goalkeeper,
                        level: 20,
                    }],
                })
                .player_attributes(pa)
                .contract(Some(contract))
                .build()
                .unwrap();

            // Club has played plenty since he joined; he featured in none.
            player.happiness.eligible_official_matches_since_join = 20;
            player.happiness.starts_since_join = 0;
            player.happiness.sub_apps_since_join = 0;
            // A standing transfer request, held long enough that a window
            // has been and gone.
            player.statuses.add(
                Self::date() - Duration::days(req_days),
                PlayerStatusType::Req,
            );
            player
        }
    }

    #[test]
    fn frozen_out_unsold_requester_forces_a_mutual_termination() {
        let player = Fx::frozen_out_backup(400);
        let termination =
            PlayerForcedTerminationReview::evaluate(&player, Fx::date(), 50_000.0, 1_200_000)
                .expect("a frozen-out, long-requested, low-value player should force an exit");
        assert_eq!(termination.player_id, 9);
        assert_eq!(
            termination.reason,
            FreeAgentReleaseReason::MutualTermination
        );
        assert!(
            termination.payout > 0,
            "a full-time deal carries a severance"
        );
    }

    #[test]
    fn a_valuable_player_has_to_wait_longer() {
        // Same grievance and request length, but a real market value — the
        // club would rather keep trying to sell than give an asset away for
        // free, so the required unsold spell runs past 400 days.
        let player = Fx::frozen_out_backup(400);
        assert!(
            PlayerForcedTerminationReview::evaluate(&player, Fx::date(), 20_000_000.0, 1_200_000)
                .is_none(),
            "a valuable player forces a free exit only after a much longer stalemate"
        );
    }

    #[test]
    fn a_player_getting_his_minutes_forces_nothing() {
        let mut player = Fx::frozen_out_backup(400);
        // He actually starts most weeks — not frozen out, no grievance.
        player.happiness.starts_since_join = 15;
        assert!(
            PlayerForcedTerminationReview::evaluate(&player, Fx::date(), 50_000.0, 1_200_000)
                .is_none(),
            "a player getting his minutes has nothing to force an exit over"
        );
    }
}

#[cfg(test)]
mod moving_on_talk_tests {
    //! A player the club is moving on gets no playing-time promise from
    //! the weekly talk queue, and his knock on the door is answered with
    //! the truth rather than a promise the manager cannot keep.
    use super::*;
    use crate::PlayerSquadStatus;
    use crate::club::StaffStub;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::staff::{StaffClubContract, StaffPosition, StaffStatus};
    use crate::shared::fullname::FullName;
    use crate::{
        HappinessEventCause, HappinessEventContext, HappinessEventScope, HappinessEventSeverity,
        PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, PrivateTalkRequestContext,
    };
    use chrono::NaiveDate;

    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 6, 12).unwrap()
        }

        fn head_coach_only() -> StaffCollection {
            let mut staff = StaffStub::build();
            staff.id = 1;
            staff.contract = Some(StaffClubContract::new(
                50_000,
                NaiveDate::from_ymd_opt(2030, 6, 30).unwrap(),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            StaffCollection::new(vec![staff])
        }

        /// An unhappy senior with a playing-time grievance, under the
        /// given first-team label.
        fn unhappy_senior(id: u32, status: PlayerSquadStatus) -> Player {
            let mut contract =
                PlayerClubContract::new(50_000, NaiveDate::from_ymd_opt(2028, 6, 30).unwrap());
            contract.squad_status = status;
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".to_string(), format!("Player{id}")))
                .birth_date(NaiveDate::from_ymd_opt(1998, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Goalkeeper,
                        level: 20,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .contract(Some(contract))
                .build()
                .unwrap();
            player.statuses.add(Self::date(), PlayerStatusType::Unh);
            player.happiness.factors.playing_time = -10.0;
            player
        }

        /// He has asked the manager for a word about his minutes.
        fn asked_about_minutes(player: &mut Player) {
            let ctx = HappinessEventContext::new(
                HappinessEventCause::Other,
                HappinessEventSeverity::Serious,
                HappinessEventScope::Personal,
            )
            .with_private_talk_context(PrivateTalkRequestContext::new(
                PrivateTalkReason::PlayingTime,
            ));
            player.happiness.add_event_with_context(
                HappinessEventType::AskedForPrivateTalk,
                -2.0,
                None,
                ctx,
            );
        }

        fn talks_for(players: Vec<Player>) -> Vec<ManagerTalkType> {
            let players = PlayerCollection::new(players);
            let staffs = Self::head_coach_only();
            let mut result = TeamBehaviourResult::new();
            TeamBehaviour::process_manager_player_talks_dated(
                &players,
                &staffs,
                &mut result,
                Some(Self::date()),
            );
            result
                .manager_talks
                .iter()
                .map(|t| t.talk_type.clone())
                .collect()
        }
    }

    #[test]
    fn an_unhappy_backup_still_gets_his_playing_time_talk() {
        let talks = Fx::talks_for(vec![Fx::unhappy_senior(
            1,
            PlayerSquadStatus::MainBackupPlayer,
        )]);
        assert!(
            talks.contains(&ManagerTalkType::PlayingTimeTalk),
            "an unhappy backup is talked to about his minutes: {talks:?}"
        );
    }

    #[test]
    fn a_written_off_unhappy_player_gets_no_playing_time_promise() {
        let talks = Fx::talks_for(vec![Fx::unhappy_senior(1, PlayerSquadStatus::NotNeeded)]);
        assert!(
            !talks.contains(&ManagerTalkType::PlayingTimeTalk),
            "the manager does not promise minutes to a man he has written off: {talks:?}"
        );
    }

    #[test]
    fn a_listed_player_gets_no_playing_time_promise_either() {
        let mut listed = Fx::unhappy_senior(1, PlayerSquadStatus::MainBackupPlayer);
        listed.contract.as_mut().unwrap().is_transfer_listed = true;
        let talks = Fx::talks_for(vec![listed]);
        assert!(
            !talks.contains(&ManagerTalkType::PlayingTimeTalk),
            "a player the club is selling belongs to the market: {talks:?}"
        );
    }

    #[test]
    fn his_knock_on_the_door_is_answered_with_the_truth() {
        let mut moved_on = Fx::unhappy_senior(1, PlayerSquadStatus::NotNeeded);
        Fx::asked_about_minutes(&mut moved_on);
        let talks = Fx::talks_for(vec![moved_on]);
        assert!(
            talks.contains(&ManagerTalkType::MovingOnTalk),
            "asked about his minutes, a written-off player hears the club is finding him a move: {talks:?}"
        );
        assert!(!talks.contains(&ManagerTalkType::PlayingTimeTalk));
    }

    #[test]
    fn an_ordinary_backup_who_asks_is_promised_minutes() {
        let mut backup = Fx::unhappy_senior(1, PlayerSquadStatus::MainBackupPlayer);
        Fx::asked_about_minutes(&mut backup);
        let talks = Fx::talks_for(vec![backup]);
        assert!(
            talks.contains(&ManagerTalkType::PlayingTimeTalk),
            "{talks:?}"
        );
        assert!(!talks.contains(&ManagerTalkType::MovingOnTalk));
    }
}
