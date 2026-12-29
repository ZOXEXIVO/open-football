use super::routes::PlayerMatchesRoutes;
use super::*;
use crate::I18nManager;
use crate::player::get::tests::ProfileFixture;
use crate::shared::performance_fixture::PerformanceFixture;
use chrono::NaiveDate;
use core::club::player::statistics::AppearanceEvidence;
use core::league::{DayMonthPeriod, League, LeagueSettings};
use core::r#match::engine::GoalOrigin;
use core::r#match::engine::result::PenaltyShootoutKick;
use core::r#match::{
    GoalDetail, MatchResult, MatchResultRaw, MatchStatisticType, PlayerMatchEndStats, Score,
    SubstitutionInfo, TeamScore,
};
use core::{
    MatchHistoryItem, NationalTeamFixture, NationalTeamMatchResult, PlayerFieldPositionGroup,
    PlayerPositionType, PlayerStatCompetitionKind, PlayerStatistics, SimulatorData,
};
use std::sync::Arc;

const PLAYER: u32 = 1;
const YOUTH: u32 = 20;
const PARENT: u32 = 10;

struct MatchLog;

impl MatchLog {
    fn date(year: i32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, 9, day).unwrap()
    }

    fn world() -> SimulatorData {
        let mut data = ProfileFixture::world(true);
        let league = League::new(
            1,
            "Serie A U20".into(),
            "serie-a-u20".into(),
            1,
            5000,
            LeagueSettings {
                season_starting_half: DayMonthPeriod::new(20, 8, 31, 12),
                season_ending_half: DayMonthPeriod::new(1, 1, 28, 5),
                tier: 1,
                promotion_spots: 0,
                relegation_spots: 0,
                league_group: None,
                split_season: false,
            },
            true,
        );
        data.country_mut(1).unwrap().leagues.leagues.push(league);
        data.reconcile_indexes();
        data
    }

    fn history(id: &str, date: NaiveDate, team: u32) -> MatchHistoryItem {
        let rival = if team == YOUTH { PARENT } else { YOUTH };
        MatchHistoryItem::new(
            date.and_hms_opt(0, 0, 0).unwrap(),
            rival,
            (
                TeamScore::new_with_score(team, 3),
                TeamScore::new_with_score(rival, 1),
            ),
        )
        .with_fixture(id.into(), 1, None)
        .with_venue(true)
        .with_starting_eleven(vec![(PLAYER, PlayerPositionType::Striker)])
    }

    fn result(id: &str, minutes: u16, goals: u16) -> MatchResult {
        let mut details = MatchResultRaw::with_match_time(u64::from(minutes.max(90)) * 60_000);
        let mut line =
            PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Forward, minutes, 7.0);
        line.goals = goals;
        details.player_stats.insert(PLAYER, line);
        let score = Score::new(YOUTH, PARENT);
        details.score = Some(score.clone());
        MatchResult {
            id: id.into(),
            league_id: 1,
            league_slug: "serie-a-u20".into(),
            details: Some(details),
            score,
            home_team_id: YOUTH,
            away_team_id: PARENT,
            friendly: true,
        }
    }

    fn collect(data: &SimulatorData) -> Vec<PlayerMatchItem> {
        PlayerMatchCollector::collect(
            data,
            &I18nManager::new().for_lang("en"),
            data.player(PLAYER).unwrap(),
            data.team(YOUTH),
        )
    }

    fn page(data: SimulatorData, lang: &str, query: &str) -> String {
        let slug = data.player(PLAYER).unwrap().slug();
        let url = format!("/{lang}/players/{slug}/matches{query}");
        ProfileFixture::get(data, PlayerMatchesRoutes::create(), url)
    }

    fn seasons() -> SimulatorData {
        let mut data = Self::world();
        for (day, id, minutes, goals) in [
            (19, "late", 0, 0),
            (5, "brace", 74, 2),
            (12, "hat-trick", 120, 3),
            (26, "sub", 18, 0),
        ] {
            let date = Self::date(2029, day);
            data.match_store
                .push(Self::result(id, minutes, goals), date);
            let mut played = Self::history(id, date, YOUTH);
            if minutes < 20 {
                played = played
                    .with_starting_eleven(Vec::new())
                    .with_substitutes_used(vec![PLAYER])
                    .with_venue(false);
            }
            data.team_mut(YOUTH).unwrap().match_history.add(played);
        }
        data.team_mut(YOUTH)
            .unwrap()
            .match_history
            .add(Self::history("missing", Self::date(2029, 28), YOUTH));
        data.team_mut(PARENT)
            .unwrap()
            .match_history
            .add(Self::history("old", Self::date(2028, 5), PARENT));
        Self::previous_club(&mut data, vec![Self::evidence("old", 5, None, Some(1))]);
        data
    }

    fn appearance_cells(page: &str) -> Vec<&str> {
        page.split(r#"<td class="sch-appearance">"#)
            .skip(1)
            .map(|tail| tail.split_once("</td>").unwrap().0)
            .collect()
    }

    fn evidence(
        id: &str,
        day: u32,
        minutes: Option<u32>,
        goals: Option<u16>,
    ) -> AppearanceEvidence {
        let mut player = PerformanceFixture::player(PLAYER, "Scorer", PlayerPositionType::Striker);
        PerformanceFixture::played(&mut player, Self::date(2028, day), id, 7.0);
        let mut row = player.statistics.appearance_evidence()[0].clone();
        let ctx = Arc::make_mut(&mut row.context);
        ctx.team_id = Some(PARENT);
        ctx.opponent_team_id = Some(YOUTH);
        ctx.competition_slug = "serie-a-u20".into();
        ctx.side.slug = "spartak-moscow".into();
        ctx.side.league_slug = ctx.competition_slug.clone();
        row.minutes = minutes;
        row.performance = goals.map(|count| {
            let mut performance = row.performance.unwrap();
            performance.goals = count;
            performance
        });
        row
    }

    fn previous_club(data: &mut SimulatorData, evidence: Vec<AppearanceEvidence>) {
        let side = evidence[0].context.side.clone();
        data.player_mut(PLAYER)
            .unwrap()
            .statistics_history
            .append_to_ledger(
                2028,
                &side,
                PlayerStatCompetitionKind::League,
                false,
                None,
                None,
                None,
                PlayerStatistics {
                    played: 3,
                    appearances: Some(Arc::new(evidence)),
                    ..Default::default()
                },
            );
    }
}

