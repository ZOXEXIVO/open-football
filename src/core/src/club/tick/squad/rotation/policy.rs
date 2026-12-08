//! The rotation policy a caller asks for.
//!
//! Side assignment is a club decision and the match squad is a team selection
//! decision. This adapter is the team-selection half: it names the policy a
//! caller wants when asking a side for its rotation XI. The existing
//! `Team::get_rotation_match_squad*` methods implement the default policy.

use chrono::NaiveDate;

use crate::Player;
use crate::Team;
use crate::r#match::{MatchSquad, SelectionContext};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationOptions {
    /// A development/friendly fixture rather than a competitive one.
    pub friendly: bool,
    /// 0.0 = pure development, 1.0 = must-win.
    pub match_importance: f32,
}

impl RotationOptions {
    pub const fn friendly() -> Self {
        Self {
            friendly: true,
            match_importance: 0.1,
        }
    }

    pub const fn competitive(match_importance: f32) -> Self {
        Self {
            friendly: false,
            match_importance,
        }
    }

    pub fn selection_context(self) -> SelectionContext {
        SelectionContext {
            is_friendly: self.friendly,
            match_importance: self.match_importance,
            ..SelectionContext::default()
        }
    }
}

impl Default for RotationOptions {
    fn default() -> Self {
        Self::friendly()
    }
}

pub struct RotationPolicy;

impl RotationPolicy {
    /// The side's rotation XI for a friendly or development fixture.
    pub fn match_squad(team: &Team, date: NaiveDate, _options: RotationOptions) -> MatchSquad {
        team.get_rotation_match_squad_at(date)
    }

    /// The rotation XI with guests borrowed from other club sides.
    pub fn match_squad_with_reserves(
        team: &Team,
        reserve_players: &[&Player],
        ctx: &SelectionContext,
        _options: RotationOptions,
    ) -> MatchSquad {
        team.get_rotation_match_squad_with_reserves(reserve_players, ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::{RotationOptions, RotationPolicy};
    use crate::club::player::builder::PlayerBuilder;
    use crate::r#match::SelectionContext;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, StaffCollection, Team, TeamBuilder, TeamReputation,
        TeamType, TrainingSchedule,
    };
    use chrono::{NaiveDate, NaiveTime};

    fn team() -> Team {
        let player = PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("T".to_string(), "One".to_string()))
            .birth_date(NaiveDate::from_ymd_opt(1998, 1, 1).expect("valid date"))
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::flat_for_ability(100))
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::DefenderCenter,
                    level: 20,
                }],
            })
            .player_attributes(PlayerAttributes {
                current_ability: 100,
                ..Default::default()
            })
            .build()
            .expect("player builds");
        TeamBuilder::new()
            .id(1)
            .league_id(Some(1))
            .club_id(1)
            .name("Test".to_string())
            .slug("test".to_string())
            .team_type(TeamType::Main)
            .players(PlayerCollection::new(vec![player]))
            .staffs(StaffCollection::new(Vec::new()))
            .reputation(TeamReputation::new(100, 100, 100))
            .training_schedule(TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).expect("09:00"),
                NaiveTime::from_hms_opt(15, 0, 0).expect("15:00"),
            ))
            .build()
            .expect("team builds")
    }

    #[test]
    fn defaults_read_as_a_friendly_policy() {
        let options = RotationOptions::default();

        assert!(options.friendly);
        assert_eq!(options.match_importance, 0.1);
        assert!(options.selection_context().is_friendly);
        assert!(
            !RotationOptions::competitive(0.9)
                .selection_context()
                .is_friendly
        );
    }

    #[test]
    fn the_policy_delegates_to_the_team_rotation_api() {
        let team = team();
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let squad = RotationPolicy::match_squad(&team, date, RotationOptions::default());

        assert_eq!(squad.team_id, team.id);
        let with_reserves = RotationPolicy::match_squad_with_reserves(
            &team,
            &[],
            &SelectionContext::default(),
            RotationOptions::default(),
        );
        assert_eq!(with_reserves.team_id, team.id);
    }
}
