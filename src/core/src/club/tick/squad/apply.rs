//! Applies typed squad actions in a declared order.
//!
//! The order is data: registration, then a permanent move, a listing, a loan
//! staging, a release, and finally a matchday side. Applying the same set to
//! unchanged state is a no-op.

use chrono::NaiveDate;

use crate::Club;
use crate::PlayerStatusType;
use crate::club::team::squad::SquadManager;
use crate::shared::CurrencyValue;

use super::action::{SquadAction, SquadActionKind};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ApplyReport {
    pub applied: usize,
    pub skipped: usize,
}

pub struct SquadApply;

impl SquadApply {
    pub const ORDER: [SquadActionKind; 6] = [
        SquadActionKind::RegisterContract,
        SquadActionKind::Move,
        SquadActionKind::List,
        SquadActionKind::StageLoan,
        SquadActionKind::Release,
        SquadActionKind::AssignSide,
    ];

    pub fn apply(club: &mut Club, actions: &[SquadAction]) -> ApplyReport {
        let mut report = ApplyReport::default();
        for kind in Self::ORDER {
            for action in actions.iter().filter(|action| action.kind() == kind) {
                if Self::apply_one(club, action) {
                    report.applied += 1;
                } else {
                    report.skipped += 1;
                }
            }
        }
        report
    }

    fn apply_one(club: &mut Club, action: &SquadAction) -> bool {
        match action {
            SquadAction::RegisterContract { .. } => {
                // Registration is owned by the contract pipeline; the action
                // exists so a manager decision can be staged without mutating
                // the contract itself.
                false
            }
            SquadAction::Move {
                player_id,
                from_team_id,
                to_team_id,
                date,
                ..
            } => Self::apply_move(club, *player_id, *from_team_id, *to_team_id, *date),
            SquadAction::List {
                player_id,
                team_id,
                reason,
                value,
                date,
            } => Self::apply_list(club, *player_id, *team_id, reason, value.clone(), *date),
            SquadAction::StageLoan {
                player_id, date, ..
            } => Self::apply_status(club, *player_id, PlayerStatusType::Loa, *date),
            SquadAction::Release {
                player_id, date, ..
            } => Self::apply_status(club, *player_id, PlayerStatusType::Frt, *date),
            SquadAction::AssignSide {
                player_id,
                team_id,
                day,
            } => Self::apply_side(club, *player_id, *team_id, *day),
        }
    }

    fn apply_move(
        club: &mut Club,
        player_id: u32,
        from_team_id: u32,
        to_team_id: u32,
        date: NaiveDate,
    ) -> bool {
        if club
            .teams
            .find(to_team_id)
            .is_some_and(|team| team.players.contains(player_id))
        {
            return false;
        }
        let Some(from_idx) = club
            .teams
            .teams
            .iter()
            .position(|team| team.id == from_team_id)
        else {
            return false;
        };
        let Some(to_idx) = club
            .teams
            .teams
            .iter()
            .position(|team| team.id == to_team_id)
        else {
            return false;
        };
        if !club.teams.teams[from_idx].players.contains(player_id) {
            return false;
        }
        SquadManager::execute_moves(&mut club.teams.teams, from_idx, to_idx, &[player_id], date);
        true
    }

    fn apply_list(
        club: &mut Club,
        player_id: u32,
        team_id: u32,
        reason: &str,
        value: CurrencyValue,
        date: NaiveDate,
    ) -> bool {
        let Some(approval) = club.transfer_plan.public_sales.get(&player_id) else {
            return false;
        };
        if approval.reason() != reason || approval.since > date || date > approval.review {
            return false;
        }
        let Some(team) = club.teams.find_mut(team_id) else {
            return false;
        };
        let newly_listed = !team.transfer_list.contains(player_id);
        {
            let Some(player) = team.players.find_mut(player_id) else {
                return false;
            };
            if player.statuses.has(PlayerStatusType::Lst) {
                return newly_listed;
            }
            player.on_listed_by_club(reason, date);
        }
        team.add_player_to_transfer_list(player_id, value);
        true
    }

    fn apply_status(
        club: &mut Club,
        player_id: u32,
        status: PlayerStatusType,
        date: NaiveDate,
    ) -> bool {
        let Some(player) = club
            .teams
            .teams
            .iter_mut()
            .flat_map(|team| team.players.players.iter_mut())
            .find(|player| player.id == player_id)
        else {
            return false;
        };
        if player.statuses.has(status) {
            return false;
        }
        player.statuses.add(date, status);
        true
    }

    fn apply_side(club: &mut Club, player_id: u32, team_id: u32, day: NaiveDate) -> bool {
        let Some(player) = club
            .teams
            .teams
            .iter_mut()
            .flat_map(|team| team.players.players.iter_mut())
            .find(|player| player.id == player_id)
        else {
            return false;
        };
        if player.assigned_side_on(day) == Some(team_id) {
            return false;
        }
        player.on_matchday_assigned(day, team_id);
        true
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use std::slice;

    use super::{ApplyReport, SquadApply};
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::tick::squad::action::SquadAction;
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::tests::kit::{TestClub, TestTeam};
    use crate::{
        Club, PersonAttributes, Player, PlayerAttributes, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, PlayerStatusType, TeamType,
    };

    fn player(id: u32) -> Player {
        PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("Squad".to_string(), format!("P{id}")))
            .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).expect("valid date"))
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::flat_for_ability(100))
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 20,
                }],
            })
            .player_attributes(PlayerAttributes {
                current_ability: 100,
                ..Default::default()
            })
            .build()
            .expect("player builds")
    }

    fn club() -> Club {
        TestClub::new(1).players(vec![player(7)]).build()
    }

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date")
    }

    #[test]
    fn applying_a_listing_and_a_side_twice_has_no_second_effect() {
        let mut club = club();
        let team_id = club.teams.main().expect("main team").id;
        let actions = vec![
            SquadAction::List {
                player_id: 7,
                team_id,
                reason: "surplus",
                value: CurrencyValue::new(1_000_000.0, Currency::Usd),
                date: date(),
            },
            SquadAction::AssignSide {
                player_id: 7,
                team_id,
                day: date(),
            },
        ];

        let first = SquadApply::apply(&mut club, &actions);
        assert_eq!(
            first,
            ApplyReport {
                applied: 1,
                skipped: 1
            }
        );
        let second = SquadApply::apply(&mut club, &actions);
        assert_eq!(
            second,
            ApplyReport {
                applied: 0,
                skipped: 2
            }
        );

        let team = club.teams.main().expect("main team");
        assert!(!team.transfer_list.contains(7));
        let p = team.players.find(7).unwrap();
        assert!(!p.statuses.has(PlayerStatusType::Lst));
        assert_eq!(p.assigned_side_on(date()), Some(team_id));
    }

    #[test]
    fn applying_a_move_twice_leaves_one_roster_entry() {
        let mut club = club();
        let main = club.teams.main().expect("main team").id;
        let other_team = TestTeam::new(main + 1)
            .club_id(club.id)
            .team_type(TeamType::Reserve)
            .build();
        let other = other_team.id;
        club.teams.teams.push(other_team);
        let action = SquadAction::Move {
            player_id: 7,
            from_team_id: main,
            to_team_id: other,
            reason: "development",
            date: date(),
        };

        assert_eq!(
            SquadApply::apply(&mut club, slice::from_ref(&action)).applied,
            1
        );
        assert_eq!(
            SquadApply::apply(&mut club, slice::from_ref(&action)).applied,
            0
        );
        assert!(!club.teams.find(main).expect("main").players.contains(7));
        assert!(club.teams.find(other).expect("other").players.contains(7));
    }
}
