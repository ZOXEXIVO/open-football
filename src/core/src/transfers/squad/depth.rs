use crate::club::staff::perception::SeniorRole;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::TransferRequestStatus;
use crate::{Club, Person, PlayerPositionType};
use chrono::NaiveDate;

/// A dated view of the cover behind a particular player's job. A spare
/// starter already needed elsewhere is unavailable for simultaneous work.
#[derive(Debug, Clone)]
pub struct RoleDepth {
    pub first_choice: u32,
    pub shirt: PlayerPositionType,
    pub duty: TacticalDuty,
    pub rotation: Vec<u32>,
    pub emergency: Vec<u32>,
    pub development: Vec<u32>,
    pub successor: Option<u32>,
    pub external: Option<u32>,
}

impl RoleDepth {
    pub fn read(
        club: &Club,
        first_choice: u32,
        shirt: PlayerPositionType,
        level: u8,
        reserved: &[u32],
        date: NaiveDate,
    ) -> Option<Self> {
        let main = club.teams.main()?;
        let duty = TacticalDuty::for_shirt(shirt, main.tactics.as_ref());
        let external = club
            .transfer_plan
            .transfer_requests
            .iter()
            .filter(|r| {
                r.position == shirt
                    && r.duty == duty
                    && r.youth_team().is_none()
                    && r.incumbent.is_none_or(|i| i.player_id == first_choice)
                    && !matches!(
                        r.status,
                        TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
                    )
            })
            .find_map(|r| r.named_target);
        let mut depth = Self {
            first_choice,
            shirt,
            duty,
            external,
            rotation: Vec::new(),
            emergency: Vec::new(),
            development: Vec::new(),
            successor: None,
        };
        let plan = &main.staffs.head_coach().squad_plan;
        for player in main.players.iter() {
            if player.id == first_choice
                || player.move_is_agreed()
                || player.player_attributes.is_injured
                || reserved.contains(&player.id)
                || plan
                    .entry(player.id)
                    .is_some_and(|p| p.place == 0 && p.shirt != Some(shirt))
            {
                continue;
            }
            let grade = SeniorRole::for_vacancy(player, shirt, main, date);
            if grade.is_none() && player.position() != shirt {
                continue;
            }
            if grade.is_some_and(|g| g.saturating_add(12) >= level) {
                depth.rotation.push(player.id);
                if player
                    .plan()
                    .is_some_and(|p| p.intention.counterpart == Some(first_choice))
                    && !player.is_on_loan()
                    && grade.is_some_and(|g| g.saturating_add(8) >= level)
                {
                    depth.successor = Some(player.id);
                }
            } else if player.age(date) <= 21 {
                depth.development.push(player.id);
            } else {
                depth.emergency.push(player.id);
            }
        }
        Some(depth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType::{DefenderLeft, DefenderRight};
    use crate::club::player::statistics::TestDisplay;
    use crate::transfers::tests::kit::{TestClub, TestDate, TestPlayer};
    use chrono::Duration;

    #[test]
    fn only_a_proven_alternative_can_rotate_for_an_injured_left_back() {
        let day = TestDate::today();
        let left = |id, level, age| {
            TestPlayer::new(id)
                .position(DefenderLeft)
                .age(age)
                .ability(level)
                .proven()
                .build()
        };
        let mut first = left(1, 135, 31);
        first.player_attributes.is_injured = true;
        let mut right = TestPlayer::new(4)
            .position(DefenderRight)
            .age(26)
            .ability(145)
            .proven()
            .build();
        let build = |first, right| {
            TestClub::new(10)
                .players(vec![first, left(2, 81, 27), left(3, 78, 18), right])
                .build()
        };
        let squad = build(first.clone(), right.clone());
        let depth = RoleDepth::read(&squad, 1, DefenderLeft, 135, &[], day).unwrap();
        assert_eq!(depth.emergency, vec![2]);
        assert_eq!(depth.development, vec![3]);
        assert_eq!(depth.successor, None);
        assert!(depth.rotation.is_empty());
        for days in 1..=4 {
            TestDisplay::record(&mut right, day - Duration::days(days), DefenderLeft, 9.0);
        }
        let squad = build(first, right);
        assert_eq!(
            RoleDepth::read(&squad, 1, DefenderLeft, 115, &[], day)
                .unwrap()
                .rotation,
            vec![4]
        );
        assert!(
            RoleDepth::read(&squad, 1, DefenderLeft, 115, &[4], day)
                .unwrap()
                .rotation
                .is_empty()
        );
    }
}
