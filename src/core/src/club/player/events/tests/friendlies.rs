use super::*;
use crate::club::player::statistics::youth::tests::YouthRun;
use crate::club::player::statistics::{
    LoanReturnCause, MatchPerformance, PlayerHistoryTable, PlayerLiveStatsInput,
    PlayerStatCompetitionKind, PlayerStatisticsProjection,
};
use crate::r#match::MatchResultRaw;
use crate::{PlayerClubContract, TeamType};
use std::sync::Arc;

struct Fixture;

impl Fixture {
    fn team(slug: &str) -> TeamInfo {
        TeamInfo {
            name: slug.into(),
            slug: slug.into(),
            league_slug: format!("{slug}-league"),
            league_name: format!("{slug} league"),
            reputation: 1_000,
        }
    }

    fn play(p: &mut Player, day: u32, slug: &str, starter: bool, conceded: u8, rating: f32) {
        let role = p.position();
        let minutes = if starter { 90 } else { 23 };
        let mut line = PlayerMatchEndStats::neutral(role.position_group(), minutes, rating);
        line.goals = u16::from(!role.is_goalkeeper());
        line.yellow_cards = u16::from(!starter);
        line.passes_attempted = 10;
        line.passes_completed = 9;
        let participation = if starter {
            MatchParticipation::Starter
        } else {
            MatchParticipation::Substitute
        };
        let mut game = outcome(
            &line,
            rating,
            true,
            false,
            false,
            false,
            1,
            conceded,
            participation,
        );
        game.date = d(2026, 9, day);
        game.match_season_year = 2026;
        game.competition_slug = slug;
        game.team_id = if slug == "u18" { 18 } else { 19 };
        let mut evidence = YouthRun::game(game.date, 1);
        let c = Arc::make_mut(&mut evidence.context);
        c.fixture_id = Some(format!("game-{day}").into());
        c.date = Some(game.date);
        c.season = 2026;
        c.team_type = Some(if slug == "u18" {
            TeamType::U18
        } else {
            TeamType::U19
        });
        c.team_id = Some(game.team_id);
        c.side = Self::team("academy");
        c.side.league_slug = slug.into();
        c.competition_slug = slug.into();
        evidence.is_loan = p.is_on_loan();
        evidence.starts = Some(u16::from(starter));
        evidence.minutes = Some(u32::from(minutes));
        evidence.position = Some(role);
        evidence.performance = Some(MatchPerformance::from_line(&line));
        game.appearance = Some(evidence);
        p.on_match_played(&game);
    }

    fn history(p: &Player, date: NaiveDate) -> PlayerHistoryTable {
        PlayerStatisticsProjection::player_history_table(
            &p.statistics_history,
            &PlayerLiveStatsInput {
                league: &p.statistics,
                friendly: &p.friendly_statistics,
                friendly_source_slug: p.friendly_source_slug.as_deref().unwrap_or_default(),
                cups: &[],
            },
            date,
        )
    }

    fn check_loan(p: &Player, date: NaiveDate) {
        let report = Self::history(p, date);
        let row = report
            .rows
            .iter()
            .find(|r| r.row.team_slug == "borrower")
            .unwrap();
        assert!(row.row.is_loan);
        let friendly: Vec<_> = row
            .competitions
            .iter()
            .filter(|c| c.competition_kind == PlayerStatCompetitionKind::Friendly)
            .map(|c| {
                let s = &c.statistics;
                (
                    c.competition_slug.as_str(),
                    s.played,
                    s.played_subs,
                    s.conceded,
                    s.clean_sheets,
                    s.yellow_cards,
                )
            })
            .collect();
        assert_eq!(
            friendly,
            [
                ("u18", 1, 0, 0, 1, 0),
                ("u19", 0, 1, 0, 0, 1),
                ("", 1, 0, 3, 0, 0)
            ]
        );
        assert_eq!(report.totals.total_games(), 0);
        assert_eq!(p.public_appearances(date).count(), 3);
    }
}

