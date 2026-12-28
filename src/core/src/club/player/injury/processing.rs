use crate::HappinessEventType;
use crate::club::player::condition::InjuryRiskInputs;
use crate::club::player::injury::{BodyPart, InjuryType};
use crate::club::player::mind::{ActorRef, EpisodeKind};
use crate::club::player::player::Player;
use crate::club::{PlayerResult, PlayerStatusType};
use crate::utils::DateUtils;
use crate::utils::random::engine::RandomEngine;
use crate::{
    HappinessEventCause, HappinessEventContext, HappinessEventScope, HappinessEventSeverity,
    InjuryRecoveryEventContext, InjuryRecoveryEvidence, InjuryRecoveryStage,
};
use chrono::NaiveDate;

/// Additional factor tracking recovery acceleration.
/// Stored transiently — the number of extra days healed this tick.
pub(crate) struct MedicalStaffQuality {
    /// 0.0-1.0 physiotherapy quality (best staff member's attribute / 20)
    pub physio: f32,
    /// 0.0-1.0 sports science quality (best staff member's attribute / 20)
    pub sports_science: f32,
}

impl MedicalStaffQuality {
    /// Extra days healed this tick on top of the normal one-day decrement.
    /// Elite physio (1.0) occasionally heals an extra day; mediocre (0.35)
    /// basically never does.
    fn bonus_day(&self) -> bool {
        // Physio 0.35 → 0% chance, 1.0 → 30% chance — smoothly interpolated
        let chance = (self.physio - 0.3).max(0.0) * 0.45;
        RandomEngine::gen_f32() < chance
    }

    /// Multiplier on spontaneous injury risk.
    /// Elite sports science halves it; mediocre leaves it alone.
    fn risk_multiplier(&self) -> f32 {
        // 0.35 → 1.0, 0.5 → ~0.95, 0.8 → ~0.7, 1.0 → ~0.5
        let bonus = (self.sports_science - 0.35).max(0.0);
        (1.0 - bonus * 0.77).clamp(0.45, 1.05)
    }

    /// Multiplier on setback / re-injury risk during recovery phase.
    /// Sports science matters more here than on the base risk.
    fn setback_multiplier(&self) -> f32 {
        let ss_bonus = (self.sports_science - 0.35).max(0.0);
        let physio_bonus = (self.physio - 0.35).max(0.0);
        (1.0 - ss_bonus * 0.6 - physio_bonus * 0.3).clamp(0.2, 1.05)
    }
}

impl Player {
    /// Notice an injury he has not filed yet, and decide whether it is
    /// the kind of thing a career remembers.
    ///
    /// Two bars, both read off the rolled duration rather than the
    /// injury's name: three months out is a season gone and reads as
    /// career-threatening; three weeks is a serious injury; a knock is
    /// not a memory at all and would only evict one from a 32-slot
    /// store. The counter advances either way, so a torn hamstring is
    /// never filed twice and a bruise is never filed at all.
    fn remember_new_injury(&mut self, now: NaiveDate, club_id: Option<u32>) {
        let count = self.player_attributes.injury_count;
        if count <= self.mind.competitive.injuries_seen {
            return;
        }
        self.mind.competitive.injuries_seen = count;

        let days = self.player_attributes.injury_days_remaining
            + self.player_attributes.recovery_days_remaining;
        let kind = if days >= 90 {
            EpisodeKind::CareerThreateningInjury
        } else if days >= 21 {
            EpisodeKind::SeriousInjury
        } else {
            return;
        };
        let ctx = self.mind_context(now, club_id);
        self.mind.remember(kind, ActorRef::NONE, &ctx);
    }

    pub(crate) fn process_injury(
        &mut self,
        result: &mut PlayerResult,
        now: NaiveDate,
        medical: &MedicalStaffQuality,
        club_id: Option<u32>,
    ) {
        // A serious injury is one of the handful of things that changes what
        // a footballer wants. It is noticed here rather than at the dozen
        // sites that can cause one, by watching the counter `set_injury`
        // already increments — so there is one severity model rather than
        // two that can disagree.
        self.remember_new_injury(now, club_id);
        if self.load.medical_day >= Some(now) || self.load.last_match_date >= Some(now) {
            return;
        }
        self.load.medical_day = Some(now);

        if self.player_attributes.is_injured {
            self.advance_injury(result, now, medical, club_id);
        } else if self.player_attributes.is_in_recovery() {
            self.advance_injury_recovery(result, now, medical);
        } else {
            self.roll_spontaneous_injury(result, now, medical);
        }
    }

