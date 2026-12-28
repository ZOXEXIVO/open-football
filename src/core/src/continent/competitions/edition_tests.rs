use super::*;
use crate::InternationalCalendar;
use crate::continent::ContinentalRankings;
use crate::r#match::{MatchResult, Score};
use chrono::{Datelike, NaiveDate};
use rustc_hash::{FxHashMap, FxHashSet};

fn date(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 8, 15).unwrap()
}

fn draw<P: ContinentalProfile>(year: i32) -> ContinentalLeague<P> {
    let mut comp = ContinentalLeague::new();
    let clubs: Vec<_> = (1..=36).collect();
    let countries = clubs.iter().map(|&id| (id, (id - 1) % 9)).collect();
    let mut rankings = ContinentalRankings::new();
    rankings.club_rankings = clubs.iter().map(|&id| (id, (37 - id) as f32)).collect();
    assert!(
        comp.conduct_league_draw(&clubs, &countries, &rankings, date(year)),
        "{:?}",
        comp.draw_error
    );
    comp
}

fn full_phase<P: ContinentalProfile>(games: usize) {
    for year in [2024, 2026, 2027, 2032, 2040] {
        let comp = draw::<P>(year);
        assert_eq!(comp.matches.len(), 18 * games);
        assert_eq!(comp.groups.len(), 1);
        for id in 1..=36 {
            let mut opponents = FxHashSet::default();
            let mut days = Vec::new();
            let mut home = 0;
            let mut countries = FxHashMap::default();
            let mut pots = FxHashMap::default();
            for tie in &comp.matches {
                let other = if tie.home_team == id {
                    home += 1;
                    tie.away_team
                } else if tie.away_team == id {
                    tie.home_team
                } else {
                    continue;
                };
                assert!(opponents.insert(other));
                assert_ne!((other - 1) % 9, (id - 1) % 9);
                *countries.entry((other - 1) % 9).or_insert(0) += 1;
                *pots
                    .entry((other - 1) / if games == 6 { 6 } else { 9 })
                    .or_insert(0) += 1;
                assert!(P::MATCH_WEEKDAYS.contains(&tie.date.weekday()));
                assert!(InternationalCalendar::window_on(tie.date).is_none());
                days.push(tie.date);
            }
            assert_eq!(home, games / 2);
            assert_eq!(days.len(), games);
            assert!(days.windows(2).all(|d| (d[1] - d[0]).num_days() >= 6));
            assert!(countries.values().all(|n| *n <= 2));
            assert!(pots.values().all(|n| *n == if games == 6 { 1 } else { 2 }));
        }
    }
}

#[test]
fn continental_phase_observes_seed_association_and_calendar() {
    full_phase::<ChampionsProfile>(8);
    full_phase::<EuropaProfile>(8);
    full_phase::<ConferenceProfile>(6);
}

fn play_round<P: ContinentalProfile>(cup: &mut ContinentalLeague<P>) {
    let mut fixtures: Vec<_> = cup
        .matches
        .iter()
        .filter(|m| m.stage == cup.current_stage)
        .cloned()
        .collect();
    fixtures.sort_by_key(|m| m.date);
    let mut results = Vec::new();
    for m in &fixtures {
        let mut score = Score::new(m.home_team, m.away_team);
        score.increment_home_goals();
        if cup
            .knockout_round
            .iter()
            .any(|t| t.away_team == m.home_team)
        {
            score.home_shootout = 5;
            score.away_shootout = 4;
        }
        results.push(MatchResult {
            id: format!("{}-{}-{}", m.date, m.home_team, m.away_team),
            league_id: P::TIER.league_id(),
            league_slug: P::TIER.slug().into(),
            home_team_id: m.home_team,
            away_team_id: m.away_team,
            details: None,
            score,
            friendly: false,
        });
    }
    let n = fixtures.len();
    let accepted = cup.record_matchday(fixtures.clone(), results);
    assert_eq!(accepted.len(), n);
    assert!(cup.record_matchday(fixtures, accepted).is_empty());
}

