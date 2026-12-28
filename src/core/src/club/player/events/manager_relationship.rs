//! Emit-site logic for the manager-relationship arc and match-day
//! trust events that don't fit cleanly into the per-match handler:
//!
//! * `AskedForPrivateTalk` — formal request when a serious unresolved
//!   concern accumulates over recent weeks.
//! * `ManagerTrustGrowing` / `ManagerTrustEroding` — aggregate moods
//!   built from repeated kept-promise / praise / drop / criticism
//!   signals so the per-match noise rolls up into one weekly headline.
//! * `UnhappyWithTacticalRole` — tactical-usage frustration when the
//!   player is repeatedly slotted into a role he cannot deliver.
//! * `ThreatenedByNewSigning` — positional / status competition reaction
//!   to a new arrival in the same lane.
//! * `BenchedForBigMatch` / `TrustedInBigMatch` — major-fixture
//!   selection / drop, called from the match selection layer.
//! * `SubstitutionFrustration` — early hooks / hooks-while-playing-well
//!   / removed-early-in-big-match.
//! * `InjurySetback` — re-injury or recovery delay.
//! * `ConcernedByClubDirection` / `EncouragedBySquadInvestment` —
//!   transfer-window aggregate reaction.
//!
//! Each emit path is cooldowned and gated to keep the player event feed
//! readable. The catalog magnitudes live in `MoraleEventCatalog`; this
//! module owns the gating + context wiring.

use super::MatchOutcome;
use super::MatchParticipation;
use super::scaling::HappinessScaling;
use crate::club::mind::organs::memory::{ActorRef, EncodingInputs, EpisodeKind, FactClaim};
use crate::club::person::Person;
use crate::club::player::behaviour_config::HappinessConfig;
use crate::club::player::player::Player;
use crate::club::relations::StaffRelation;
use crate::club::staff::coach::PlannedRole;
use crate::{
    BigMatchDecision, BigMatchKind, BigMatchSelectionContext, ChangeType, ClubDirectionContext,
    ClubDirectionEvidence, ClubDirectionKind, HappinessEventCause, HappinessEventContext,
    HappinessEventEvidence, HappinessEventFollowUp, HappinessEventScope, HappinessEventSeverity,
    HappinessEventType, InjuryRecoveryEventContext, InjuryRecoveryEvidence, InjuryRecoveryStage,
    ManagerCriticismReason, ManagerInteractionEventContext, ManagerInteractionTone,
    ManagerInteractionTopic, MatchSelectionContext, NewSigningThreatContext,
    NewSigningThreatReason, PlayerAcceptance, PlayerSquadStatus, PlayerStatusType,
    PrivateTalkReason, PrivateTalkRequestContext, RelationshipChange, RelationshipEvent,
    RivalThreatResponse, RoleStatusEventContext, RoleStatusKind, SelectionDecisionScope,
    SelectionOmissionReason, SelectionRole, SubstitutionFrustrationContext,
    SubstitutionFrustrationKind, SupportEventContext, SupportSetting, SupportSource,
    SupportTrigger,
};
use chrono::NaiveDate;
use std::cmp::Ordering;

/// One side of the weekly manager-trust read, split by the kind of
/// evidence behind it so the row can say what the aggregate was made
/// of. None of the arc's signals are performances — they are promises,
/// words and the team sheet — so a hard-wired `Performance` topic told
/// a man frozen out of the squad that the manager's changing view of
/// him concerned his recent performance level.
struct ManagerTrustLedger {
    /// What the manager has said to him.
    word: f32,
    /// What the manager has promised him, and whether it held.
    promise: f32,
    /// What the team sheet has said, which says it louder.
    selection: f32,
}

impl ManagerTrustLedger {
    fn backing(player: &Player) -> Self {
        ManagerTrustLedger {
            word: player.count_recent(&HappinessEventType::ManagerPraise, 60) as f32 * 0.75
                + player.count_recent(&HappinessEventType::ManagerEncouragement, 60) as f32 * 0.75,
            promise: player.count_recent(&HappinessEventType::PromiseKept, 90) as f32 * 1.5,
            selection: player.count_recent(&HappinessEventType::WonStartingPlace, 90) as f32 * 1.0,
        }
    }

    fn erosion(player: &Player) -> Self {
        ManagerTrustLedger {
            word: player.count_recent(&HappinessEventType::ManagerCriticism, 60) as f32 * 0.5,
            promise: player.count_recent(&HappinessEventType::PromiseBroken, 90) as f32 * 2.0,
            selection: player.count_recent(&HappinessEventType::MatchDropped, 45) as f32 * 0.5
                + player.count_recent(&HappinessEventType::LostStartingPlace, 90) as f32 * 1.5
                + player.count_recent(&HappinessEventType::UnhappyWithTacticalRole, 90) as f32
                    * 1.5,
        }
    }

    fn total(&self) -> f32 {
        self.word + self.promise + self.selection
    }

    /// What the row is about: whichever kind of evidence carried it.
    /// Ties go to the team sheet, then to the promise — a manager's
    /// words are the weakest of the three and never the headline when
    /// something harder says the same thing.
    fn topic(&self) -> ManagerInteractionTopic {
        if self.selection >= self.promise && self.selection >= self.word {
            ManagerInteractionTopic::PlayingTime
        } else if self.promise >= self.word {
            ManagerInteractionTopic::PromiseFollowUp
        } else {
            ManagerInteractionTopic::Other
        }
    }
}

/// Result of a private-talk detection pass. The driver is "what's the
/// dominant grievance", computed from the player's recent event history
/// and current morale state.
#[derive(Debug, Clone, Copy)]
struct PrivateTalkSignal {
    reason: PrivateTalkReason,
    /// Weight of the dominant concern — used to scale severity, not the
    /// catalog magnitude (the catalog already encodes the base).
    severity_score: f32,
}

impl Player {
    // ───────────────────────────────────────────────────────────
    // ToldNotInPlans
    // ───────────────────────────────────────────────────────────

    /// The manager has told the player where he stands: he is in the
    /// shop window, or has no future here at all.
    ///
    /// This is the conversation the sim never used to have. A squad
    /// player could be quietly dropped out of a manager's thinking for
    /// years and nothing ever said so — not to him, not to the events
    /// feed, not to the press, even though the newsroom has carried a
    /// story for it all along. The plan is what makes the verdict
    /// explicit, and this is where the player finds out.
    ///
    /// Cooldowned hard: being told once is a season-defining moment, and
    /// being told the same thing every month is noise.
    pub fn on_told_where_he_stands(&mut self, date: NaiveDate, role: PlannedRole) {
        const COOLDOWN_DAYS: u16 = 180;
        if !role.is_exit_path() {
            return;
        }
        // A man who asked to go and is put up for sale has been given
        // what he asked for.
        self.mind.career.route_closed(date);
        if role == PlannedRole::ShopWindow && self.statuses.has(PlayerStatusType::Req) {
            return;
        }
        if self
            .happiness
            .has_recent_event(&HappinessEventType::ToldNotInPlans, COOLDOWN_DAYS)
        {
            return;
        }
        let catalog = HappinessConfig::default().catalog;
        let magnitude = catalog.magnitude(HappinessEventType::ToldNotInPlans);
        // Being made available is a lesser blow than being written off.
        let magnitude = if matches!(role, PlannedRole::ShopWindow) {
            magnitude * 0.6
        } else {
            magnitude
        };
        let ctx = HappinessEventContext::new(
            HappinessEventCause::ManagerVerdict,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::Personal,
        )
        .with_follow_up(HappinessEventFollowUp::ContractRequestRisk);
        self.happiness.add_event_with_context(
            HappinessEventType::ToldNotInPlans,
            magnitude,
            None,
            ctx,
        );
    }

    // ───────────────────────────────────────────────────────────
    // ReunitedWithFormerManager
    // ───────────────────────────────────────────────────────────

