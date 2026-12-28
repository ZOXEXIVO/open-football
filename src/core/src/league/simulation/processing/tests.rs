use super::*;
use crate::league::schedule::round::RoundSchedule;
use crate::league::{
    DayMonthPeriod, FFPCase, FFPSanction, FFPViolationType, LeagueGroup, LeagueLadder,
    LeaguePlayoffConfig, LeagueSettings, LeagueTable, Milestone, MilestoneType, PlayoffFormat,
    ScheduleGenerator, Season,
};
use crate::r#match::{Score, TeamScore};
use std::slice::from_ref;

/// A real double round robin with a controlled title race. The first team
/// wins its first five games and all other fixtures are drawn. With a
/// ten-point lead it is safe with three games left but not with four.
struct Race;

impl Race {
    fn after(size: u32, played: usize) -> League {
        let teams = (1..=size).collect::<Vec<_>>();
        let mut league = League::new(
            7,
            "Division".into(),
            "division".into(),
            1,
            5_000,
            LeagueSettings {
                season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                tier: 1,
                promotion_spots: 0,
                relegation_spots: 0,
                league_group: None,
                split_season: false,
            },
            false,
        );
        league.table = LeagueTable::new(&teams);
        league.schedule.tours = RoundSchedule::new()
            .generate(
                league.id,
                &league.slug,
                Season::new(2026),
                &teams,
                &league.settings,
                league.competition_level(),
            )
            .unwrap();
        assert_eq!(league.schedule.tours.len(), 2 * (size as usize - 1));
        for tour in league.schedule.tours.iter_mut().take(played) {
            for item in &mut tour.items {
                let goals = |id| u8::from(tour.num <= 5 && id == 1);
                let home = item.home_team_id;
                let away = item.away_team_id;
                let mut score = Score::new(home, away);
                score.home_team = TeamScore::new_with_score(home, goals(home));
                score.away_team = TeamScore::new_with_score(away, goals(away));
                item.result = Some(score.clone());
                league.table.update_from_results(&[MatchResult {
                    league_id: league.id,
                    league_slug: league.slug.clone(),
                    id: item.id.clone(),
                    home_team_id: home,
                    away_team_id: away,
                    score,
                    details: None,
                    friendly: false,
                }]);
            }
        }
        league
    }

    fn conference() -> League {
        let mut league = Self::after(12, 19);
        league.settings.league_group = Some(LeagueGroup {
            name: "West".into(),
            competition: "Closed League".into(),
            total_groups: 2,
            level: 0,
            playoff: Some(LeaguePlayoffConfig {
                qualifiers_per_group: 9,
                format: PlayoffFormat::MlsCup,
                name: None,
                stage_names: vec![],
            }),
        });
        league
    }

    fn titles(league: &mut League) -> Vec<&Milestone> {
        let day = league.schedule.tours[league.table.rows[0].played as usize - 1].items[0]
            .date
            .date();
        league.check_milestones_and_events(&[], day);
        league
            .milestones
            .season_milestones
            .iter()
            .filter(|m| m.milestone_type == MilestoneType::TitleWon)
            .collect()
    }
}

#[test]
fn a_late_deciding_fixture_settles_once_without_changing_the_points() {
    let mut league = Race::after(4, 6);
    for row in &mut league.table.rows {
        row.points = if row.team_id <= 2 { 10 } else { 1 };
        row.win = 2;
        row.goal_scored = 3;
        row.goal_concerned = 3;
    }
    league.table.resort();
    let end = NaiveDate::from_ymd_opt(2027, 5, 31).unwrap();
    league.schedule_decider(end);
    assert_eq!(league.deciders.len(), 1);
    league.close_campaign(&[], &[], end);
    assert!(league.last_settlement.is_none());
    assert!(Race::titles(&mut league).is_empty());
    let item = &league.schedule.tours.last().unwrap().items[0];
    let played_on = item.date.date();
    assert!(played_on > end);
    let mut score = Score::new(1, 2);
    score.away_shootout = 5;
    score.home_shootout = 4;
    let result = MatchResult {
        league_id: league.id,
        league_slug: league.slug.clone(),
        id: item.id.clone(),
        home_team_id: 1,
        away_team_id: 2,
        score,
        details: None,
        friendly: false,
    };
    assert!(league.accept_result(&result));
    league
        .schedule
        .update_match_result(&result.id, &result.score);
    assert!(!league.accept_result(&result));
    assert_eq!(Race::titles(&mut league)[0].team_id, 2);
    league.close_campaign(&[], &[], played_on);
    let settled = league.last_settlement.as_ref().unwrap();
    assert_eq!(settled.opening_year, 2026);
    assert_eq!(settled.closed_on, played_on);
    assert_eq!(settled.champion, Some(2));
    assert_eq!(settled.table[0].points, 10);
    assert_eq!(settled.awards.champion_team_id, Some(2));
    league.final_table.take();
    league.awards.pending_season_awards.take();
    league.close_campaign(&[], &[], played_on);
    assert!(league.awards.pending_season_awards.is_none());
    assert!(league.final_table.is_none());
    assert_eq!(league.milestones.historic_champions.len(), 1);
}

