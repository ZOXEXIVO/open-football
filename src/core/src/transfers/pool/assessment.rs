//! An open training session can give a club a first look at a player with
//! no recorded matches. It never becomes a match, a ceiling or a public rating.

use crate::club::player::training::PlayerTraining;
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::club::staff::perception::{FootballObserver, RoleAssessment};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::RecruitmentHorizon;
use crate::{Player, TrainingType};
use chrono::NaiveDate;

pub(crate) struct PoolAssessment;

impl PoolAssessment {
    pub(crate) fn read(player: &Player, date: NaiveDate) -> ArrivalCandidate {
        let mut candidate = ArrivalCandidate::observed(player, date);
        if candidate.level != 0
            || player.player_attributes.is_injured
            || player.positions.primary().is_none()
        {
            return candidate;
        }
        let Some(spell) = player.free_agent_state() else {
            return candidate;
        };
        // Allow time to arrange a session after release. Clubs can act on
        // existing match reports immediately. All buyers see the same date.
        let session_day = 3 + i64::from(player.id % 12);
        if (date - spell.free_since).num_days() < session_day {
            return candidate;
        }
        let duty = TacticalDuty::for_shirt(candidate.position, None);
        let drill = match duty {
            _ if candidate.position.is_goalkeeper() => TrainingType::GoalkeeperTraining,
            TacticalDuty::Defend => TrainingType::Defending,
            TacticalDuty::Support => TrainingType::Passing,
            TacticalDuty::Attack => TrainingType::Shooting,
        };
        let execution = PlayerTraining::drill_execution(player, &drill);
        if let Some(reading) = RoleAssessment::drill(
            execution,
            player.id,
            candidate.position,
            duty,
            FootballObserver::Public,
        ) {
            // A single drill is weak evidence. Price its uncertainty in the
            // same way as other immediate recruitment, without projecting growth.
            candidate.level = RecruitmentHorizon::Immediate
                .score(Some(reading), None)
                .round() as u8;
        }
        candidate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::statistics::RecruitmentExperience;
    use crate::club::staff::perception::{AbilityEstimator, PotentialEstimator};
    use crate::transfers::tests::kit::TestPlayer;
    use crate::utils::random::engine::RandomEngine;
    use chrono::Duration;

    #[test]
    fn a_single_session_carries_the_usual_uncertainty_about_readiness() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        for (id, day) in [(72, 3), (83, 14)] {
            let mut player = TestPlayer::new(id)
                .ability(108)
                .skills_match_ability()
                .build();
            player.ensure_free_agent_state(start, 4500);
            let session = start + Duration::days(day);
            let before = PoolAssessment::read(&player, session.pred_opt().unwrap());
            assert_eq!(before.level, 0);
            let raw = RoleAssessment::drill(
                PlayerTraining::drill_execution(&player, &TrainingType::Shooting),
                id,
                before.position,
                TacticalDuty::Attack,
                FootballObserver::Public,
            )
            .unwrap();
            let assessed = PoolAssessment::read(&player, session);
            assert!(assessed.level > 0 && assessed.level < raw.level.round() as u8);
            assert_eq!(assessed.level, PoolAssessment::read(&player, session).level);
        }
    }

    #[test]
    fn one_drill_is_not_a_match_or_a_projection() {
        let _random = RandomEngine::hold_seed_for_test(17);
        let first = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let today = first + Duration::days(14);
        let mut p = TestPlayer::new(73)
            .ability(108)
            .skills_match_ability()
            .build();
        p.ensure_free_agent_state(first, 4500);
        let expected = RandomEngine::with_country_stream(42, RandomEngine::gen_f32);
        let draw = RandomEngine::with_country_stream(42, || {
            assert_eq!(PoolAssessment::read(&p, first).level, 0);
            let assessment = PoolAssessment::read(&p, today);
            assert!(assessment.level > 0);
            p.player_attributes.current_ability = 1;
            p.player_attributes.potential_ability = 199;
            assert_eq!(PoolAssessment::read(&p, today).level, assessment.level);
            assert_eq!(AbilityEstimator::level_on(&p, today), 0);
            assert_eq!(PotentialEstimator::observable_ceiling(&p, today), 0);
            assert_eq!(RecruitmentExperience::read(&p, today).appearances(), 0);
            p.player_attributes.is_injured = true;
            assert_eq!(PoolAssessment::read(&p, today).level, 0);
            RandomEngine::gen_f32()
        });
        assert_eq!(draw, expected);
    }

    #[test]
    fn demonstrated_football_takes_precedence() {
        let today = NaiveDate::from_ymd_opt(2028, 8, 1).unwrap();
        let mut p = TestPlayer::new(72).ability(137).proven().build();
        p.ensure_free_agent_state(today - Duration::days(70), 4500);
        let public = AbilityEstimator::level_on(&p, today);
        assert!(public > 0);
        assert_eq!(PoolAssessment::read(&p, today).level, public);
    }
}