    /// The manager who has just walked in is one he has played for before.
    ///
    /// Every other player in the room gets the new-manager bounce, which is
    /// hope: nobody knows what the new man thinks, so everybody's chances
    /// have just been reset. This player knows exactly what the new man
    /// thinks, and the difference is the whole event. For one of them it is
    /// the best news of his season; for another it is the moment he starts
    /// thinking about leaving.
    ///
    /// Signed and scaled by his own account of the coach — the standing in
    /// his memory's ledger, plus the convictions he has formed about him.
    /// The coach's record is not consulted, which is deliberate: the two of
    /// them are allowed to remember it differently.
    pub fn on_reunited_with_manager(&mut self, coach_id: u32, club_id: u32, date: NaiveDate) {
        let coach = ActorRef::staff(coach_id);
        let mind_ctx = self.mind_context(date, Some(club_id));
        let standing = self.mind.standing_with(coach, &mind_ctx);
        let made_me = self.mind.believes(FactClaim::MadeMeAPlayer, coach);
        let backed_me = self.mind.believes(FactClaim::HeBackedMe, coach);
        let clashed = self.mind.believes(FactClaim::WeClashed, coach);
        let never_trusted = self.mind.believes(FactClaim::NeverTrustedMe, coach);
        let word_worthless = self.mind.believes(FactClaim::HisWordIsWorthless, coach);

        let feeling = (standing + made_me * 0.5 + backed_me * 0.35
            - clashed * 0.5
            - never_trusted * 0.45
            - word_worthless * 0.6)
            .clamp(-1.0, 1.0);

        let catalog = HappinessConfig::default().catalog;
        let magnitude = catalog.magnitude(HappinessEventType::ReunitedWithFormerManager) * feeling;
        let severity = HappinessEventSeverity::from_magnitude(magnitude);
        let ctx = HappinessEventContext::new(
            HappinessEventCause::ManagerVerdict,
            severity,
            HappinessEventScope::Personal,
        );
        self.happiness.add_event_with_context(
            HappinessEventType::ReunitedWithFormerManager,
            magnitude,
            None,
            ctx,
        );

        // And the read of where he stands starts from what he remembers
        // rather than from nothing.
        self.mind.professional.on_reunited(coach, feeling);

        self.mind.remember_with(
            EpisodeKind::ManagerArrived,
            coach,
            &mind_ctx,
            EncodingInputs::neutral(0.5),
            Some(feeling),
        );
    }

    /// His manager has left the club. How it lands depends on what the two
    /// of them were to each other, and whatever he meant to leave over goes
    /// with the man.
    pub fn on_manager_left(&mut self, coach_id: u32, club_id: u32, date: NaiveDate) {
        let magnitude = match self.relations.get_staff(coach_id) {
            Some(rel) => {
                let bond = rel.personal_bond + rel.trust_in_abilities + rel.loyalty * 0.5;
                if bond >= 150.0 {
                    -8.0
                } else if bond >= 100.0 {
                    -4.0
                } else if bond <= -50.0 {
                    3.0
                } else if rel.authority_respect < 30.0 {
                    2.0
                } else {
                    -1.0
                }
            }
            None => -1.0,
        };
        self.happiness
            .add_event(HappinessEventType::ManagerDeparture, magnitude);
        // Filed against the man rather than the badge: a grudge or a debt
        // follows a coach to his next job, and the club he leaves behind
        // owns neither.
        let ctx = self.mind_context(date, Some(club_id));
        self.mind.remember(
            EpisodeKind::ManagerLeftClub,
            ActorRef::staff(coach_id),
            &ctx,
        );
        self.transfer_request.on_manager_left(coach_id);
    }

    // ───────────────────────────────────────────────────────────
    // AskedForPrivateTalk
    // ───────────────────────────────────────────────────────────

    /// Called from the weekly happiness tick AFTER factor recalculation.
    /// Detects a dominant unresolved concern and, when severe enough,
    /// fires an `AskedForPrivateTalk` event with a structured payload
    /// describing which axis the player flagged. Rare and cooldowned —
    /// don't emit for every unhappy player every week.
    pub fn maybe_emit_asked_for_private_talk(&mut self, now: NaiveDate) {
        if self
            .happiness
            .has_recent_event(&HappinessEventType::AskedForPrivateTalk, 45)
        {
            return;
        }
        // High-pro players rarely escalate to a private talk — they
        // brood, sulk, or just leave. Soft gate, not absolute.
        let prof = self.attributes.professionalism;
        let morale = self.happiness.morale;
        let Some(signal) = self.classify_private_talk_signal(now) else {
            return;
        };
        // Severity gate: the dominant grievance must clear a threshold.
        // High-pro players need a sharper signal before they walk in.
        let gate = if prof >= 16.0 { 4.0 } else { 2.5 };
        if signal.severity_score < gate {
            return;
        }
        // Also gate on morale — a player who's content despite isolated
        // signals doesn't need a private chat.
        if morale >= 55.0 {
            return;
        }

        let trust = self.happiness.factors.promise_trust;
        let repeated =
            self.happiness.recent_events.iter().any(|e| {
                e.event_type == HappinessEventType::AskedForPrivateTalk && e.days_ago <= 180
            });

        let private_ctx = PrivateTalkRequestContext::new(signal.reason)
            .with_trust(trust)
            .with_morale(morale)
            .with_repeated(repeated);

        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::AskedForPrivateTalk);
        let severity_mul = (signal.severity_score / 4.0).clamp(0.6, 1.6);
        let magnitude = base * severity_mul;