#[test]
fn youth_starts_and_substitutions_use_only_the_players_line_from_either_store() {
    let mut data = MatchLog::world();
    let day = MatchLog::date(2029, 1);
    let mut result = MatchLog::result("start", 120, 1);
    let raw = result.details.as_mut().unwrap();
    raw.player_stats.get_mut(&PLAYER).unwrap().own_goals = 1;
    let mut other = raw.player_stats[&PLAYER].clone();
    other.goals = 2;
    raw.player_stats.insert(2, other);
    raw.penalty_shootout.push(PenaltyShootoutKick {
        team_id: YOUTH,
        taker_id: PLAYER,
        goalkeeper_id: None,
        round: 1,
        scored: true,
        outcome: None,
        sudden_death: false,
    });
    data.match_store.push(result, day);
    let later = MatchLog::date(2029, 8);
    data.league_mut(1)
        .unwrap()
        .matches
        .push(MatchLog::result("sub", 0, 0), later);
    let history = &mut data.team_mut(YOUTH).unwrap().match_history;
    history.add(MatchLog::history("start", day, YOUTH));
    history.add(
        MatchLog::history("sub", later, YOUTH)
            .with_starting_eleven(Vec::new())
            .with_substitutes_used(vec![PLAYER]),
    );
    history.add(MatchLog::history("bench", later, YOUTH).with_starting_eleven(Vec::new()));

    let rows = MatchLog::collect(&data);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].competition_name, "Serie A U20");
    assert_eq!((rows[0].minutes, rows[0].goals), (Some(120), Some(1)));
    assert_eq!((rows[1].minutes, rows[1].goals), (Some(0), Some(0)));
    assert_eq!(rows[1].result.as_ref().unwrap().match_id, "sub");
}

