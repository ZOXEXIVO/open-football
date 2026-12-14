use super::{AbilityEstimator, CoachProfile, FootballObserver, RoleAssessment};
use crate::{Player, Staff};
use chrono::NaiveDate;

/// Projection from dated changes in demonstrated performance. A zero value
/// marks a missing estimate for consumers using the legacy integer scale.
#[derive(Debug, Clone, Copy)]
pub struct PotentialEstimate {
    /// Believed ceiling on the 1..200 ability scale. Always ≥ visible
    /// current ability — a real coach won't tag a player as "lower
    /// ceiling than they already are."
    pub estimated_potential: u8,
    /// 0..1, higher = staff trusts the estimate.
    pub confidence: f32,
    /// Half-width of the "could be wrong by this much" band, on the
    /// 1..200 scale. Wider for poor judges and unfamiliar players.
    pub uncertainty: u8,
    /// `estimated_potential - visible_ability`. Positive = room to grow,
    /// 0 = at perceived ceiling, negative cannot occur (clamped).
    pub upside_gap: i16,
    /// Conservative "would actually bet on" projection. Optimistic
    /// `estimated_potential` reduced by an uncertainty/confidence
    /// penalty plus extra youth conservatism — UI star bands use this
    /// so a wide-band guess on a 16yo doesn't read as "future world
    /// class." Floored at visible ability.
    pub credible_potential: u8,
}

impl PotentialEstimate {
    /// Error band for a staff reading, narrowed by confidence in the evidence.
    pub(crate) fn assessment_margin(uncertainty: u8, confidence: f32) -> f32 {
        f32::from(uncertainty) * (1.15 - confidence).clamp(0.25, 1.15)
    }
}

/// Inputs the estimator needs that aren't on the `Player` itself.
#[derive(Debug, Clone, Copy)]
pub struct EstimationContext {
    /// How many times this staff member has watched the player. More
    /// observations = tighter error band. 0 means a cold first read.
    pub observation_count: u8,
    /// True if the player is on the staff's main team. False for
    /// reserves / youth — visibility is lower unless the staff has
    /// strong working_with_youngsters / youth_preference.
    pub is_main_team: bool,
    /// Optional hash salt: rotate to vary noise without changing seed.
    pub salt: u32,
}

impl Default for EstimationContext {
    fn default() -> Self {
        EstimationContext {
            observation_count: 0,
            is_main_team: true,
            salt: 0xC1B5_3E11,
        }
    }
}

pub struct PotentialEstimator;

impl PotentialEstimator {
    pub fn estimate_from_profile(
        player: &Player,
        profile: &CoachProfile,
        context: &EstimationContext,
        date: NaiveDate,
    ) -> PotentialEstimate {
        let profile = profile.clone().with_exposure(context.observation_count);
        Self::estimate(
            AbilityEstimator::on(player, date)
                .observed_by(FootballObserver::External(&profile), player.id),
        )
    }

    pub fn estimate_for_staff(
        player: &Player,
        staff: &Staff,
        context: &EstimationContext,
        date: NaiveDate,
    ) -> PotentialEstimate {
        Self::estimate_from_profile(player, &CoachProfile::from_staff(staff), context, date)
    }

    pub fn visible_ability(player: &Player) -> u8 {
        AbilityEstimator::observable_level(player)
    }

    pub fn observable_ceiling(player: &Player, date: NaiveDate) -> u8 {
        Self::estimate(AbilityEstimator::on(player, date)).estimated_potential
    }

    pub fn believed_growth(player: &Player, date: NaiveDate) -> f32 {
        (AbilityEstimator::on(player, date).supported_growth() / 25.0).clamp(0.0, 1.0)
    }

    pub(crate) fn recent_growth(player: &Player, date: NaiveDate) -> f32 {
        AbilityEstimator::on(player, date)
            .trend
            .map_or(0.0, |r| r.level * r.confidence)
    }

    pub fn estimate(read: RoleAssessment) -> PotentialEstimate {
        let current = read.for_shirt().map_or(0, |r| r.level.round() as u8);
        let prediction = read.projection();
        let confidence = prediction.map_or(0.0, |r| r.confidence);
        let uncertainty = (5.0 + 45.0 * (1.0 - confidence)).round() as u8;
        let estimated_potential = prediction.map_or(0, |r| (r.level.round() as u8).max(current));
        let credible_potential = prediction.map_or(0, |_| {
            estimated_potential
                .saturating_sub(
                    PotentialEstimate::assessment_margin(uncertainty, confidence).round() as u8,
                )
                .max(current)
        });
        PotentialEstimate {
            estimated_potential,
            confidence,
            uncertainty,
            upside_gap: i16::from(estimated_potential.saturating_sub(current)),
            credible_potential,
        }
    }
}
