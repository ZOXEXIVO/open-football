use chrono::{Datelike, NaiveDate};
use core::club::player::builder::PlayerBuilder;
use core::club::player::statistics::{
    AppearanceCompetition, AppearanceContext, AppearanceEvidence, MatchPerformance, TeamInfo,
};
use core::r#match::PlayerMatchEndStats;
use core::shared::fullname::FullName;
use core::{
    PersonAttributes, Player, PlayerAttributes, PlayerPosition, PlayerPositionType,
    PlayerPositions, PlayerSkills, TeamType,
};

pub(crate) struct PerformanceFixture;

impl PerformanceFixture {
    pub(crate) fn player(id: u32, last_name: &str, position: PlayerPositionType) -> Player {
        PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("Test".to_string(), last_name.to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position,
                    level: 15,
                }],
            })
            .player_attributes(PlayerAttributes::default())
            .build()
            .unwrap()
    }

    pub(crate) fn played(player: &mut Player, date: NaiveDate, fixture: &str, rating: f32) {
        Self::display(player, date, fixture, rating, None, TeamType::Main);
    }

    pub(crate) fn display(
        player: &mut Player,
        date: NaiveDate,
        fixture: &str,
        rating: f32,
        standing: Option<u16>,
        team: TeamType,
    ) {
        let position = player.position();
        let line = PlayerMatchEndStats::neutral(position.position_group(), 90, rating);
        let context = AppearanceContext {
            fixture_id: Some(fixture.into()),
            date: Some(date),
            season: date.year() as u16,
            club_id: Some(10),
            team_id: Some(100),
            team_type: Some(team),
            cup_edition: None,
            national_side: None,
            competition: Some(AppearanceCompetition::League),
            competition_slug: "league".into(),
            side: TeamInfo {
                name: "Paris".into(),
                slug: "paris".into(),
                reputation: 5000,
                league_name: String::new(),
                league_slug: String::new(),
            },
            round: None,
            opponent_team_id: Some(201),
            opponent_reputation: standing.or(Some(5000)),
            league_reputation: standing,
            standard: None,
        };
        player
            .statistics
            .add_appearance_evidence(AppearanceEvidence {
                context: context.into(),
                position: Some(position),
                performance: Some(MatchPerformance::from_line(&line)),
                appearances: 1,
                starts: Some(1),
                minutes: Some(90),
                is_loan: false,
            });
    }
}