#[test]
fn both_national_sides_use_the_line_that_confirms_the_cap() {
    let mut data = MatchLog::world();
    for (day, id, minutes, goals) in [(1, "senior", 23, 1), (2, "u21", 47, 0), (3, "unused", 0, 0)]
    {
        let date = MatchLog::date(2029, day);
        let mut result = MatchLog::result(id, minutes, goals);
        if id == "unused" {
            result.details.as_mut().unwrap().player_stats.clear();
        }
        data.match_store.push(result, date);
        let country = data.country_mut(1).unwrap();
        let squad = if id == "senior" {
            &mut country.national_team
        } else {
            &mut country.u21_national_team
        };
        squad.schedule.push(NationalTeamFixture {
            date,
            opponent_country_id: 2,
            opponent_country_name: "Italy".into(),
            is_home: false,
            competition_name: "Friendly".into(),
            match_id: id.into(),
            result: Some(NationalTeamMatchResult {
                date,
                opponent_country_id: 2,
                home_score: 0,
                away_score: 1,
            }),
        });
    }
    let rows = MatchLog::collect(&data);
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].minutes, rows[0].goals), (Some(23), Some(1)));
    assert_eq!((rows[1].minutes, rows[1].goals), (Some(47), Some(0)));
}

#[test]
fn expired_reports_keep_only_unambiguous_figures_for_the_historical_side() {
    let mut data = MatchLog::world();
    let history = &mut data.team_mut(PARENT).unwrap().match_history;
    for (day, id) in [(1, "old"), (2, "partial"), (3, "unknown"), (4, "conflict")] {
        history.add(MatchLog::history(id, MatchLog::date(2028, day), PARENT));
    }
    let old = MatchLog::evidence("old", 1, Some(61), Some(1));
    let unrelated = MatchLog::evidence("unknown", 3, Some(90), Some(3));
    let mut wrong_team = unrelated.clone();
    Arc::make_mut(&mut wrong_team.context).team_id = Some(YOUTH);
    let mut wrong_league = unrelated.clone();
    Arc::make_mut(&mut wrong_league.context).competition_slug = "cup".into();
    let mut wrong_opponent = unrelated.clone();
    Arc::make_mut(&mut wrong_opponent.context).opponent_team_id = Some(99);
    let mut total = unrelated;
    total.appearances = 2;
    MatchLog::previous_club(
        &mut data,
        vec![
            old.clone(),
            old,
            MatchLog::evidence("partial", 2, None, Some(1)),
            wrong_team,
            wrong_league,
            wrong_opponent,
            total,
            MatchLog::evidence("unknown", 5, Some(75), Some(2)),
            MatchLog::evidence("other-id", 3, Some(41), Some(1)),
            MatchLog::evidence("conflict", 4, Some(70), Some(1)),
            MatchLog::evidence("conflict", 4, Some(70), Some(2)),
        ],
    );

    let rows = MatchLog::collect(&data);
    let figures: Vec<_> = rows.iter().map(|r| (r.minutes, r.goals)).collect();
    assert_eq!(
        figures,
        [
            (Some(61), Some(1)),
            (None, Some(1)),
            (None, None),
            (Some(70), None),
        ]
    );
    for row in rows {
        let score = row.result.unwrap();
        assert!(score.match_id.is_empty());
        assert_eq!((score.home_goals, score.away_goals), (3, 1));
    }
}

#[test]
fn a_partial_report_uses_the_players_stint_and_only_credited_goal_events() {
    let mut data = MatchLog::world();
    let date = MatchLog::date(2029, 1);
    let played = MatchLog::history("sheet", date, YOUTH)
        .with_starting_eleven(Vec::new())
        .with_substitutes_used(vec![PLAYER]);
    data.team_mut(YOUTH).unwrap().match_history.add(played);
    let mut result = MatchLog::result("sheet", 90, 0);
    let raw = result.details.as_mut().unwrap();
    raw.player_stats.clear();
    raw.substitutions.push(SubstitutionInfo {
        team_id: YOUTH,
        player_out_id: 3,
        player_in_id: PLAYER,
        match_time_ms: 72 * 60_000,
        reason: Default::default(),
        break_ms: 0,
    });
    let goal = GoalDetail {
        player_id: PLAYER,
        stat_type: MatchStatisticType::Goal,
        origin: GoalOrigin::Penalty,
        is_auto_goal: false,
        time: 80 * 60_000,
    };
    raw.score.as_mut().unwrap().details = vec![
        GoalDetail {
            player_id: 2,
            ..goal.clone()
        },
        GoalDetail {
            is_auto_goal: true,
            ..goal.clone()
        },
        GoalDetail {
            stat_type: MatchStatisticType::Assist,
            ..goal.clone()
        },
        goal,
    ];
    data.match_store.push(result, date);
    let rows = MatchLog::collect(&data);
    assert_eq!((rows[0].minutes, rows[0].goals), (Some(18), Some(1)));
}

