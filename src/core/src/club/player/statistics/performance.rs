use crate::PlayerFieldPositionGroup;
use crate::r#match::engine::ball::ball::GoalOrigin;
use crate::r#match::engine::result::player_stats::AerialDuels;
use crate::r#match::player::statistics::MatchStatisticType;
use crate::r#match::{FieldSquad, MatchResultRaw, PlayerMatchEndStats};
#[cfg(test)]
use crate::{Player, PlayerPositionType, TeamType};
#[cfg(test)]
use chrono::NaiveDate;
#[cfg(test)]
use std::mem::replace;
#[cfg(test)]
use std::mem::take;
#[cfg(test)]
use std::sync::Arc;

/// Individual facts retained from a settled stat line. An absent line or
/// rating is distinct from a recorded match in which the player had no shots.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "career-census",
    derive(serde::Serialize, serde::Deserialize)
)]
pub struct MatchPerformance {
    #[cfg_attr(feature = "career-census", serde(default))]
    pub chance_quality: Option<f32>,
    #[cfg_attr(feature = "career-census", serde(default))]
    pub shot_prevention: Option<f32>,
    #[cfg_attr(feature = "career-census", serde(default))]
    pub loose_touches: Option<u32>,
    pub group: PlayerFieldPositionGroup,
    pub rating: Option<f32>,
    pub(crate) engine_rating: Option<f32>,
    pub passes: [u16; 2],
    pub crosses: [u16; 2],
    pub aerial_duels: Option<AerialDuels>,
    pub pressures: [u16; 2],
    pub shots: [u16; 2],
    pub saves: [u16; 2],
    pub progression: u16,
    pub progressive_carries: u16,
    pub central_box_passes: u16,
    pub box_defences: u16,
    pub set_piece_goals: u16,
    pub penalties: [u16; 2],
    pub chances_created: u16,
    pub recoveries: u16,
    pub blocks: u16,
    pub errors: u16,
    pub goals: u16,
    /// Scorer attribution and score from the result feed, independent of ratings.
    pub(crate) credited_goals: u16,
    pub(crate) score: Option<(u8, u8)>,
    pub assists: u16,
}

impl MatchPerformance {
    pub fn from_line(s: &PlayerMatchEndStats) -> Self {
        Self {
            group: s.position_group,
            chance_quality: (s.shots_total > 0).then_some(s.xg),
            shot_prevention: (s.xg_faced > 0.0).then_some(s.xg_prevented),
            loose_touches: Some(u32::from(s.heavy_touches) + u32::from(s.miscontrols)),
            rating: (1.0..=10.0)
                .contains(&s.match_rating)
                .then_some(s.match_rating),
            engine_rating: (1.0..=10.0)
                .contains(&s.raw_match_rating)
                .then_some(s.raw_match_rating),
            passes: [s.passes_completed, s.passes_attempted],
            crosses: [s.crosses_completed, s.crosses_attempted],
            aerial_duels: s.aerial_duels,
            pressures: [s.successful_pressures, s.pressures],
            shots: [s.shots_on_target, s.shots_total],
            saves: [s.saves, s.shots_faced],
            progression: s.progressive_passes.saturating_add(s.progressive_carries),
            progressive_carries: s.progressive_carries,
            central_box_passes: s.zone_stats.central_passes_into_box,
            box_defences: s
                .zone_stats
                .tackles_own_box
                .saturating_add(s.zone_stats.clearances_own_box)
                .saturating_add(s.zone_stats.blocks_own_box),
            set_piece_goals: 0,
            penalties: [0; 2],
            chances_created: s.key_passes,
            recoveries: s.tackles.saturating_add(s.interceptions),
            blocks: s.blocks.saturating_add(s.clearances),
            errors: s
                .errors_leading_to_shot
                .saturating_add(s.errors_leading_to_goal),
            goals: s.goals,
            credited_goals: 0,
            score: None,
            assists: s.assists,
        }
    }

    pub(crate) fn from_result(
        line: &PlayerMatchEndStats,
        raw: &MatchResultRaw,
        player: u32,
    ) -> Self {
        let mut performance = Self::from_line(line);
        for goal in raw.score.iter().flat_map(|s| &s.details).filter(|goal| {
            goal.player_id == player
                && goal.stat_type == MatchStatisticType::Goal
                && !goal.is_auto_goal
        }) {
            performance.credited_goals += 1;
            performance.set_piece_goals += u16::from(goal.origin.is_set_piece());
            performance.penalties[0] += u16::from(goal.origin == GoalOrigin::Penalty);
        }
        if let Some(score) = &raw.score {
            let home = &score.home_team;
            let away = &score.away_team;
            let fielded =
                |s: &FieldSquad| s.main.contains(&player) || s.substitutes_used.contains(&player);
            if let Some(side) = [&raw.left_team_players, &raw.right_team_players]
                .into_iter()
                .find(|s| fielded(s))
            {
                if side.team_id == home.team_id {
                    performance.score = Some((home.get(), away.get()));
                } else if side.team_id == away.team_id {
                    performance.score = Some((away.get(), home.get()));
                }
            }
        }
        performance.penalties[1] = performance.penalties[0]
            + raw
                .penalty_misses
                .iter()
                .filter(|&&id| id == player)
                .count() as u16;
        for kick in raw
            .penalty_shootout
            .iter()
            .filter(|kick| kick.taker_id == player)
        {
            performance.penalties[0] += u16::from(kick.scored);
            performance.penalties[1] += 1;
        }
        performance
    }
}