        let happiness_ctx = HappinessEventContext::new(
            signal.reason.happiness_cause(),
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::Personal,
        )
        .with_private_talk_context(private_ctx)
        .with_follow_up(if repeated {
            HappinessEventFollowUp::ContractRequestRisk
        } else {
            HappinessEventFollowUp::ManagerInterventionRisk
        });
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::AskedForPrivateTalk,
            magnitude,
            None,
            happiness_ctx,
            45,
        );
    }

    /// Pick the dominant grievance from the player's recent event
    /// history + current state. Returns `None` when no axis is loud
    /// enough to warrant a private conversation.
    fn classify_private_talk_signal(&self, now: NaiveDate) -> Option<PrivateTalkSignal> {
        // Count recent signals by axis. Use 60-day windows so a single
        // bad week doesn't push the player to escalate.
        let dropped = self.count_recent(&HappinessEventType::MatchDropped, 60) as f32;
        let lack_minutes = self.count_recent(&HappinessEventType::LackOfPlayingTime, 90) as f32;
        let playing_time_signal =
            if self.can_seek_football_move(now) || self.has_senior_commitment(now) {
                dropped + lack_minutes * 2.0 + (-self.happiness.factors.playing_time * 0.4).max(0.0)
            } else {
                0.0
            };

        let contract_signals =
            self.count_recent(&HappinessEventType::ContractTalksStalled, 120) as f32 * 2.0
                + self.count_recent(&HappinessEventType::RejectedContractOffer, 120) as f32 * 1.5
                + (-self.happiness.factors.salary_satisfaction * 0.4).max(0.0);

        let transfer_signals =
            self.count_recent(&HappinessEventType::TransferBidRejected, 90) as f32 * 2.0
                + self.count_recent(&HappinessEventType::DreamMoveCollapsed, 90) as f32 * 1.5;

        let captaincy_signals =
            self.count_recent(&HappinessEventType::CaptaincyRemoved, 120) as f32 * 3.0
                + self.count_recent(&HappinessEventType::LostStartingPlace, 120) as f32 * 1.5;

        let tactical_signals =
            self.count_recent(&HappinessEventType::UnhappyWithTacticalRole, 120) as f32 * 2.5
                + self.count_recent(&HappinessEventType::RoleMismatch, 120) as f32 * 2.0;

        // Manager-relationship: erosion events plus broken promises plus
        // a heavily negative manager_relationship factor.
        let unfulfilled = self.happiness.arrival.is_some()
            && self.happiness.left_out_since_join >= 3
            && self
                .happiness
                .has_recent_event(&HappinessEventType::PromiseBroken, 45);
        let mgr_signals = if unfulfilled { 2.0 } else { 0.0 }
            + self.count_recent(&HappinessEventType::ManagerTrustEroding, 120) as f32 * 3.0
            + self.count_recent(&HappinessEventType::PromiseBroken, 120) as f32 * 2.5
            + self.count_recent(&HappinessEventType::ManagerCriticism, 60) as f32 * 0.5
            + (-self.happiness.factors.manager_relationship * 0.3).max(0.0);

        let candidates = [
            (PrivateTalkReason::PlayingTime, playing_time_signal),
            (PrivateTalkReason::Contract, contract_signals),
            (PrivateTalkReason::TransferStatus, transfer_signals),
            (PrivateTalkReason::CaptaincyOrStatus, captaincy_signals),
            (PrivateTalkReason::TacticalRole, tactical_signals),
            (PrivateTalkReason::ManagerRelationship, mgr_signals),
        ];

        let (reason, severity_score) = candidates
            .into_iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal))?;
        if severity_score <= 0.0 {
            return None;
        }
        Some(PrivateTalkSignal {
            reason,
            severity_score,
        })
    }

    fn count_recent(&self, event_type: &HappinessEventType, days: u16) -> usize {
        self.happiness
            .recent_events
            .iter()
            .filter(|e| e.event_type == *event_type && e.days_ago <= days)
            .filter(|e| {
                let author = e
                    .context
                    .as_ref()
                    .and_then(|c| c.manager_interaction_context.as_ref())
                    .and_then(|c| c.assurance.as_deref())
                    .and_then(|id| id.speaker);
                author.is_none_or(|id| {
                    self.squad_standing_view
                        .is_some_and(|s| s.head_coach_id == id)
                })
            })
            .count()
    }

    // ───────────────────────────────────────────────────────────
    // ManagerTrustGrowing / ManagerTrustEroding
    // ───────────────────────────────────────────────────────────

    /// Aggregate weekly read of "is the manager-relationship axis
    /// trending up or down?". Fires a single growing/eroding row at most
    /// once per 60d so the feed doesn't repeat last week's bench
    /// story-line. Picks the more specific event over duplicates: if
    /// `TrustedInBigMatch` already landed this week, the growing
    /// counterpart suppresses; same for `BenchedForBigMatch` blocking
    /// the eroding aggregate.
    pub fn maybe_emit_manager_trust_arc(&mut self) {
        let cooldown_days: u16 = 60;
        if self
            .happiness
            .has_recent_event(&HappinessEventType::ManagerTrustGrowing, cooldown_days)
            || self
                .happiness
                .has_recent_event(&HappinessEventType::ManagerTrustEroding, cooldown_days)
        {
            return;
        }
        // Specific big-match events trump the generic aggregate this tick.
        if self
            .happiness
            .has_recent_event(&HappinessEventType::TrustedInBigMatch, 14)
            || self
                .happiness
                .has_recent_event(&HappinessEventType::BenchedForBigMatch, 14)
        {
            return;
        }

        let positive = ManagerTrustLedger::backing(self);
        let negative = ManagerTrustLedger::erosion(self);

        let delta = positive.total() - negative.total();
        // Higher gate than a single-event drop — this is an aggregate
        // mood, not a one-off reaction.
        if delta >= 3.0 {
            self.emit_manager_trust_growing(positive.total(), negative.total(), positive.topic());
        } else if delta <= -3.0 {
            self.emit_manager_trust_eroding(positive.total(), negative.total(), negative.topic());
        }
    }

    fn emit_manager_trust_growing(
        &mut self,
        positive: f32,
        negative: f32,
        topic: ManagerInteractionTopic,
    ) {
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::ManagerTrustGrowing);
        let delta = (positive - negative).clamp(3.0, 12.0);
        let magnitude = base * (delta / 6.0).clamp(0.6, 1.6);
        let ctx_inner = ManagerInteractionEventContext::new(
            topic,
            ManagerInteractionTone::Supportive,
            PlayerAcceptance::Motivated,
        )
        .with_trust(self.happiness.factors.promise_trust);
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::ManagerSupport,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::DressingRoom,
        )
        .with_manager_interaction_context(ctx_inner)
        .with_follow_up(HappinessEventFollowUp::ManagerTrustRising);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::ManagerTrustGrowing,
            magnitude,
            None,
            happiness_ctx,
            60,
        );
    }

    fn emit_manager_trust_eroding(
        &mut self,
        positive: f32,
        negative: f32,
        topic: ManagerInteractionTopic,
    ) {
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::ManagerTrustEroding);
        let delta = (negative - positive).clamp(3.0, 12.0);
        let magnitude = base * (delta / 6.0).clamp(0.6, 1.6);
        let ctx_inner = ManagerInteractionEventContext::new(
            topic,
            ManagerInteractionTone::Stern,
            PlayerAcceptance::Discouraged,
        )
        .with_trust(self.happiness.factors.promise_trust)
        .with_repeated_recently(true);
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::LeadershipDispute,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::DressingRoom,
        )
        .with_manager_interaction_context(ctx_inner)
        .with_follow_up(HappinessEventFollowUp::ManagerInterventionRisk);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::ManagerTrustEroding,
            magnitude,
            None,
            happiness_ctx,
            60,
        );
    }

    // ───────────────────────────────────────────────────────────
    // UnhappyWithTacticalRole
    // ───────────────────────────────────────────────────────────

    /// Fires when the player has been deployed in an unsuitable role
    /// repeatedly. Distinct from `RoleMismatch` (formation has no slot
    /// at all) — this is tactical-usage frustration when the slot
    /// exists but the player isn't suited to how it's being asked of
    /// him. Detection signal comes from the caller (squad selection
    /// layer); this is the visible event wrapper.
    ///
    /// `repeated_mismatch_count` is the number of recent matches the
    /// player was used in a poor-fit role.
    pub fn on_tactical_role_mismatch(
        &mut self,
        repeated_mismatch_count: u8,
        formation_slot: Option<SelectionRole>,
    ) {
        if repeated_mismatch_count < 3 {
            return;
        }
        if self
            .happiness
            .has_recent_event(&HappinessEventType::UnhappyWithTacticalRole, 45)
        {
            return;
        }
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::UnhappyWithTacticalRole);
        let amb_mul = HappinessScaling::ambition_amplifier(self.attributes.ambition);
        let prof_dampen = HappinessScaling::criticism_dampener(self.attributes.professionalism);
        let count_factor = ((repeated_mismatch_count as f32 - 2.0) * 0.15).clamp(0.0, 0.6);
        let magnitude = base * amb_mul * prof_dampen * (1.0 + count_factor);

        let mut role_ctx = RoleStatusEventContext::new(RoleStatusKind::TacticalRoleChanged)
            .with_repeated_omissions(repeated_mismatch_count);
        if let Some(slot) = formation_slot {
            role_ctx = role_ctx.with_formation_slot(slot);
        }
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::TacticalDisagreement,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::MatchDay,
        )
        .with_role_status_context(role_ctx)
        .with_follow_up(HappinessEventFollowUp::ManagerInterventionRisk);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::UnhappyWithTacticalRole,
            magnitude,
            None,
            happiness_ctx,
            45,
        );
    }

    // ───────────────────────────────────────────────────────────
    // ThreatenedByNewSigning
    // ───────────────────────────────────────────────────────────

    /// React to a new signing arriving in this player's positional /
    /// status lane. Cooldown 90d so an aggressive transfer window
    /// doesn't produce a row for every overlap; the caller is expected
    /// to filter to direct competition before calling this. Magnitude
    /// scales by player's existing fragility (already fringe, older,
    /// already lacking minutes).
    pub fn on_new_signing_threat(&mut self, ctx: NewSigningThreatContext) -> RivalThreatResponse {
        self.on_positional_rival_threat(HappinessEventType::ThreatenedByNewSigning, ctx, 90)
    }

    /// React to a loanee coming home with a starter's record — the
    /// homegrown version of a new signing landing in the player's lane.
    /// Same rivalry scaling; longer cooldown because there is only one
    /// of him and the competition builds over a season, not a window.
    pub fn on_returning_rival_threat(
        &mut self,
        ctx: NewSigningThreatContext,
    ) -> RivalThreatResponse {
        self.on_positional_rival_threat(HappinessEventType::ThreatenedByReturningLoanee, ctx, 180)
    }

    /// Shared positional-rivalry reaction behind both threat events.
    /// Returns how the player answered the competition so the caller —
    /// which owns the date — can apply the matching relation drift.
    fn on_positional_rival_threat(
        &mut self,
        event_type: HappinessEventType,
        ctx: NewSigningThreatContext,
        cooldown_days: u16,
    ) -> RivalThreatResponse {
        // The other way to meet your replacement: an aging pro with the
        // professionalism for it doesn't defend the shirt from a kid —
        // he passes it on properly. Same trigger, opposite response,
        // chosen by personality.
        let aging_pro = matches!(ctx.player_age, Some(a) if a >= 29);
        let young_rival = matches!(ctx.rival_age, Some(a) if a <= 23);
        if aging_pro && young_rival && self.attributes.professionalism >= 15.0 {
            let rival_id = ctx.rival_player_id;
            let magnitude = HappinessConfig::default()
                .catalog
                .takes_replacement_under_wing;
            let happiness_ctx = HappinessEventContext::new(
                HappinessEventCause::TrainingPartnership,
                HappinessEventSeverity::from_magnitude(magnitude),
                HappinessEventScope::DressingRoom,
            )
            .with_new_signing_threat_context(ctx);
            self.happiness.add_event_with_partner_context_and_cooldown(
                HappinessEventType::TakesReplacementUnderWing,
                magnitude,
                rival_id,
                happiness_ctx,
                300,
            );
            return RivalThreatResponse::Mentoring;
        }

        let rival_id = ctx.rival_player_id;
        let base = HappinessConfig::default()
            .catalog
            .magnitude(event_type.clone());
        let age_mul = match ctx.player_age {
            Some(a) if a >= 32 => 1.35,
            Some(a) if a >= 28 => 1.15,
            Some(a) if a <= 21 => 0.80,
            _ => 1.0,
        };
        let status_mul = match ctx.player_squad_status.clone() {
            Some(PlayerSquadStatus::KeyPlayer) => 0.80,
            Some(PlayerSquadStatus::FirstTeamRegular) => 0.95,
            Some(PlayerSquadStatus::FirstTeamSquadRotation) => 1.10,
            Some(PlayerSquadStatus::MainBackupPlayer) => 1.25,
            Some(PlayerSquadStatus::HotProspectForTheFuture) => 1.10,
            _ => 1.0,
        };
        let prof_dampen = HappinessScaling::criticism_dampener(self.attributes.professionalism);
        let amb_mul = HappinessScaling::ambition_amplifier(self.attributes.ambition);
        let magnitude = base * age_mul * status_mul * prof_dampen * amb_mul;

        let cause = match ctx.primary_reason {
            NewSigningThreatReason::SamePosition
            | NewSigningThreatReason::HigherAbility
            | NewSigningThreatReason::YoungerAndHighPotential => {
                HappinessEventCause::PositionalRivalry
            }
            NewSigningThreatReason::LargerWageDeal => HappinessEventCause::WageJealousy,
            NewSigningThreatReason::SimilarSquadStatus => HappinessEventCause::ReputationTension,
            NewSigningThreatReason::AlreadyFringe => HappinessEventCause::PoorFormPressure,
        };
        let happiness_ctx = HappinessEventContext::new(
            cause,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::DressingRoom,
        )
        .with_new_signing_threat_context(ctx)
        .with_follow_up(HappinessEventFollowUp::ContractRequestRisk);
        // Per-rival cooldown so two different rivals each surface their
        // own row, while a single rival doesn't refire weekly.
        self.happiness.add_event_with_partner_context_and_cooldown(
            event_type,
            magnitude,
            rival_id,
            happiness_ctx,
            cooldown_days,
        );
        RivalThreatResponse::Threatened
    }

    // ───────────────────────────────────────────────────────────
    // BenchedForBigMatch / TrustedInBigMatch
    // ───────────────────────────────────────────────────────────

    /// Manager picked the player for a major fixture. Stronger for
    /// young / fringe players and for those returning from poor form.
    /// Cooldown 30d so stars don't spam this every big night.
    pub fn on_trusted_in_big_match(&mut self, ctx: BigMatchSelectionContext) {
        debug_assert!(
            matches!(ctx.decision, BigMatchDecision::StartedTrusted),
            "TrustedInBigMatch requires StartedTrusted decision"
        );
        if self
            .happiness
            .has_recent_event(&HappinessEventType::TrustedInBigMatch, 30)
        {
            return;
        }
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::TrustedInBigMatch);
        let importance_mul = (0.7 + ctx.match_importance * 0.6).clamp(0.7, 1.4);
        let young_mul = if ctx.is_young_or_fringe { 1.4 } else { 1.0 };
        let captain_mul = if ctx.was_captain { 1.15 } else { 1.0 };
        let recovery_mul = if !ctx.recent_hot_form { 1.10 } else { 1.0 };
        let magnitude = base * importance_mul * young_mul * captain_mul * recovery_mul;

        let cause = HappinessEventCause::ManagerSupport;
        let mut happiness_ctx = HappinessEventContext::new(
            cause,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::MatchDay,
        )
        .with_big_match_selection_context(ctx)
        .with_follow_up(HappinessEventFollowUp::ManagerTrustRising);
        if self.attributes.pressure >= 15.0 {
            happiness_ctx =
                happiness_ctx.with_evidence(crate::HappinessEventEvidence::HighPressurePersonality);
        }
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::TrustedInBigMatch,
            magnitude,
            None,
            happiness_ctx,
            30,
        );
    }

    /// Manager dropped the player from the expected XI for a major
    /// fixture. Suppressed when the player was injured / suspended /
    /// rested — those go through their own paths.
    pub fn on_benched_for_big_match(&mut self, ctx: BigMatchSelectionContext) {
        debug_assert!(
            matches!(ctx.decision, BigMatchDecision::BenchedUnexpectedly),
            "BenchedForBigMatch requires BenchedUnexpectedly decision"
        );
        if self
            .happiness
            .has_recent_event(&HappinessEventType::BenchedForBigMatch, 30)
        {
            return;
        }
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::BenchedForBigMatch);
        let importance_mul = (0.7 + ctx.match_importance * 0.6).clamp(0.7, 1.5);
        let status_mul = match ctx.squad_status.clone() {
            Some(PlayerSquadStatus::KeyPlayer) => 1.45,
            Some(PlayerSquadStatus::FirstTeamRegular) => 1.25,
            Some(PlayerSquadStatus::FirstTeamSquadRotation) => 0.85,
            _ => 1.0,
        };
        let captain_mul = if ctx.was_captain { 1.20 } else { 1.0 };
        let form_mul = if ctx.recent_hot_form { 1.25 } else { 1.0 };
        let amb_mul = HappinessScaling::ambition_amplifier(self.attributes.ambition);
        let magnitude = base * importance_mul * status_mul * captain_mul * form_mul * amb_mul;

        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::LeadershipDispute,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::MatchDay,
        )
        .with_big_match_selection_context(ctx)
        .with_follow_up(HappinessEventFollowUp::DressingRoomDamageRisk);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::BenchedForBigMatch,
            magnitude,
            None,
            happiness_ctx,
            30,
        );
    }

    // ───────────────────────────────────────────────────────────
    // SubstitutionFrustration
    // ───────────────────────────────────────────────────────────

    /// React to a substitution the player didn't take well. Caller
    /// filters out injury / fatigue / red-card tactical responses
    /// before invoking. Cooldowned 21d.
    pub fn on_substitution_frustration(&mut self, ctx: SubstitutionFrustrationContext) {
        if self
            .happiness
            .has_recent_event(&HappinessEventType::SubstitutionFrustration, 21)
        {
            return;
        }
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::SubstitutionFrustration);
        let kind_mul = match ctx.kind {
            SubstitutionFrustrationKind::RepeatedEarlyHook => 1.20,
            SubstitutionFrustrationKind::HookedWhilePlayingWell => 1.35,
            SubstitutionFrustrationKind::RemovedInBigMatchEarly => 1.50,
            SubstitutionFrustrationKind::TacticalSwapResented => 1.0,
        };
        let early_hooks_mul = 1.0 + (ctx.recent_early_hooks as f32 * 0.10).min(0.40);
        let big_mul = if ctx.is_big_match { 1.20 } else { 1.0 };
        let prof_dampen = HappinessScaling::criticism_dampener(self.attributes.professionalism);
        let temperament_mul = 1.0 + ((20.0 - self.attributes.temperament.min(20.0)) / 20.0) * 0.25;
        let magnitude = base * kind_mul * early_hooks_mul * big_mul * prof_dampen * temperament_mul;

        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::TacticalDisagreement,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::MatchDay,
        )
        .with_substitution_frustration_context(ctx)
        .with_follow_up(HappinessEventFollowUp::ManagerInterventionRisk);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::SubstitutionFrustration,
            magnitude,
            None,
            happiness_ctx,
            21,
        );
    }

    // ───────────────────────────────────────────────────────────
    // InjurySetback
    // ───────────────────────────────────────────────────────────

    /// Fire when the player suffers a setback during recovery (reinjury,
    /// failed fitness test, recurrence concern). Distinct from
    /// `InjuryReturn`. The caller supplies the stage / severity; this
    /// is the visible wrapper. Cooldowned 30d so the same setback
    /// doesn't fire twice in the same week.
    pub fn on_injury_setback(
        &mut self,
        stage: InjuryRecoveryStage,
        recovery_days_total: u16,
        match_readiness: f32,
        recurrence_risk_high: bool,
    ) {
        debug_assert!(
            matches!(
                stage,
                InjuryRecoveryStage::RecoverySetback | InjuryRecoveryStage::InjuryRecurrenceConcern
            ),
            "InjurySetback requires a setback / recurrence stage"
        );
        if self
            .happiness
            .has_recent_event(&HappinessEventType::InjurySetback, 30)
        {
            return;
        }
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::InjurySetback);
        let stage_mul = match stage {
            InjuryRecoveryStage::InjuryRecurrenceConcern => 1.25,
            InjuryRecoveryStage::RecoverySetback => 1.10,
            _ => 1.0,
        };
        let layoff_mul = if recovery_days_total >= 90 {
            1.20
        } else if recovery_days_total >= 28 {
            1.0
        } else {
            0.85
        };
        let prof_dampen = HappinessScaling::criticism_dampener(self.attributes.professionalism);
        let magnitude = base * stage_mul * layoff_mul * prof_dampen;

        let mut injury_ctx =
            InjuryRecoveryEventContext::new(stage, recovery_days_total, match_readiness);
        if recovery_days_total >= 90 {
            injury_ctx = injury_ctx.with_evidence(InjuryRecoveryEvidence::LongTermLayoff);
        } else {
            injury_ctx = injury_ctx.with_evidence(InjuryRecoveryEvidence::ShortTermLayoff);
        }
        if recurrence_risk_high {
            injury_ctx = injury_ctx.with_evidence(InjuryRecoveryEvidence::PriorRecurringIssue);
        }
        if match_readiness < 0.5 {
            injury_ctx = injury_ctx.with_evidence(InjuryRecoveryEvidence::MatchSharpnessLow);
        }
        if self.happiness.is_established_starter {
            injury_ctx = injury_ctx.with_evidence(InjuryRecoveryEvidence::FearLosingPlace);
        }
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::PoorFormPressure,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::Personal,
        )
        .with_injury_context(injury_ctx)
        .with_follow_up(HappinessEventFollowUp::ManagerInterventionRisk);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::InjurySetback,
            magnitude,
            None,
            happiness_ctx,
            30,
        );
    }

    // ───────────────────────────────────────────────────────────
    // ConcernedByClubDirection / EncouragedBySquadInvestment
    // ───────────────────────────────────────────────────────────

    /// Negative aggregate after a transfer window: sales unreplaced,
    /// squad weakened, board ambition concern. Stronger for ambitious
    /// / senior / influential players. Cooldowned 120d.
    pub fn on_club_direction_concern(&mut self, ctx: ClubDirectionContext) {
        debug_assert!(
            matches!(ctx.kind, ClubDirectionKind::Concern),
            "Use ConcernedByClubDirection emit path for the concern kind"
        );
        if self
            .happiness
            .has_recent_event(&HappinessEventType::ConcernedByClubDirection, 120)
        {
            return;
        }
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::ConcernedByClubDirection);
        let amb_mul = HappinessScaling::ambition_amplifier(self.attributes.ambition);
        let influence_signal = if ctx.evidence.contains(&ClubDirectionEvidence::HighInfluence) {
            1.15
        } else {
            1.0
        };
        let prof_dampen = HappinessScaling::criticism_dampener(self.attributes.professionalism);
        let magnitude = base * amb_mul * influence_signal * prof_dampen * ctx.weight;

        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::LeadershipDispute,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::Boardroom,
        )
        .with_club_direction_context(ctx)
        .with_follow_up(HappinessEventFollowUp::ContractRequestRisk);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::ConcernedByClubDirection,
            magnitude,
            None,
            happiness_ctx,
            120,
        );
    }

    // ───────────────────────────────────────────────────────────
    // Substitution-frustration detector
    // ───────────────────────────────────────────────────────────

    /// Real substitution-frustration entry point. The league pipeline
    /// calls this for every player who was substituted off in a
    /// non-friendly via the `Discretionary` pass (critical injury /
    /// youth protection swaps are filtered out by the caller).
    ///
    /// Three flavours are recognised, in dominance order:
    /// * **HookedWhilePlayingWell** — minute ≥ 25 and rating ≥ 7.0.
    /// * **RemovedInBigMatchEarly** — derby / cup-final / continental
    ///   knockout fixture, hooked before minute 75.
    /// * **RepeatedEarlyHook** — three or more early substitutions
    ///   (minute < 70) in the last 30 days; the recent-count drives
    ///   the kind regardless of the current match flavour.
    ///
    /// Returns silently for normal late substitutions (≥ minute 80) or
    /// when the player had a poor rating — those reads as routine
    /// fatigue / tactical-reshuffle calls, not a snub.
    pub fn on_match_substituted_for_frustration(
        &mut self,
        minute_off: u8,
        rating_when_off: f32,
        is_big_match: bool,
    ) {
        if minute_off >= 80 {
            return;
        }
        if rating_when_off < 6.4 {
            return;
        }
        // New-manager review window: in the first weeks after a
        // managerial change every player expects to be tried, hooked,
        // and shuffled — a single early hook under the new man isn't a
        // snub yet. Repeated hooks still qualify below once they
        // accumulate past the window.
        if self
            .happiness
            .has_recent_event(&HappinessEventType::NewManagerBounce, 56)
            && rating_when_off < 7.5
        {
            return;
        }
        let recent_early_hooks = self
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                e.event_type == HappinessEventType::SubstitutionFrustration && e.days_ago <= 30
            })
            .count()
            .min(u8::MAX as usize) as u8;

        let kind = if recent_early_hooks >= 2 && minute_off < 70 {
            SubstitutionFrustrationKind::RepeatedEarlyHook
        } else if is_big_match && minute_off < 75 {
            SubstitutionFrustrationKind::RemovedInBigMatchEarly
        } else if minute_off >= 25 && rating_when_off >= 7.0 {
            SubstitutionFrustrationKind::HookedWhilePlayingWell
        } else {
            // Late routine hook with mediocre rating — no event.
            return;
        };

        let mut ctx = SubstitutionFrustrationContext::new(kind)
            .with_minute(minute_off)
            .with_match_rating(rating_when_off)
            .with_recent_early_hooks(recent_early_hooks)
            .with_big_match(is_big_match);
        // Renderer reads kind first, but a final routing safety pass
        // re-tags the explicit big-match overlap so a "playing well"
        // hook in a final doesn't read as routine.
        if is_big_match && minute_off < 75 && rating_when_off >= 7.0 {
            ctx = ctx.with_match_rating(rating_when_off);
        }
        self.on_substitution_frustration(ctx);
    }

    // ───────────────────────────────────────────────────────────
    // Selection-driven big-match + tactical-role detectors
    // ───────────────────────────────────────────────────────────

    /// Fire `BenchedForBigMatch` when an expected starter was dropped
    /// for a high-importance fixture. Gated to skip rest, returning-
    /// from-injury, suspension, and low-importance rotations — those
    /// are protective / routine calls, not a snub.
    pub fn maybe_emit_big_match_bench(&mut self, ctx: &MatchSelectionContext) {
        if ctx.is_friendly {
            return;
        }
        // New-manager review window: the new man picking his own big-
        // match XI is expected squad-assessment, not a demotion story.
        if self
            .happiness
            .has_recent_event(&HappinessEventType::NewManagerBounce, 56)
        {
            return;
        }
        // Protective scopes / reasons are explicitly NOT a "benched for
        // a big match" story.
        if matches!(
            ctx.scope,
            SelectionDecisionScope::Rested | SelectionDecisionScope::UnavailableButNotInjured
        ) {
            return;
        }
        if matches!(
            ctx.reason,
            SelectionOmissionReason::FitnessProtection
                | SelectionOmissionReason::FatigueManagement
                | SelectionOmissionReason::ReturningFromInjury
                | SelectionOmissionReason::DisciplinarySelection
                | SelectionOmissionReason::NewcomerStillIntegrating
                | SelectionOmissionReason::LowMatchImportanceRotation
        ) {
            return;
        }
        if self.player_attributes.is_injured {
            return;
        }
        // Only an expected starter is "benched" — a fringe rotation
        // player being left out of a final isn't headline news.
        let status = self
            .contract
            .as_ref()
            .map(|c| c.squad_status.clone())
            .unwrap_or(PlayerSquadStatus::FirstTeamRegular);
        let expects_to_start = matches!(
            status,
            PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular
        ) || self.happiness.is_established_starter;
        if !expects_to_start {
            return;
        }
        // Match-importance gate: cup-final / continental-knockout
        // contexts ride at ~1.0; an "important" league weekend (0.8)
        // is NOT a big match — derbies and final rounds clear 0.9+.
        // Set the bar so a routine match-importance value never trips
        // the bench-for-big-match event by accident.
        if ctx.match_importance < 0.90 {
            return;
        }
        // Recent hot form bumps the magnitude — defying form is a
        // bigger blow than dropping a player on a poor stretch.
        let hot_form = self.load.form_rating >= 7.2;
        let big_ctx = BigMatchSelectionContext::new(
            // Without an explicit BigMatchKind from the caller, fall
            // back to the most generic high-stakes label. The renderer
            // distinguishes derby / cup-final via the selection
            // context's role + importance rather than guessing here.
            BigMatchKind::TitleDecider,
            BigMatchDecision::BenchedUnexpectedly,
        )
        .with_squad_status(status)
        .with_hot_form(hot_form)
        .with_match_importance(ctx.match_importance);
        self.on_benched_for_big_match(big_ctx);
    }

    /// Fire `TrustedInBigMatch` when the player starts in a fixture
    /// the engine recognises as "big" (derby / cup final / continental
    /// knockout / late-stage cup). Skips routine league rounds and
    /// substitute appearances — coming off the bench is its own
    /// `SubstituteImpact` event already.
    pub fn maybe_emit_big_match_trust(&mut self, o: &MatchOutcome<'_>) {
        let Some(kind) = o.big_match_kind() else {
            return;
        };
        if !matches!(o.participation, MatchParticipation::Starter) {
            return;
        }
        let status = self
            .contract
            .as_ref()
            .map(|c| c.squad_status.clone())
            .unwrap_or(PlayerSquadStatus::FirstTeamRegular);
        // Fringe / development-tier players feel this more — a 31-year-
        // old key player starting a derby is expected, while a fringe
        // rotation player or a HotProspect getting the nod reads as the
        // manager backing them. We can't cheaply derive age inside this
        // helper without threading `now: NaiveDate` through every
        // `on_match_played` call site; squad status is the proxy.
        let is_young_or_fringe = matches!(
            status,
            PlayerSquadStatus::MainBackupPlayer
                | PlayerSquadStatus::FirstTeamSquadRotation
                | PlayerSquadStatus::HotProspectForTheFuture
                | PlayerSquadStatus::DecentYoungster
        );
        let hot_form = self.load.form_rating >= 7.0;
        let mut big_ctx = BigMatchSelectionContext::new(kind, BigMatchDecision::StartedTrusted)
            .with_squad_status(status)
            .with_young_or_fringe(is_young_or_fringe)
            .with_hot_form(hot_form)
            .with_match_importance(if o.is_continental || o.is_derby {
                1.0
            } else {
                0.85
            });
        if let Some(opp) = o.opponent_team_id {
            big_ctx = big_ctx.with_opponent(opp);
        }
        self.on_trusted_in_big_match(big_ctx);
    }

    /// Aggregator that fires `UnhappyWithTacticalRole` once the recent
    /// drop history shows the player being used / overlooked for
    /// tactical-fit reasons repeatedly. The per-call cooldown lives in
    /// `on_tactical_role_mismatch`; this method counts the recent
    /// signal and triggers on the third occurrence in a 90-day window.
    pub fn maybe_emit_tactical_role_mismatch(&mut self, ctx: &MatchSelectionContext) {
        // Only repeated tactical-flavour omissions count toward this
        // signal. A bench-balance call or fatigue rotation is unrelated.
        let counts = matches!(
            ctx.reason,
            SelectionOmissionReason::TacticalMismatch
                | SelectionOmissionReason::PositionFitIssue
                | SelectionOmissionReason::NoNaturalRoleInFormation
                | SelectionOmissionReason::TeammatePreferredForTacticalBalance
        );
        if !counts {
            return;
        }
        // Count recent tactical-flavour drops in the last 90 days,
        // including this one (it was just pushed).
        let recent = self
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                if e.event_type != HappinessEventType::MatchDropped || e.days_ago > 90 {
                    return false;
                }
                let r = e
                    .context
                    .as_ref()
                    .and_then(|c| c.selection_context.as_ref())
                    .map(|sc| sc.reason);
                matches!(
                    r,
                    Some(SelectionOmissionReason::TacticalMismatch)
                        | Some(SelectionOmissionReason::PositionFitIssue)
                        | Some(SelectionOmissionReason::NoNaturalRoleInFormation)
                        | Some(SelectionOmissionReason::TeammatePreferredForTacticalBalance)
                )
            })
            .count();
        let slot = Some(ctx.role);
        // Reuse the public emit path — it owns the magnitude / cooldown
        // / context wiring. The `>= 3` gate inside that function makes
        // this method's `recent` count load-bearing.
        self.on_tactical_role_mismatch(recent.min(u8::MAX as usize) as u8, slot);
    }

    /// Positive aggregate after a transfer window: meaningful signing,
    /// squad quality up, board invested visibly.
    pub fn on_club_direction_encouragement(&mut self, ctx: ClubDirectionContext) {
        debug_assert!(
            matches!(ctx.kind, ClubDirectionKind::Encouragement),
            "Use EncouragedBySquadInvestment emit path for encouragement kind"
        );
        if self
            .happiness
            .has_recent_event(&HappinessEventType::EncouragedBySquadInvestment, 120)
        {
            return;
        }
        let base = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::EncouragedBySquadInvestment);
        let amb_mul = HappinessScaling::ambition_amplifier(self.attributes.ambition);
        let prior_concern_mul = if self
            .happiness
            .has_recent_event(&HappinessEventType::WantsStrongerSquad, 180)
            || self
                .happiness
                .has_recent_event(&HappinessEventType::ConcernedByClubDirection, 180)
        {
            1.30
        } else {
            1.0
        };
        let magnitude = base * amb_mul * prior_concern_mul * ctx.weight;

        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::ReputationAdmiration,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::Boardroom,
        )
        .with_club_direction_context(ctx)
        .with_follow_up(HappinessEventFollowUp::TrendImproving);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::EncouragedBySquadInvestment,
            magnitude,
            None,
            happiness_ctx,
            120,
        );
    }
}