#[test]
fn football_audit_closed_conference_has_no_relegation_race() {
    let mut league = Race::conference();
    assert_eq!(
        LeagueLadder::new(from_ref(&league)).relegated_from_table(&league),
        0
    );
    league.update_league_dynamics(&[], &[], NaiveDate::from_ymd_opt(2027, 5, 1).unwrap());
    assert!(league.dynamics.relegation_battle.teams_in_danger.is_empty());
}

#[test]
fn football_audit_short_season_clinches_once_with_three_left() {
    let mut league = Race::after(12, 19);
    let titles = Race::titles(&mut league);
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].team_id, 1);
    assert_eq!(titles[0].description, "Title won with 3 matches to spare!");
    assert_eq!(Race::titles(&mut league).len(), 1);
}

#[test]
fn football_audit_long_season_has_eight_games_left_after_round_38() {
    assert!(Race::titles(&mut Race::after(24, 38)).is_empty());
}

#[test]
fn football_audit_long_season_clinches_after_round_43() {
    let mut league = Race::after(24, 43);
    let titles = Race::titles(&mut league);
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].matches_played, 43);
    assert_eq!(titles[0].description, "Title won with 3 matches to spare!");
}

#[test]
fn a_playoff_crown_cannot_be_clinched_by_topping_a_conference() {
    assert!(Race::titles(&mut Race::conference()).is_empty());
}

#[test]
fn a_deferred_game_for_third_can_keep_the_title_open() {
    let mut league = Race::after(12, 19);
    let third = league.table.rows[2].team_id;
    let item = league
        .schedule
        .tours
        .iter_mut()
        .flat_map(|tour| &mut tour.items)
        .find(|i| {
            [i.home_team_id, i.away_team_id].contains(&third)
                && i.result
                    .as_ref()
                    .is_some_and(|s| s.home_team.get() == s.away_team.get())
        })
        .unwrap();
    item.result = None;
    let postponed = [item.home_team_id, item.away_team_id];
    for row in &mut league.table.rows {
        if [item.home_team_id, item.away_team_id].contains(&row.team_id) {
            row.played -= 1;
            row.draft -= 1;
            row.points -= 1;
        }
    }
    league.table.resort();
    assert!(Race::titles(&mut league).is_empty());
    for team in postponed {
        league.table.apply_points_deduction(team, 2);
    }
    assert_eq!(Race::titles(&mut league).len(), 1);
}

#[test]
fn pending_and_applied_deductions_affect_the_race() {
    let mut league = Race::after(12, 19);
    league.regulations.ffp_cases.push(FFPCase {
        club_id: 1,
        team_id: 1,
        sanction: FFPSanction::PointDeduction(6),
        violation_type: FFPViolationType::ExcessiveDeficit,
        opened_date: NaiveDate::from_ymd_opt(2027, 4, 1).unwrap(),
        hearing_date: NaiveDate::from_ymd_opt(2027, 5, 1).unwrap(),
        applied: false,
        recorded_deficit: 101_000_000,
    });
    assert!(Race::titles(&mut league).is_empty());
    league.regulations.resolve_due_ffp_cases(
        NaiveDate::from_ymd_opt(2027, 5, 2).unwrap(),
        &mut league.table,
    );
    assert_eq!(league.table.rows[0].points_deduction, 6);
    assert!(Race::titles(&mut league).is_empty());
}
