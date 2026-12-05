use super::{CoachProfile, EstimationContext, FootballObserver, PerceptionNoise, RoleAssessment};
use crate::club::mind::organs::memory::{ActorRef, MindClock};
use crate::r#match::squad::selection::TacticalDuty;
use crate::{Person, Player, Staff};
use chrono::NaiveDate;

/// The coach's reported projection from performances he is entitled to see.
pub struct CoachEye;

impl CoachEye {
    /// The coach's working opinion before the role or its development is established.
    /// A remembered view belongs to the coach. On first contact he has only the
    /// player's standing and age, interpreted through his own judging ability.
    pub fn first_impression(
        player: &Player,
        coach: &Staff,
        profile: &CoachProfile,
        current: Option<f32>,
        date: NaiveDate,
    ) -> (f32, f32) {
        let day = MindClock::day(date);
        let memory = coach
            .mind
            .judgement_of(ActorRef::player(player.id))
            .filter(|view| {
                view.last_seen <= day
                    && view.recorded_role.is_none_or(|role| {
                        role.position_group() == player.position().position_group()
                    })
            });
        let uncertainty = |accuracy, salt| {
            PerceptionNoise::raw(coach.id, player.id, salt) * (1.0 - accuracy) * 25.0
        };
        let level = current
            .or_else(|| memory.map(|view| view.level() * 200.0))
            .unwrap_or_else(|| {
                let standing =
                    f32::from(player.player_attributes.effective_reputation(true)) / 10_000.0;
                (40.0 + 145.0 * standing + uncertainty(profile.judging_accuracy, 0))
                    .clamp(1.0, 200.0)
            });
        if let Some(view) =
            memory.filter(|view| view.recorded_role.is_none() || view.trend_points.is_some())
        {
            return (level, (view.ceiling() * 200.0).max(level));
        }
        let years = f32::from(24_u8.saturating_sub(player.age(date)).min(10));
        let growth = years * (2.0 + 2.0 * profile.youth_preference)
            + uncertainty(profile.potential_accuracy, 3);
        (level, (level + growth.max(0.0)).min(200.0))
    }

    pub fn read(
        player: &Player,
        staff: &Staff,
        context: &EstimationContext,
        date: NaiveDate,
    ) -> u8 {
        Self::read_with_profile(player, &CoachProfile::from_staff(staff), context, date)
    }

    pub fn read_with_profile(
        player: &Player,
        profile: &CoachProfile,
        _context: &EstimationContext,
        date: NaiveDate,
    ) -> u8 {
        let observer = FootballObserver::Staff {
            profile,
            club: None,
            team: None,
        };
        Self::projection(player, observer, date)
    }

    pub fn consensus(player: &Player, date: NaiveDate) -> u8 {
        Self::projection(player, FootballObserver::Public, date)
    }

    fn projection(player: &Player, observer: FootballObserver<'_>, date: NaiveDate) -> u8 {
        let read = RoleAssessment::read(
            player,
            player.position(),
            TacticalDuty::Support,
            observer,
            date,
        );
        read.projection().map_or(0, |p| {
            p.level
                .max(read.for_shirt().map_or(0.0, |r| r.level))
                .round() as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::statistics::TestDisplay;
    use crate::transfers::tests::kit::{TestDate, TestPlayer};

    #[test]
    fn stars_need_recorded_development_and_are_independent_of_hidden_abilities() {
        let date = TestDate::on(2026, 9, 1);
        let mut player = TestPlayer::new(47).on(date).build();
        assert_eq!(CoachEye::consensus(&player, date), 0);
        TestDisplay::at_level(&mut player, date - chrono::Duration::days(155), 90);
        TestDisplay::at_level(&mut player, date, 112);
        let known = CoachEye::consensus(&player, date);
        assert!(known >= 100);
        player.player_attributes.potential_ability = 1;
        player.player_attributes.current_ability = 199;
        player.skills = crate::PlayerSkills::flat_for_ability(197);
        assert_eq!(CoachEye::consensus(&player, date), known);
    }
}