/// Big-match kind inference helper for callers that don't know which
/// `BigMatchKind` fits. Designed so a single import gets the typical
/// derby / cup / continental knockout / league-decider mapping right.
pub struct BigMatchClassifier;

impl BigMatchClassifier {
    /// Pick the closest `BigMatchKind` for a fixture. `is_cup` /
    /// `is_continental` etc. come from the league pipeline. Returns
    /// `None` when the fixture is not high enough importance to count
    /// as a big match.
    pub fn classify(
        is_derby: bool,
        is_cup_final: bool,
        is_continental_knockout: bool,
        is_cup_semi_or_later: bool,
        is_title_decider: bool,
        is_promotion_decider: bool,
        is_relegation_decider: bool,
    ) -> Option<BigMatchKind> {
        if is_cup_final {
            return Some(BigMatchKind::CupFinal);
        }
        if is_continental_knockout {
            return Some(BigMatchKind::ContinentalKnockout);
        }
        if is_title_decider {
            return Some(BigMatchKind::TitleDecider);
        }
        if is_promotion_decider {
            return Some(BigMatchKind::PromotionDecider);
        }
        if is_relegation_decider {
            return Some(BigMatchKind::RelegationDecider);
        }
        if is_cup_semi_or_later {
            return Some(BigMatchKind::NationalCupSemiOrLater);
        }
        if is_derby {
            return Some(BigMatchKind::Derby);
        }
        None
    }
}