#[test]
fn matches_page_keeps_goals_minutes_and_links_in_chronological_order() {
    let data = MatchLog::seasons();
    let slug = data.player(PLAYER).unwrap().slug();
    let page = MatchLog::page(data, "en", "?year=2028");
    let table = page.split_once(r#"<table class="fm-schedule">"#).unwrap().1;
    let (head, body) = table.split_once("<tbody>").unwrap();
    assert_eq!(head.matches("</th>").count(), 7);
    assert!(head.find("sch-comp").unwrap() < head.find("sch-appearance").unwrap());
    assert!(head.find("sch-appearance").unwrap() < head.find("sch-result").unwrap());
    assert!(page.contains(&format!("/en/players/{slug}/matches?season=2028")));
    assert!(page.contains("2029/30"));
    assert!(!body.contains("05.09.2028"));
    assert!(body.contains(r#"/en/teams/spartak-moscow">Spartak Moscow</a>"#));
    assert!(body.contains(r#"/en/match/brace" class="fm-result">3 - 1</a>"#));
    assert!(body.contains(r#"/en/match/sub" class="fm-result">1 - 3</a>"#));
    let cells = MatchLog::appearance_cells(body);
    assert_eq!(cells.len(), 5);
    for (cell, (time, goals, description)) in cells.into_iter().zip([
        ("74′", 2, "74 minutes, 2 goals"),
        ("120′", 3, "120 minutes, 3 goals"),
        ("0′", 0, "0 minutes, 0 goals"),
        ("18′", 0, "18 minutes, 0 goals"),
        ("—", 0, "Minutes unavailable, Goals unavailable"),
    ]) {
        assert_eq!(cell.matches("fa-futbol").count(), goals);
        assert_eq!(cell.contains("sch-goals"), goals > 0);
        assert!(cell.contains(&format!(r#"class="sch-minutes">{time}</span>"#)));
        assert!(cell.contains(&format!(r#"class="visually-hidden">{description}</span>"#)));
        let visible = cell.split_once(r#"aria-hidden="true""#).unwrap().1;
        if goals > 0 {
            assert!(visible.find("fa-futbol").unwrap() < visible.find("sch-minutes").unwrap());
        }
    }
}

#[test]
fn a_filtered_archive_keeps_a_known_goal_without_minutes_or_a_dead_link() {
    let page = MatchLog::page(MatchLog::seasons(), "ru", "?season=2028");
    assert!(page.contains("Минуты и голы"));
    assert!(page.contains("05.09.2028"));
    assert!(page.contains("/matches?season=2029"));
    let cells = MatchLog::appearance_cells(&page);
    assert_eq!(cells.len(), 1);
    assert!(cells[0].contains("Время на поле неизвестно, 1 гол"));
    assert!(cells[0].contains("—"));
    assert_eq!(cells[0].matches("fa-futbol").count(), 1);
    let body = page
        .split_once("<tbody>")
        .unwrap()
        .1
        .split_once("</tbody>")
        .unwrap()
        .0;
    assert!(body.contains(r#"<span class="fm-result">3 - 1</span>"#));
    assert!(!body.contains("/ru/match/"));
}

#[test]
fn no_appearances_keep_the_localized_empty_state() {
    let page = MatchLog::page(MatchLog::world(), "fr", "");
    assert!(page.contains("Aucun historique de match enregistré"));
    assert!(!page.contains("sch-appearance"));
    assert!(!page.contains("fm-schedule"));
}
