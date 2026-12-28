use crate::club::player::statistics::{
    AppearanceCompetition, AppearanceEvidence, MatchPerformance,
};
use crate::continent::competitions::CompetitionStage;
use crate::{Player, PlayerFieldPositionGroup, TeamType};
use chrono::{Datelike, NaiveDate};
use rustc_hash::{FxHashMap, FxHashSet};

/// One calendar-year vote. A player's team or uniform at vote time
/// carries no weight. Every match retains its own role and opposition.
#[derive(Default)]
pub(crate) struct AnnualPerformance {
    games: u32,
    minutes: u32,
    value: f32,
}

impl AnnualPerformance {
    pub fn from_appearances<'a>(
        appearances: impl Iterator<Item = &'a AppearanceEvidence>,
        date: NaiveDate,
    ) -> Self {
        let mut total = Self::default();
        let mut seen = FxHashSet::default();
        for row in appearances {
            let context = &row.context;
            let (Some(when), Some(id), Some(performance), Some(minutes)) = (
                context.date,
                context.fixture_id.as_ref(),
                row.performance,
                row.minutes,
            ) else {
                continue;
            };
            if when.year() != date.year()
                || when > date
                || context.age_group()
                || minutes == 0
                || context.competition == Some(AppearanceCompetition::Friendly)
            {
                continue;
            }
            if context.national_side.is_none()
                && context.team_type.is_some_and(|team| team != TeamType::Main)
            {
                continue;
            }
            let Some(rating) = performance.rating else {
                continue;
            };
            if !seen.insert((when, context.competition_slug.as_str(), id.as_ref())) {
                continue;
            }
            let stage = match context.round {
                Some(CompetitionStage::Final) => 1.4,
                Some(CompetitionStage::SemiFinals) => 1.25,
                Some(CompetitionStage::QuarterFinals) => 1.15,
                Some(CompetitionStage::RoundOf16 | CompetitionStage::RoundOf32) => 1.08,
                _ => 1.0,
            };
            let level = context
                .observable_standard()
                .map_or(1.0, |strength| 0.75 + 0.5 * strength);
            let weight = minutes.min(120) as f32 / 90.0;
            let observed = (rating - 6.0).clamp(-2.0, 4.0) + Self::role(performance);
            total.games += 1;
            total.minutes += minutes.min(120);
            total.value += observed * weight * stage * level;
        }
        total
    }

    fn role(line: MatchPerformance) -> f32 {
        let accuracy = |[success, attempts]: [u16; 2], baseline: f32| {
            if attempts == 0 {
                0.0
            } else {
                f32::from(success) / f32::from(attempts) - baseline
            }
        };
        let control = accuracy(line.passes, 0.75);
        let role = match line.group {
            PlayerFieldPositionGroup::Goalkeeper => {
                let prevention = line
                    .shot_prevention
                    .unwrap_or_else(|| accuracy(line.saves, 0.65));
                let handling = line
                    .loose_touches
                    .map_or(0.0, |touches| touches as f32 * 0.06);
                prevention + control - handling
            }
            PlayerFieldPositionGroup::Defender => {
                0.06 * f32::from(line.recoveries)
                    + 0.04 * f32::from(line.blocks)
                    + 0.06 * f32::from(line.box_defences)
                    + 0.035 * f32::from(line.progression)
            }
            PlayerFieldPositionGroup::Midfielder => {
                0.05 * f32::from(line.recoveries)
                    + control
                    + 0.1 * f32::from(line.chances_created)
                    + 0.025 * f32::from(line.progression)
                    + 0.15 * f32::from(line.assists)
            }
            PlayerFieldPositionGroup::Forward => {
                let finishing = f32::from(line.goals);
                let quality = line
                    .chance_quality
                    .map_or(0.0, |xg| xg * 0.2 + (finishing - xg) * 0.1);
                0.04 * f32::from(line.progressive_carries)
                    + 0.1 * f32::from(line.chances_created)
                    + 0.3 * finishing
                    + quality
                    + 0.15 * f32::from(line.assists)
            }
        };
        (role - 0.18 * f32::from(line.errors)).clamp(-1.5, 2.0)
    }

    fn score(&self) -> Option<f32> {
        if self.games < 8 || self.minutes < 450 {
            return None;
        }
        // Shrink short runs towards the neutral baseline; avoid making a
        // crowded calendar a sufficient condition for winning.
        let games = self.minutes as f32 / 90.0;
        Some(20.0 * self.value / (games + 8.0))
    }

    pub fn candidate(player: &Player, date: NaiveDate) -> Option<(u32, f32)> {
        Self::from_appearances(player.public_appearances(date), date)
            .score()
            .map(|score| (player.id, score))
    }

    pub fn ranked(rows: impl IntoIterator<Item = (u32, f32)>) -> Vec<(u32, f32)> {
        let mut scores = FxHashMap::<u32, f32>::default();
        for (id, score) in rows {
            scores
                .entry(id)
                .and_modify(|prior| *prior = prior.max(score))
                .or_insert(score);
        }
        let mut out: Vec<_> = scores.into_iter().collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::statistics::{NationalAppearanceSide, TestDisplay};
    use crate::country::country::fixture_calendar_tests::country_with_first_teams;
    use crate::r#match::PlayerMatchEndStats;
    use crate::{NationalTeamLevel, PlayerPositionType};
    use std::sync::Arc;
    #[test]
    fn retired_and_active_performances_share_one_shortlist_with_no_replayed_award() {
        use crate::HappinessEventType;
        use crate::awards::WorldPlayerOfYearTick;
        use crate::competitions::GlobalCompetitions;
        use crate::continent::Continent;
        use crate::transfers::tests::kit::TestPlayer;
        use crate::world::SimulatorData;
        let day = NaiveDate::from_ymd_opt(2027, 12, 31).unwrap();
        let mut country = country_with_first_teams(1);
        let mut retiree = TestPlayer::new(900).on(day).age(38).build();
        let active = &mut country.clubs[0].teams.teams[0].players.players[0];
        let id = active.id;
        for month in 1..=8 {
            let date = NaiveDate::from_ymd_opt(2027, month, 3).unwrap();
            TestDisplay::record(&mut retiree, date, PlayerPositionType::Goalkeeper, 7.8);
            TestDisplay::record(active, date, PlayerPositionType::Striker, 8.5);
        }
        country.retired_players.add(retiree);
        let continent = Continent::new(1, "A".into(), vec![country], Vec::new());
        let mut world = SimulatorData::new(
            day.and_hms_opt(0, 0, 0).unwrap(),
            vec![continent],
            GlobalCompetitions::new(Vec::new()),
        );
        WorldPlayerOfYearTick::run(&mut world);
        WorldPlayerOfYearTick::run(&mut world);
        assert_eq!(world.annual_awards[&(2027, None)], vec![id, 900]);
        let player = world.player_mut(id).unwrap();
        assert_eq!(
            player
                .happiness()
                .recent_events
                .iter()
                .filter(|e| e.event_type == HappinessEventType::WorldPlayerOfYear)
                .count(),
            1
        );
    }

    #[test]
    fn one_calendar_year_includes_a_transfer_and_a_senior_final_once() {
        let mut country = country_with_first_teams(1);
        let player = &mut country.clubs[0].teams.teams[0].players.players[0];
        let date = NaiveDate::from_ymd_opt(2027, 12, 31).unwrap();
        let rating = PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Goalkeeper, 90, 8.0);
        for month in 1..=10 {
            let when = NaiveDate::from_ymd_opt(2027, month, 8).unwrap();
            TestDisplay::record_line(player, when, PlayerPositionType::Goalkeeper, &rating);
        }
        let mut games = player.public_appearances(date).cloned().collect::<Vec<_>>();
        for row in &mut games {
            let context = Arc::make_mut(&mut row.context);
            match context.date.unwrap().month() {
                1 => context.date = NaiveDate::from_ymd_opt(2026, 1, 1),
                2 => context.team_type = Some(TeamType::U19),
                6 => {
                    context.club_id = None;
                    context.team_type = None;
                    context.competition = None;
                    context.national_side = Some(NationalAppearanceSide {
                        country: 2,
                        opponent: 3,
                        level: NationalTeamLevel::Senior,
                    });
                    context.round = Some(CompetitionStage::Final);
                }
                7..=10 => {
                    context.club_id = Some(15);
                    context.season = 2028;
                    context.competition = Some(AppearanceCompetition::ContinentalCup);
                }
                _ => {}
            }
        }
        let total = AnnualPerformance::from_appearances(games.iter().chain(games.iter()), date);
        assert_eq!((total.games, total.minutes), (8, 720));
        assert!(total.score().is_some());
        let no_final = AnnualPerformance::from_appearances(
            games
                .iter()
                .filter(|row| row.context.national_side.is_none()),
            date,
        );
        assert!(no_final.score().is_none());
    }

    #[test]
    fn shot_prevention_can_beat_routine_scoring_and_nominations_are_unique() {
        let mut keeper =
            PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Goalkeeper, 90, 7.5);
        keeper.xg_faced = 1.5;
        keeper.xg_prevented = 1.0;
        keeper.passes_attempted = 30;
        keeper.passes_completed = 26;
        let mut scorer = PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Forward, 90, 7.5);
        scorer.goals = 1;
        scorer.xg = 0.75;
        scorer.shots_total = 2;
        let [a, b] =
            [keeper, scorer].map(|s| AnnualPerformance::role(MatchPerformance::from_line(&s)));
        assert!(a > b);
        assert_eq!(
            AnnualPerformance::ranked([(7, a), (4, b), (7, b)]),
            vec![(7, a), (4, b)]
        );
        assert!(AnnualPerformance::default().score().is_none());
    }
}