impl Player {
    // ───────────────────────────────────────────────────────────
    // Staff relationship moments
    // ───────────────────────────────────────────────────────────

    /// A member of the coaching staff had a moment with him this week —
    /// a good one, a bust-up, a word that started something.
    ///
    /// The working relationship and the rapport move whoever it was.
    /// Whether it also reaches his events feed does not: only the man
    /// who picks the side changes what he believes about his own
    /// standing, so only the head coach's word is written up as the
    /// manager backing him. Any other coach's good week is a working
    /// relationship warming, which is what it is.
    pub fn on_staff_relationship_moment(
        &mut self,
        staff_id: u32,
        event: RelationshipEvent,
        today: NaiveDate,
    ) {
        let from_the_manager = self
            .squad_standing_view
            .is_some_and(|view| view.head_coach_id != 0 && view.head_coach_id == staff_id);

        match event {
            RelationshipEvent::PositiveInteraction => {
                self.absorb_staff_moment(staff_id, ChangeType::CoachingSuccess, 0.5, today);
                if from_the_manager {
                    let trigger = self.encouragement_trigger(today);
                    self.emit_manager_encouragement(
                        staff_id,
                        trigger,
                        SupportSetting::PrivateTalk,
                        1.5,
                    );
                }
            }
            RelationshipEvent::MentorshipStarted => {
                self.absorb_staff_moment(staff_id, ChangeType::PersonalSupport, 0.8, today);
                if from_the_manager {
                    self.emit_manager_encouragement(
                        staff_id,
                        SupportTrigger::LeadershipMoment,
                        SupportSetting::TrainingGround,
                        2.0,
                    );
                }
            }
            RelationshipEvent::TrustBuilt => {
                self.absorb_staff_moment(staff_id, ChangeType::CoachingSuccess, 0.6, today);
                if from_the_manager {
                    self.emit_coach_tactical_trust(staff_id);
                }
            }
            RelationshipEvent::Conflict => {
                // A relationship in good repair does not produce a
                // flashpoint. Read through the player-side terms the
                // bond's `conflict_risk` is built from.
                if self.bond_absorbs_friction(staff_id) {
                    return;
                }
                self.absorb_staff_moment(staff_id, ChangeType::TacticalDisagreement, -0.3, today);
                if from_the_manager {
                    self.emit_coach_flashpoint(staff_id);
                }
            }
        }
    }

