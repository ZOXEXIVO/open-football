use super::{CompetitionTier, ContinentalLeague, ContinentalProfile};
use chrono::Weekday;

pub const COPA_LIBERTADORES_SLUG: &str = "copa-libertadores";

#[derive(Debug, Clone, Copy, Default)]
pub struct LibertadoresProfile;

impl ContinentalProfile for LibertadoresProfile {
    const MATCH_WEEKDAYS: &'static [Weekday] = &[Weekday::Tue, Weekday::Wed, Weekday::Thu];
    const PRIZE_POOL: f64 = 300_000_000.0;
    const TIER: CompetitionTier = CompetitionTier::CopaLibertadores;
    const LABEL: &'static str = "Copa Libertadores";
}

pub type CopaLibertadores = ContinentalLeague<LibertadoresProfile>;

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use crate::continent::{CompetitionStage, ContinentalMatch, ContinentalRankings};
    use chrono::{Datelike, NaiveDate};
    use std::mem::discriminant;

    fn draw_date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2025, 9, 1).unwrap()
    }

    /// 32 distinct club ids (1..=32) — a full group-stage field.
    fn thirty_two_clubs() -> Vec<u32> {
        (1..=32).collect()
    }

    /// Resolve every tie in the current knockout round in favour of its
    /// home team (leg 1: 2-0 home; leg 2: 0-0 → aggregate 2-0) and mark all
    /// of that stage's fixtures played — exactly the state
    /// `maybe_advance_knockout` reads before drawing the next round.
    fn resolve_current_round(copa: &mut CopaLibertadores) {
        let stage = copa.current_stage;
        let pairings: Vec<(u32, u32)> = copa
            .knockout_round
            .iter()
            .map(|t| (t.home_team, t.away_team))
            .collect();
        for (home, away) in pairings {
            copa.apply_match_result(&stage, home, away, 2, 0, None); // leg 1
            copa.apply_match_result(&stage, away, home, 0, 0, None); // leg 2
        }
        let want = discriminant(&stage);
        for m in copa.matches.iter_mut() {
            if discriminant(&m.stage) == want {
                m.result.get_or_insert((1, 0));
            }
        }
    }

    #[test]
    fn every_fixture_is_midweek_except_the_saturday_final_in_any_year() {
        for year in [2026, 2027, 2028] {
            let mut copa = CopaLibertadores::new();
            copa.conduct_draw(
                &thirty_two_clubs(),
                &ContinentalRankings::new(),
                NaiveDate::from_ymd_opt(year, 8, 16).unwrap(),
            );
            copa.generate_knockout_fixtures();
            for _ in 0..3 {
                resolve_current_round(&mut copa);
                copa.maybe_advance_knockout();
            }
            assert!(matches!(copa.current_stage, CompetitionStage::Final));

            for m in &copa.matches {
                let day = m.date.weekday();
                if matches!(m.stage, CompetitionStage::Final) {
                    assert_eq!(day, Weekday::Sat, "{year}: the final is a Saturday");
                } else {
                    assert!(
                        LibertadoresProfile::MATCH_WEEKDAYS.contains(&day),
                        "{year}: {:?} fixture on a {}",
                        m.stage,
                        day
                    );
                }
            }

            // Every two-legged tie plays its return leg after the first. A
            // round is scheduled first leg, then return leg, tie by tie.
            for stage in [
                CompetitionStage::RoundOf16,
                CompetitionStage::QuarterFinals,
                CompetitionStage::SemiFinals,
            ] {
                let want = discriminant(&stage);
                let legs: Vec<&ContinentalMatch> = copa
                    .matches
                    .iter()
                    .filter(|m| discriminant(&m.stage) == want)
                    .collect();
                for pair in legs.chunks(2) {
                    let (first, ret) = (pair[0], pair[1]);
                    assert_eq!(
                        (first.home_team, first.away_team),
                        (ret.away_team, ret.home_team)
                    );
                    assert!(
                        first.date < ret.date,
                        "{year}: return leg not after the first"
                    );
                }
            }
        }
    }

    #[test]
    fn conduct_draw_creates_eight_groups_and_ninety_six_matches() {
        let mut copa = CopaLibertadores::new();
        copa.conduct_draw(
            &thirty_two_clubs(),
            &ContinentalRankings::new(),
            draw_date(),
        );

        assert_eq!(copa.groups.len(), 8);
        let group_matches = copa
            .matches
            .iter()
            .filter(|m| matches!(m.stage, CompetitionStage::GroupStage))
            .count();
        assert_eq!(group_matches, 96);
        assert!(matches!(copa.current_stage, CompetitionStage::GroupStage));
        assert_eq!(copa.season_year, 2025);
    }

    #[test]
    fn group_stage_completion_schedules_eight_r16_ties() {
        let mut copa = CopaLibertadores::new();
        copa.conduct_draw(
            &thirty_two_clubs(),
            &ContinentalRankings::new(),
            draw_date(),
        );

        // The R16 draw reads the current group standings; with mocked-complete
        // tables it yields one knockout berth pairing per group.
        copa.generate_knockout_fixtures();

        assert_eq!(copa.knockout_round.len(), 8);
        let r16_matches = copa
            .matches
            .iter()
            .filter(|m| matches!(m.stage, CompetitionStage::RoundOf16))
            .count();
        assert_eq!(r16_matches, 16);
        assert!(matches!(copa.current_stage, CompetitionStage::RoundOf16));
    }

    #[test]
    fn knockout_advances_r16_to_qf_to_sf_to_final() {
        let mut copa = CopaLibertadores::new();
        copa.conduct_draw(
            &thirty_two_clubs(),
            &ContinentalRankings::new(),
            draw_date(),
        );
        copa.generate_knockout_fixtures();

        // R16 -> QF: 8 winners draw into 4 two-legged ties.
        resolve_current_round(&mut copa);
        copa.maybe_advance_knockout();
        assert!(matches!(
            copa.current_stage,
            CompetitionStage::QuarterFinals
        ));
        assert_eq!(copa.knockout_round.len(), 4);
        assert_eq!(
            copa.matches
                .iter()
                .filter(|m| matches!(m.stage, CompetitionStage::QuarterFinals))
                .count(),
            8
        );

        // QF -> SF: 4 winners draw into 2 ties.
        resolve_current_round(&mut copa);
        copa.maybe_advance_knockout();
        assert!(matches!(copa.current_stage, CompetitionStage::SemiFinals));
        assert_eq!(copa.knockout_round.len(), 2);
        assert_eq!(
            copa.matches
                .iter()
                .filter(|m| matches!(m.stage, CompetitionStage::SemiFinals))
                .count(),
            4
        );

        // SF -> Final: 2 finalists, one match.
        resolve_current_round(&mut copa);
        copa.maybe_advance_knockout();
        assert!(matches!(copa.current_stage, CompetitionStage::Final));
        assert_eq!(copa.knockout_round.len(), 1);
        assert_eq!(
            copa.matches
                .iter()
                .filter(|m| matches!(m.stage, CompetitionStage::Final))
                .count(),
            1
        );
        // Final scheduled but not yet played → no resolved result.
        assert!(copa.final_result().is_none());
    }

    #[test]
    fn final_result_returns_winner_and_loser_after_final_recorded() {
        let mut copa = CopaLibertadores::new();
        copa.season_year = 2025;
        copa.schedule_final(&[7, 13]);
        assert!(matches!(copa.current_stage, CompetitionStage::Final));
        assert!(copa.final_result().is_none());

        // Record the final: 2-1 to the home finalist.
        copa.apply_match_result(&CompetitionStage::Final, 7, 13, 2, 1, None);
        assert_eq!(copa.final_result(), Some((7, 13)));
    }

    #[test]
    fn final_result_reads_shootout_winner_on_level_score() {
        let mut copa = CopaLibertadores::new();
        copa.schedule_final(&[7, 13]);
        // Level after extra time; the away finalist wins the shootout.
        copa.apply_match_result(&CompetitionStage::Final, 7, 13, 1, 1, Some((4, 5)));
        assert_eq!(copa.final_result(), Some((13, 7)));
    }

    #[test]
    fn undecided_tie_holds_the_next_round() {
        let mut copa = CopaLibertadores::new();
        copa.conduct_draw(
            &thirty_two_clubs(),
            &ContinentalRankings::new(),
            draw_date(),
        );
        copa.generate_knockout_fixtures();

        // Each leg is a 1-0 home win → aggregate level, no shootout → the
        // tie has no winner.
        let pairings: Vec<(u32, u32)> = copa
            .knockout_round
            .iter()
            .map(|t| (t.home_team, t.away_team))
            .collect();
        for (home, away) in pairings {
            copa.apply_match_result(&CompetitionStage::RoundOf16, home, away, 1, 0, None);
            copa.apply_match_result(&CompetitionStage::RoundOf16, away, home, 1, 0, None);
        }
        for m in copa.matches.iter_mut() {
            if matches!(m.stage, CompetitionStage::RoundOf16) {
                m.result.get_or_insert((1, 0));
            }
        }
        assert!(copa.knockout_round.iter().all(|t| t.winner.is_none()));

        copa.maybe_advance_knockout();
        // Held at R16: the QF draw must not fire while a tie is undecided.
        assert!(matches!(copa.current_stage, CompetitionStage::RoundOf16));
        assert!(
            !copa
                .matches
                .iter()
                .any(|m| matches!(m.stage, CompetitionStage::QuarterFinals))
        );
    }
}