#[cfg(test)]
pub(crate) struct TestDisplay;

#[cfg(test)]
impl TestDisplay {
    pub(crate) fn preseason(player: &mut crate::Player, date: chrono::NaiveDate, level: u8) {
        let official = take(&mut player.statistics);
        Self::at_level(player, date, level);
        let preseason = replace(&mut player.statistics, official);
        for mut evidence in preseason.appearance_evidence().iter().cloned() {
            Arc::make_mut(&mut evidence.context).competition =
                Some(super::AppearanceCompetition::Friendly);
            player.friendly_statistics.add_appearance_evidence(evidence);
        }
        player.friendly_statistics.played =
            player.friendly_statistics.appearance_evidence().len() as u16;
    }

    pub(crate) fn growing(
        player: &mut crate::Player,
        date: chrono::NaiveDate,
        earlier: u8,
        current: u8,
    ) {
        Self::at_level(player, date - chrono::Duration::days(150), earlier);
        Self::at_level(player, date, current);
    }

    pub(crate) fn at_level(player: &mut crate::Player, date: chrono::NaiveDate, level: u8) {
        Self::at_level_in(player, date, level, player.position());
    }

    pub(crate) fn at_level_in(
        player: &mut Player,
        date: NaiveDate,
        level: u8,
        role: PlayerPositionType,
    ) {
        use crate::ClubLevelAnchor;
        use chrono::Duration;
        // Interpolate between representative campaigns, from struggling
        // in a local division to excelling against elite opponents.
        let cases = [
            (0., 0., -1.67),
            (50., 0., 0.0),
            (70., 2250., 0.0),
            (88., 4000., 0.0),
            (110., 5750., 0.0),
            (130., 7250., 0.0),
            (145., 9000., 0.0),
            (162., 9000., 0.567),
            (180., 9500., 0.87),
            (200., 10000., 1.27),
        ];
        let target = ClubLevelAnchor::reporting_level(f32::from(level), role.position_group());
        let pair = cases.windows(2).find(|p| p[1].0 >= target).unwrap();
        let (lo, league, grade) = pair[0];
        let (hi, stronger, better) = pair[1];
        let t = (target - lo) / (hi - lo);
        let rep = (league + (stronger - league) * t) as u16;
        for week in 1..=8 {
            let variation = if week % 2 == 0 { -0.12 } else { 0.12 };
            let neutral = super::PlayerStatistics::neutral_rating(role.position_group());
            let day = date - Duration::weeks(week);
            Self::record(
                player,
                day,
                role,
                neutral + grade + (better - grade) * t + variation,
            );
            let records = Arc::make_mut(player.statistics.appearances.as_mut().unwrap());
            let row = records
                .iter_mut()
                .find(|r| r.context.date == Some(day))
                .unwrap();
            let c = Arc::make_mut(&mut row.context);
            c.league_reputation = Some(rep);
            c.opponent_reputation = Some(rep);
        }
    }

    pub(crate) fn record(
        player: &mut crate::Player,
        date: chrono::NaiveDate,
        position: crate::PlayerPositionType,
        rating: f32,
    ) {
        let line = PlayerMatchEndStats::neutral(position.position_group(), 90, rating);
        Self::record_line(player, date, position, &line);
    }

    pub(crate) fn record_line(
        player: &mut crate::Player,
        date: chrono::NaiveDate,
        position: crate::PlayerPositionType,
        line: &PlayerMatchEndStats,
    ) {
        Self::record_for_team(player, date, position, line, TeamType::Main);
    }

    pub(crate) fn record_for_team(
        player: &mut crate::Player,
        date: chrono::NaiveDate,
        position: crate::PlayerPositionType,
        line: &PlayerMatchEndStats,
        team_type: crate::TeamType,
    ) {
        let id = format!("test-{}-{date}", player.id);
        Self::fixture(player, date, position, line, team_type, &id, 21, true);
    }

    pub(crate) fn fixture(
        player: &mut crate::Player,
        date: chrono::NaiveDate,
        position: crate::PlayerPositionType,
        line: &PlayerMatchEndStats,
        team_type: crate::TeamType,
        id: &str,
        team: u32,
        started: bool,
    ) {
        use super::{AppearanceCompetition, AppearanceContext, AppearanceEvidence, TeamInfo};
        use chrono::Datelike;
        let context = AppearanceContext {
            fixture_id: Some(id.into()),
            date: Some(date),
            season: date.year() as u16,
            cup_edition: None,
            club_id: Some(12),
            team_id: Some(team),
            national_side: None,
            team_type: Some(team_type),
            side: TeamInfo {
                name: "Home".into(),
                slug: "home".into(),
                reputation: 5000,
                league_name: String::new(),
                league_slug: String::new(),
            },
            competition: Some(AppearanceCompetition::League),
            competition_slug: "league".into(),
            round: None,
            opponent_team_id: Some(31),
            opponent_reputation: Some(5000),
            league_reputation: None,
            standard: None,
        };
        player
            .statistics
            .add_appearance_evidence(AppearanceEvidence {
                context: context.into(),
                position: Some(position),
                performance: Some(MatchPerformance::from_line(line)),
                appearances: 1,
                starts: Some(u16::from(started)),
                minutes: Some(u32::from(line.minutes_played)),
                is_loan: false,
            });
    }
}