    /// Move the working relationship and the rapport by the same amount
    /// in the same direction, so the two ways a coach reaches a player —
    /// a scheduled talk and a moment on the training pitch — agree about
    /// what a good or bad exchange is worth.
    fn absorb_staff_moment(
        &mut self,
        staff_id: u32,
        change_type: ChangeType,
        amount: f32,
        today: NaiveDate,
    ) {
        let change = if amount >= 0.0 {
            RelationshipChange::positive(change_type, amount)
        } else {
            RelationshipChange::negative(change_type, amount.abs())
        };
        self.relations
            .update_staff_relationship(staff_id, change, today);

        let rapport_amount = (amount.abs() * 4.0).round() as i16;
        if rapport_amount > 0 {
            if amount >= 0.0 {
                self.rapport.on_positive(staff_id, today, rapport_amount);
            } else {
                self.rapport.on_negative(staff_id, today, rapport_amount);
            }
        }
    }

    /// True when the relationship is in good enough repair that a
    /// week's friction does not become an incident.
    ///
    /// Read off the axes the player owns, each against its own neutral
    /// — a warm relation, undamaged authority, rapport on the credit
    /// side and a coach whose promises have held. They are the same
    /// terms `CoachPlayerBond::conflict_risk` weighs; the bond itself
    /// needs the `&Staff` this context cannot hold.
    fn bond_absorbs_friction(&self, staff_id: u32) -> bool {
        let Some(relation) = self.relations.get_staff(staff_id) else {
            return false;
        };
        relation.level > 0.0
            && relation.authority_respect >= StaffRelation::NEUTRAL_AUTHORITY
            && self.rapport.score(staff_id) > 0
            && self.happiness.factors.promise_trust >= 0.0
    }