#[test]
fn youth_and_unnamed_games_survive_squad_move_loan_return_and_rollover() {
    let mut p = build_player(PlayerPositionType::Goalkeeper, PersonAttributes::default());
    let owner = Fixture::team("owner");
    let borrower = Fixture::team("borrower");
    p.statistics_history
        .seed_initial_team(&owner, d(2026, 8, 1), false);
    p.on_loan(&owner, &borrower, 0.0, d(2026, 8, 15));
    p.contract_loan = Some(PlayerClubContract::new_loan(1_000, d(2027, 5, 1), 1, 10, 2));
    Fixture::play(&mut p, 2, "u18", true, 0, 7.0);
    p.on_intra_club_move(
        &borrower,
        &Fixture::team("academy"),
        true,
        false,
        d(2026, 9, 3),
    );
    Fixture::play(&mut p, 5, "u19", false, 1, 6.0);
    Fixture::play(&mut p, 7, "", true, 3, 5.0);
    assert_eq!(p.friendly_statistics.total_games(), 3);
    Fixture::check_loan(&p, d(2026, 9, 8));
    p.on_loan_return(&borrower, &owner, d(2026, 9, 9), LoanReturnCause::Recall);
    p.contract_loan = None;
    assert_eq!(p.friendly_statistics.total_games(), 0);
    Fixture::check_loan(&p, d(2026, 9, 10));
    p.on_season_end(Season::new(2026), &owner, d(2027, 8, 1));
    Fixture::check_loan(&p, d(2027, 9, 1));
}

#[test]
fn revised_performance_updates_one_competition_and_the_aggregate_once() {
    let mut p = build_player(PlayerPositionType::Striker, PersonAttributes::default());
    let club = Fixture::team("club");
    p.statistics_history
        .seed_initial_team(&club, d(2026, 8, 1), false);
    Fixture::play(&mut p, 2, "u18", true, 0, 6.0);
    Fixture::play(&mut p, 3, "u19", true, 0, 7.0);
    let revised = PlayerMatchEndStats::neutral(p.position().position_group(), 90, 9.0);
    for _ in 0..2 {
        p.revise_club_performance(
            "game-2",
            "u18",
            &revised,
            &MatchResultRaw::with_match_time(0),
        );
    }
    let date = d(2026, 9, 9);
    assert_eq!(p.public_appearances(date).count(), 2);
    assert_eq!(p.friendly_statistics.display_average_rating(), "8.00");
    let report = Fixture::history(&p, date);
    let lines = &report.rows[0].competitions;
    assert_eq!(lines[1].statistics.display_average_rating(), "9.00");
    assert_eq!(lines[2].statistics.display_average_rating(), "7.00");
    assert_eq!(
        (lines[1].statistics.goals, lines[2].statistics.goals),
        (1, 1)
    );
    p.on_non_senior_season_end(
        Season::new(2026),
        &club,
        &Fixture::team("final-squad"),
        d(2027, 8, 1),
    );
    assert_eq!(p.friendly_statistics.total_games(), 0);
    let report = Fixture::history(&p, d(2027, 9, 1));
    let prior = report
        .rows
        .iter()
        .find(|r| r.row.season.start_year == 2026)
        .unwrap();
    assert_eq!(prior.competitions[1].competition_slug, "u18");
    assert_eq!(prior.competitions[2].competition_slug, "u19");
}

#[test]
fn a_new_league_never_inherits_a_legacy_balance() {
    for old in [None, Some("u17")] {
        let mut p = build_player(PlayerPositionType::Striker, PersonAttributes::default());
        let club = Fixture::team("club");
        p.statistics_history
            .seed_initial_team(&club, d(2026, 8, 1), false);
        p.friendly_statistics.played = 3;
        p.friendly_source_slug = old.map(str::to_string);
        Fixture::play(&mut p, 2, "u19", true, 0, 6.0);
        let report = Fixture::history(&p, d(2026, 9, 3));
        let lines = &report.rows[0].competitions;
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].competition_slug, old.unwrap_or_default());
        assert_eq!(lines[1].statistics.played, 3);
        assert_eq!(lines[2].competition_slug, "u19");
        assert_eq!(lines[2].statistics.played, 1);
        p.on_release(&club, d(2026, 9, 4));
        p.on_free_agent_signing(&Fixture::team("new"), d(2026, 9, 6));
        let report = Fixture::history(&p, d(2026, 9, 7));
        assert_eq!(report.rows[0].competitions.len(), 1);
        assert_eq!(report.rows[1].competitions[1].statistics.played, 3);
        assert_eq!(report.rows[1].competitions[2].statistics.played, 1);
    }
}