fn edition<P: ContinentalProfile>(mut cup: ContinentalLeague<P>, contemporary: bool) {
    play_round(&mut cup);
    if contemporary {
        assert_eq!(cup.current_stage, CompetitionStage::RoundOf32);
        let ids: Vec<_> = cup.groups[0].rows.iter().map(|r| r.team_id).collect();
        let entrants = |cup: &ContinentalLeague<P>| {
            cup.knockout_round
                .iter()
                .flat_map(|t| [t.home_team, t.away_team])
                .collect::<FxHashSet<_>>()
        };
        assert_eq!(entrants(&cup), ids[8..24].iter().copied().collect());
        play_round(&mut cup);
        assert_eq!(entrants(&cup), ids[..16].iter().copied().collect());
    }
    for stage in [
        CompetitionStage::RoundOf16,
        CompetitionStage::QuarterFinals,
        CompetitionStage::SemiFinals,
        CompetitionStage::Final,
    ] {
        assert_eq!(cup.current_stage, stage);
        play_round(&mut cup);
    }
    assert_eq!(
        cup.matches
            .iter()
            .filter(|m| m.stage == CompetitionStage::Final)
            .count(),
        1
    );
    let (champion, runner_up) = cup.final_result().unwrap();
    assert_ne!(champion, runner_up);
    cup.start_qualifying(cup.season_year + 1);
    assert_eq!(cup.archive.len(), 1);
    assert_eq!(cup.archive[0].champion, champion);
    assert_eq!(
        cup.archive[0].rounds.len(),
        if contemporary { 5 } else { 4 }
    );
    assert!(cup.archive[0].matches.iter().all(|m| m.result.is_some()));
}

#[test]
fn continental_editions_retain_the_whole_bracket_after_redraw() {
    edition(draw::<ChampionsProfile>(2026), true);
    edition(draw::<EuropaProfile>(2026), true);
    edition(draw::<ConferenceProfile>(2026), true);
    let mut copa = CopaLibertadores::new();
    let mut legacy = ChampionsLeague::new();
    let rankings = ContinentalRankings::new();
    let clubs: Vec<_> = (1..=32).collect();
    assert!(copa.conduct_draw(&clubs, &rankings, date(2025)));
    assert!(legacy.conduct_draw(&clubs, &rankings, date(2023)));
    edition(copa, false);
    edition(legacy, false);
}

#[test]
fn incomplete_draw_and_missing_shootout_are_recoverable() {
    let mut league = ChampionsLeague::new();
    let rankings = ContinentalRankings::new();
    for n in [7, 28, 31, 33, 52] {
        assert!(!league.conduct_draw(&(1..=n).collect::<Vec<_>>(), &rankings, date(2023)));
        assert!(league.draw_error.is_some());
        assert!(league.matches.is_empty());
    }
    league.start_qualifying(2023);
    assert!(!league.apply_match_result(&CompetitionStage::Qualifying, 7, 9, 0, 0, None));
    assert!(league.qualifying_winners.is_empty());
    assert!(league.apply_match_result(&CompetitionStage::Qualifying, 7, 9, 0, 0, Some((5, 4))));
    assert_eq!(league.qualifying_winners, vec![(7, 9)]);
    league.schedule_final(&[7, 13]);
    assert!(!league.apply_match_result(&CompetitionStage::Final, 7, 13, 1, 1, Some((5, 5))));
    assert_eq!(league.final_result(), None);
    assert!(league.apply_match_result(&CompetitionStage::Final, 7, 13, 1, 1, Some((6, 5))));
    assert_eq!(league.final_result(), Some((7, 13)));
}

#[test]
fn continental_phase_rejects_an_impossible_seed_pot() {
    let mut comp = ConferenceLeague::new();
    let clubs: Vec<_> = (1..=36).collect();
    let countries = clubs.iter().map(|&id| (id, (id - 1) / 4)).collect();
    let mut rankings = ContinentalRankings::new();
    rankings.club_rankings = clubs.iter().map(|&id| (id, (37 - id) as f32)).collect();
    assert!(!comp.conduct_league_draw(&clubs, &countries, &rankings, date(2026)));
    assert!(comp.matches.is_empty());
    assert!(comp.participating_clubs.is_empty());
}

#[test]
fn continental_phase_stakes_rise_near_both_cutoffs() {
    let mut cup = draw::<ChampionsProfile>(2026);
    let mut tie = cup.matches[0].clone();
    tie.home_team = cup.groups[0].rows[7].team_id;
    tie.away_team = cup.groups[0].rows[24].team_id;
    let read = |groups: &[GroupTable]| {
        ContinentalFixture {
            tier: CompetitionTier::ChampionsLeague,
            tie: &tie,
            groups,
            knockout: &[],
        }
        .group_stakes()
    };
    let opening = read(&cup.groups);
    for row in &mut cup.groups[0].rows {
        row.played = 7;
        row.points = 9;
    }
    let final_day = read(&cup.groups);
    assert!(
        final_day.0 > opening.0 && final_day.1 > opening.1,
        "{opening:?} {final_day:?}"
    );
}