    /// What the manager had reason to say. Read from the player's own
    /// state so the row names the occasion — an arm round the shoulder
    /// after a bad spell, a word for a boy, a well done for a man in
    /// form — instead of filing another contentless line.
    fn encouragement_trigger(&self, today: NaiveDate) -> SupportTrigger {
        if self
            .happiness
            .has_recent_event(&HappinessEventType::InjuryReturn, 30)
        {
            return SupportTrigger::ReturningFromInjury;
        }
        if self.happiness.morale < 35.0 {
            return SupportTrigger::PoorMorale;
        }
        if self.age(today) <= 20 {
            return SupportTrigger::YoungPlayerConfidence;
        }
        if self.load.minutes_last_30 > 0.0 && self.load.form_rating >= 7.2 {
            return SupportTrigger::HighRating;
        }
        SupportTrigger::Generic
    }

    fn emit_manager_encouragement(
        &mut self,
        staff_id: u32,
        trigger: SupportTrigger,
        setting: SupportSetting,
        magnitude: f32,
    ) {
        let support = SupportEventContext::new(SupportSource::Manager, setting, trigger)
            .with_speaker_staff_id(staff_id);

        let mut ctx = HappinessEventContext::new(
            HappinessEventCause::ManagerSupport,
            HappinessEventSeverity::from_magnitude(magnitude),
            match setting {
                SupportSetting::TrainingGround => HappinessEventScope::TrainingGround,
                SupportSetting::DressingRoom => HappinessEventScope::DressingRoom,
                _ => HappinessEventScope::Personal,
            },
        )
        .with_support_context(support);

        if self.happiness.morale < 35.0 {
            ctx = ctx.with_evidence(HappinessEventEvidence::PoorMoraleBeforeTalk);
        }
        if self.attributes.professionalism >= 15.0 {
            ctx = ctx.with_evidence(HappinessEventEvidence::HighProfessionalism);
        }
        if let Some(relation) = self.relations.get_staff(staff_id) {
            if relation.level >= 50.0 {
                ctx = ctx
                    .with_evidence(HappinessEventEvidence::ManagerTrust)
                    .with_evidence(HappinessEventEvidence::StrongCoachRapport);
            } else if relation.level <= -25.0 {
                ctx = ctx.with_evidence(HappinessEventEvidence::WeakCoachRapport);
            }
        }

        let ctx = ctx.with_follow_up(HappinessEventFollowUp::ManagerTrustRising);
        self.happiness.add_event_with_context(
            HappinessEventType::ManagerEncouragement,
            magnitude,
            None,
            ctx,
        );
    }