    /// Phase 1: injured — decrement injury days and cross into recovery when
    /// the countdown reaches zero.
    fn advance_injury(
        &mut self,
        result: &mut PlayerResult,
        now: NaiveDate,
        medical: &MedicalStaffQuality,
        club_id: Option<u32>,
    ) {
        let transitioned = self.player_attributes.recover_injury_day();
        // Elite physio occasionally heals an extra day.
        if !transitioned && medical.bonus_day() && self.player_attributes.is_injured {
            let _ = self.player_attributes.recover_injury_day();
        }

        if self.player_attributes.injury_days_remaining == 0 && !self.player_attributes.is_injured {
            self.on_injury_recovery_start(result, now, club_id);
        }
    }

    fn on_injury_recovery_start(
        &mut self,
        result: &mut PlayerResult,
        now: NaiveDate,
        club_id: Option<u32>,
    ) {
        // Injury countdown hit 0 → transition to recovery phase.
        self.statuses.remove(PlayerStatusType::Inj);
        self.statuses.add(now, PlayerStatusType::Lmp);
        result.injury_recovered = true;

        // Match readiness takes a hit on return — even a small injury blunts
        // sharpness. Long-term layoffs lose more.
        let recovery_left = self.player_attributes.recovery_days_remaining as f32;
        if recovery_left >= 14.0
            && let Some(job) = self.happiness.arrival.as_deref_mut()
        {
            job.protect_return(club_id, now);
        }
        let readiness_drop = (recovery_left / 30.0 * 8.0).clamp(2.0, 12.0);
        self.skills.physical.match_readiness =
            (self.skills.physical.match_readiness - readiness_drop).max(0.0);

        // Morale event: being cleared to play lifts morale, more so after a
        // long absence. Recovery days remaining is our proxy for the severity
        // of what they just went through.
        let magnitude = if recovery_left >= 30.0 {
            8.0 // long-term injury — big lift, been in rehab for weeks
        } else if recovery_left >= 14.0 {
            5.0
        } else if recovery_left >= 7.0 {
            3.0
        } else {
            1.5
        };
        let stage = if recovery_left >= 14.0 {
            InjuryRecoveryStage::ProtectedByMedicalStaff
        } else {
            InjuryRecoveryStage::ReturnedToFullTraining
        };
        let mut ictx = InjuryRecoveryEventContext::new(
            stage,
            recovery_left as u16,
            self.skills.physical.match_readiness,
        );
        if recovery_left >= 30.0 {
            ictx = ictx.with_evidence(InjuryRecoveryEvidence::LongTermLayoff);
        } else {
            ictx = ictx.with_evidence(InjuryRecoveryEvidence::ShortTermLayoff);
        }
        if self.skills.physical.match_readiness < 12.0 {
            ictx = ictx.with_evidence(InjuryRecoveryEvidence::MatchSharpnessLow);
        }
        if self.attributes.professionalism >= 15.0 {
            ictx = ictx.with_evidence(InjuryRecoveryEvidence::HighProfessionalism);
        }
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::Other,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::Personal,
        )
        .with_injury_context(ictx);
        self.happiness.add_event_with_context(
            HappinessEventType::InjuryReturn,
            magnitude,
            None,
            happiness_ctx,
        );
        // Coming back from a long lay-off is its own event in a career,
        // distinct from the injury that caused it. Short absences are not — a
        // fortnight out and back is a fortnight nobody remembers.
        if recovery_left >= 14.0 {
            let ctx = self.mind_context(now, club_id);
            self.mind
                .remember(EpisodeKind::ReturnedFromLongInjury, ActorRef::NONE, &ctx);
        }
    }

    /// Phase 2: recovery — post-injury low match fitness phase. Setback risk
    /// now uses the unified recipe so workload spikes during rehab actually
    /// leak into recurrence chance.
    fn advance_injury_recovery(
        &mut self,
        result: &mut PlayerResult,
        now: NaiveDate,
        medical: &MedicalStaffQuality,
    ) {
        let setback_chance = self.compute_injury_risk(InjuryRiskInputs {
            base_rate: 0.001,
            intensity: 0.5,
            in_recovery: true,
            medical_multiplier: medical.setback_multiplier(),
            now,
        });
        if RandomEngine::gen_f32() < setback_chance
            && let Some(body_part) = BodyPart::from_u8(self.player_attributes.last_injury_body_part)
        {
            let injury = Self::injury_for_body_part(body_part);
            let age = DateUtils::age(self.birth_date, now);
            self.player_attributes.set_injury(injury, age);
            let new_recovery_days = self.player_attributes.recovery_days_remaining;
            self.statuses.remove(PlayerStatusType::Lmp);
            self.statuses.add(now, PlayerStatusType::Inj);
            result.injury_occurred = Some(injury);
            // Reinjury during recovery — fire the dedicated `InjurySetback`
            // event. We treat it as `RecurrenceConcern` because the same body
            // part broke down twice, the player and the staff have a real
            // recurring-injury story now.
            self.on_injury_setback(
                InjuryRecoveryStage::InjuryRecurrenceConcern,
                new_recovery_days,
                self.skills.physical.match_readiness,
                true,
            );
            return;
        }

        let fully_fit = self.player_attributes.recover_recovery_day();
        // Elite physio can shave extra days off the recovery phase too.
        if !fully_fit && medical.bonus_day() {
            let _ = self.player_attributes.recover_recovery_day();
        }
        if fully_fit || self.player_attributes.recovery_days_remaining == 0 {
            // Fully recovered — remove low match fitness status.
            self.statuses.remove(PlayerStatusType::Lmp);
            self.player_attributes.last_injury_body_part = 0;
        }
    }

    /// Phase 3: healthy — daily spontaneous injury risk through the unified
    /// recipe. Base 0.0001 / day; the recipe applies age, condition, NF,
    /// jadedness, workload spike, congestion, proneness and medical
    /// multipliers consistently with the match/training paths.
    fn roll_spontaneous_injury(
        &mut self,
        result: &mut PlayerResult,
        now: NaiveDate,
        medical: &MedicalStaffQuality,
    ) {
        let injury_proneness = self.player_attributes.injury_proneness;
        let injury_chance = self.compute_injury_risk(InjuryRiskInputs {
            base_rate: 0.0001,
            intensity: 0.6,
            in_recovery: false,
            medical_multiplier: medical.risk_multiplier(),
            now,
        });

        if RandomEngine::gen_f32() < injury_chance {
            let age = DateUtils::age(self.birth_date, now);
            let injury = InjuryType::random_spontaneous_injury(age, injury_proneness);
            self.player_attributes.set_injury(injury, age);
            self.statuses.add(now, PlayerStatusType::Inj);
            result.injury_occurred = Some(injury);
        }
    }

    /// Get a typical injury for a given body part (used for setback re-injuries)
    fn injury_for_body_part(body_part: BodyPart) -> InjuryType {
        match body_part {
            BodyPart::Hamstring => InjuryType::HamstringStrain,
            BodyPart::Knee => InjuryType::MinorKnock,
            BodyPart::Ankle => InjuryType::AnkleSprain,
            BodyPart::Calf => InjuryType::CalfStrain,
            BodyPart::Groin => InjuryType::GroinStrain,
            BodyPart::Shoulder => InjuryType::ShoulderDislocation,
            BodyPart::Foot => InjuryType::StressFracture,
            BodyPart::Back => InjuryType::BackSpasm,
            BodyPart::Hip => InjuryType::HipFlexorStrain,
            BodyPart::Head => InjuryType::MinorConcussion,
            BodyPart::Quad => InjuryType::QuadStrain,
            BodyPart::Shin => InjuryType::Bruise,
        }
    }
}