    fn emit_coach_tactical_trust(&mut self, staff_id: u32) {
        let mctx = ManagerInteractionEventContext::new(
            ManagerInteractionTopic::Tactical,
            ManagerInteractionTone::Calm,
            PlayerAcceptance::Motivated,
        )
        .with_manager_staff_id(staff_id);
        let ctx = HappinessEventContext::new(
            HappinessEventCause::ManagerSupport,
            HappinessEventSeverity::Minor,
            HappinessEventScope::TrainingGround,
        )
        .with_manager_interaction_context(mctx);
        let magnitude = HappinessConfig::default()
            .catalog
            .magnitude(HappinessEventType::ManagerTacticalInstruction);
        self.happiness.add_event_with_context(
            HappinessEventType::ManagerTacticalInstruction,
            magnitude,
            None,
            ctx,
        );
    }

    fn emit_coach_flashpoint(&mut self, staff_id: u32) {
        let mctx = ManagerInteractionEventContext::new(
            ManagerInteractionTopic::Tactical,
            ManagerInteractionTone::Stern,
            PlayerAcceptance::Resented,
        )
        .with_manager_staff_id(staff_id)
        .with_criticism_reason(ManagerCriticismReason::IgnoredTacticalInstruction);
        let ctx = HappinessEventContext::new(
            HappinessEventCause::TacticalDisagreement,
            HappinessEventSeverity::Moderate,
            HappinessEventScope::TrainingGround,
        )
        .with_manager_interaction_context(mctx)
        .with_follow_up(HappinessEventFollowUp::ManagerInterventionRisk);
        self.happiness.add_event_with_context(
            HappinessEventType::ManagerCriticism,
            -2.0,
            None,
            ctx,
        );
    }
}

#[cfg(test)]
mod manager_trust_ledger_tests {
    //! The trust arc's row has to say what the arc was made of.
    use super::*;

    struct Fixtures;

    impl Fixtures {
        fn ledger(word: f32, promise: f32, selection: f32) -> ManagerTrustLedger {
            ManagerTrustLedger {
                word,
                promise,
                selection,
            }
        }
    }

    /// The reported shape: a man who has only ever been spoken to. The
    /// topic used to be `Performance` whatever carried the arc, so his
    /// feed claimed a discussion of performances he had never given.
    #[test]
    fn words_alone_never_claim_a_performance() {
        let topic = Fixtures::ledger(3.0, 0.0, 0.0).topic();
        assert_eq!(topic, ManagerInteractionTopic::Other);
        assert_ne!(topic, ManagerInteractionTopic::Performance);
    }

    #[test]
    fn the_team_sheet_carries_the_row_when_it_is_the_loudest_evidence() {
        assert_eq!(
            Fixtures::ledger(0.5, 1.5, 3.0).topic(),
            ManagerInteractionTopic::PlayingTime
        );
    }

    #[test]
    fn a_promise_track_record_reads_as_a_follow_up() {
        assert_eq!(
            Fixtures::ledger(0.5, 4.0, 1.0).topic(),
            ManagerInteractionTopic::PromiseFollowUp
        );
    }

    #[test]
    fn the_total_is_every_family_summed() {
        assert_eq!(Fixtures::ledger(1.0, 2.0, 3.0).total(), 6.0);
    }
}

#[cfg(test)]
mod staff_relationship_moment_tests {
    //! Who spoke decides what the player takes from it.
    use super::*;
    use crate::club::player::SquadStandingView;
    use crate::club::player::builder::PlayerBuilder;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills,
    };

    const HEAD_COACH: u32 = 7;
    const FITNESS_COACH: u32 = 9;

    struct Fixtures;

    impl Fixtures {
        fn today() -> NaiveDate {
            NaiveDate::from_ymd_opt(2030, 6, 1).unwrap()
        }

        fn player() -> Player {
            let mut player = PlayerBuilder::new()
                .id(1)
                .full_name(FullName::new("T".into(), "One".into()))
                .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes {
                    adaptability: 12.0,
                    ambition: 12.0,
                    controversy: 5.0,
                    loyalty: 10.0,
                    pressure: 12.0,
                    professionalism: 12.0,
                    sportsmanship: 12.0,
                    temperament: 12.0,
                    consistency: 12.0,
                    important_matches: 12.0,
                    dirtiness: 5.0,
                })
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .build()
                .unwrap();
            player.squad_standing_view = Some(SquadStandingView {
                head_coach_id: HEAD_COACH,
                ..SquadStandingView::default()
            });
            player
        }

        fn feed_rows(player: &Player) -> usize {
            player.happiness.recent_events.len()
        }
    }

    /// The reported class: a staff member who has no say over the team
    /// sheet must not file a row claiming the manager backed him. The
    /// working relationship still moves — that is the point of the pass.
    #[test]
    fn a_fitness_coachs_good_week_is_a_relationship_not_a_headline() {
        let mut player = Fixtures::player();
        player.on_staff_relationship_moment(
            FITNESS_COACH,
            RelationshipEvent::PositiveInteraction,
            Fixtures::today(),
        );

        assert_eq!(Fixtures::feed_rows(&player), 0);
        assert!(player.relations.get_staff(FITNESS_COACH).is_some());
        assert!(player.rapport.score(FITNESS_COACH) > 0);
    }

    /// The man who picks the side is the one whose word counts.
    #[test]
    fn the_head_coachs_good_week_reaches_the_feed() {
        let mut player = Fixtures::player();
        player.on_staff_relationship_moment(
            HEAD_COACH,
            RelationshipEvent::PositiveInteraction,
            Fixtures::today(),
        );

        assert_eq!(Fixtures::feed_rows(&player), 1);
        assert_eq!(
            player.happiness.recent_events[0].event_type,
            HappinessEventType::ManagerEncouragement
        );
        assert!(player.rapport.score(HEAD_COACH) > 0);
    }

    /// The row names the occasion rather than filing another
    /// contentless "encouraged by the manager".
    #[test]
    fn the_word_is_filed_as_whatever_the_manager_had_reason_to_say() {
        let today = Fixtures::today();

        let mut low = Fixtures::player();
        low.happiness.morale = 20.0;
        assert_eq!(low.encouragement_trigger(today), SupportTrigger::PoorMorale);

        let mut in_form = Fixtures::player();
        in_form.load.minutes_last_30 = 270.0;
        in_form.load.form_rating = 7.6;
        assert_eq!(
            in_form.encouragement_trigger(today),
            SupportTrigger::HighRating
        );

        let nothing_in_particular = Fixtures::player();
        assert_eq!(
            nothing_in_particular.encouragement_trigger(today),
            SupportTrigger::Generic
        );
    }

    /// A relationship in good repair absorbs a week's friction instead
    /// of turning it into a dressing-room incident.
    #[test]
    fn a_healthy_relationship_absorbs_friction() {
        let mut player = Fixtures::player();
        let today = Fixtures::today();
        for _ in 0..20 {
            player.on_staff_relationship_moment(
                HEAD_COACH,
                RelationshipEvent::PositiveInteraction,
                today,
            );
        }
        let before = Fixtures::feed_rows(&player);

        player.on_staff_relationship_moment(HEAD_COACH, RelationshipEvent::Conflict, today);

        assert!(player.bond_absorbs_friction(HEAD_COACH));
        assert_eq!(Fixtures::feed_rows(&player), before);
    }
}
