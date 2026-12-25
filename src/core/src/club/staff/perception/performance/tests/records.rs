use super::*;
use crate::club::player::statistics::TestDisplay;
use crate::club::player::training::observation::TrainingPlace;
use chrono::Duration;
use std::collections::HashSet;
use std::sync::Arc;

#[test]
fn chart_shirts_include_grades_from_overlapping_slices_and_exclude_future_games() {
    use PlayerPositionType::{DefenderCenter, DefenderLeft, DefenderRight, Striker};
    let day = Fixtures::at(20);
    let mut player = Fixtures::player();
    let mut row = Fixtures::game(DefenderCenter, day, 7.1, 6000);
    player.statistics.add_appearance_evidence(row.clone());
    row.position = Some(DefenderRight);
    player.friendly_statistics.add_appearance_evidence(row);
    let mut ungraded = Fixtures::game(Striker, Fixtures::at(19), 6.9, 6000);
    ungraded.performance = None;
    player.statistics.add_appearance_evidence(ungraded);
    let next = Fixtures::at(21);
    player
        .statistics
        .add_appearance_evidence(Fixtures::game(DefenderLeft, next, 7.0, 6000));
    let shirts = |date| RoleAssessment::for_chart(&player, FootballObserver::Public, date).1;
    let expected = 1 << DefenderRight as u32 | 1 << DefenderCenter as u32;
    assert_eq!(shirts(day), expected);
    assert_eq!(shirts(next), expected | 1 << DefenderLeft as u32);
    assert_eq!(shirts(day), expected);
}

impl Fixtures {
    pub(super) fn game(
        position: PlayerPositionType,
        date: NaiveDate,
        grade: f32,
        rep: u16,
    ) -> AppearanceEvidence {
        let mut player = Self::player();
        let mut line = PlayerMatchEndStats::neutral(position.position_group(), 90, grade);
        line.passes_attempted = 34;
        line.passes_completed = 27;
        match position.position_group() {
            PlayerFieldPositionGroup::Goalkeeper => {
                line.shots_faced = 5;
                line.saves = 4;
            }
            PlayerFieldPositionGroup::Defender => {
                line.pressures = 10;
                line.successful_pressures = 4;
                line.tackles = 2;
                line.interceptions = 2;
            }
            PlayerFieldPositionGroup::Midfielder => {
                line.progressive_passes = 4;
                line.key_passes = 1;
            }
            PlayerFieldPositionGroup::Forward => {
                line.shots_total = 4;
                line.shots_on_target = 2;
            }
        }
        TestDisplay::record_line(&mut player, date, position, &line);
        let mut row = player.statistics.appearance_evidence()[0].clone();
        let context = Arc::make_mut(&mut row.context);
        context.league_reputation = Some(rep);
        context.opponent_reputation = Some(rep);
        row
    }

    pub(super) fn session(
        position: PlayerPositionType,
        date: NaiveDate,
        grade: f32,
    ) -> SessionReport {
        SessionReport {
            drill: None,
            registration: 4,
            date,
            place: TrainingPlace {
                club: Some(12),
                team: Some(21),
            },
            session: match position.position_group() {
                PlayerFieldPositionGroup::Goalkeeper => TrainingType::GoalkeeperTraining,
                PlayerFieldPositionGroup::Defender => TrainingType::Defending,
                PlayerFieldPositionGroup::Midfielder => TrainingType::Passing,
                PlayerFieldPositionGroup::Forward => TrainingType::Shooting,
            },
            ordinal: 0,
            coach: 12,
            position,
            grade,
        }
    }

    pub(super) fn youth(row: &mut AppearanceEvidence) {
        let c = Arc::make_mut(&mut row.context);
        c.team_type = Some(TeamType::U18);
        c.competition = Some(AppearanceCompetition::Friendly);
        c.side.league_slug.clone_from(&c.competition_slug);
        c.team_id = Some(22);
        c.league_reputation = Some(750);
        c.opponent_reputation = Some(700);
    }
}

#[test]
fn shared_match_readings_follow_dates_corrections_and_each_coachs_own_sessions() {
    let day = Fixtures::at(28);
    let slot = PlayerPositionType::DefenderLeft;
    let mut player = TestPlayer::new(401).position(slot).on(day).build();
    for week in 0..190 {
        let date = day - Duration::weeks(week);
        Fixtures::add(&mut player, date, 6.1 + (week % 7) as f32 * 0.3, 2);
    }
    let profile = CoachProfile::neutral();
    let public = FootballObserver::Public;
    let coach = FootballObserver::Staff {
        profile: &profile,
        club: Some(12),
        team: Some(21),
    };
    let compare = |p: &Player, date, observer| {
        let groups = RoleAssessment::for_squad(p, observer, date);
        let duties = groups[slot.position_group().index()];
        for duty in MatchSamples::DUTIES {
            let individual = RoleAssessment::assess_duty(p, slot, duty, observer, date, None);
            assert_eq!(duties[duty.index()], individual);
            assert_eq!(
                RoleAssessment::read(p, slot, duty, observer, date),
                individual
            );
        }
        duties
    };
    let first = compare(&player, day, public);
    let before_training = compare(&player, day, coach);
    player
        .training_history
        .record_session(&Fixtures::session(slot, day, 19.0));
    assert_ne!(before_training, compare(&player, day, coach));
    assert_eq!(first, compare(&player, day, public));
    assert_ne!(first, compare(&player, day - Duration::weeks(1), public));
    assert_eq!(first, compare(&player, day, public));
    Fixtures::add(&mut player, day, 9.5, 6);
    assert_eq!(player.public_appearances(day).count(), 190);
    assert_ne!(first, compare(&player, day, public));
}

#[test]
fn long_careers_age_from_the_same_evidence_across_days_and_new_year() {
    let day = Fixtures::at(28);
    let slot = PlayerPositionType::DefenderLeft;
    let mut player = TestPlayer::new(401).position(slot).on(day).build();
    for week in (0..760).rev() {
        Fixtures::add(
            &mut player,
            day - Duration::weeks(week),
            6.1 + (week % 7) as f32 * 0.3,
            2,
        );
    }
    let profile = CoachProfile::neutral();
    let coach = FootballObserver::Staff {
        profile: &profile,
        club: Some(12),
        team: Some(21),
    };
    player
        .training_history
        .record_session(&Fixtures::session(slot, day + Duration::days(8), 18.0));
    for delta in [1, 8, 41, 42, 43, 180, 246, 248, 340, 800, -7, 45, 1] {
        let date = day + Duration::days(delta);
        for observer in [FootballObserver::Public, coach] {
            let grid = RoleAssessment::for_squad(&player, observer, date);
            for duty in MatchSamples::DUTIES {
                let expected =
                    RoleAssessment::assess_duty(&player, slot, duty, observer, date, None);
                let actual = RoleAssessment::read(&player, slot, duty, observer, date);
                assert_eq!(actual, grid[slot.position_group().index()][duty.index()]);
                assert_eq!(actual.latest_match, expected.latest_match);
                assert_eq!(actual.elite, expected.elite);
                for (a, b) in [
                    (actual.established, expected.established),
                    (actual.form, expected.form),
                    (actual.duty, expected.duty),
                    (actual.trend, expected.trend),
                    (actual.for_shirt(), expected.for_shirt()),
                ] {
                    assert_eq!(a.is_some(), b.is_some());
                    if let (Some(a), Some(b)) = (a, b) {
                        assert!((a.level - b.level).abs() < 0.001, "{delta}: {a:?} {b:?}");
                        assert!((a.confidence - b.confidence).abs() < 0.00001);
                    }
                }
            }
        }
    }
    assert_eq!(player.public_appearances(day).count(), 760);
    for days in [1831, 4000, 9000, 26998, 27000, 27001, 50000] {
        assert_eq!(
            RoleSamples::decay(days as f32),
            RoleSamples::factors(days as f32)
        );
    }
}

#[test]
fn a_long_placement_combines_the_clubs_own_practice_before_public_games() {
    let day = Fixtures::at(28);
    let date = day + Duration::days(5);
    let slot = PlayerPositionType::DefenderLeft;
    let duty = TacticalDuty::Defend;
    let mut player = TestPlayer::new(401).position(slot).on(day).build();
    for week in 0..120 {
        Fixtures::add(&mut player, day - Duration::weeks(week + 25), 6.7, 2);
    }
    let profile = CoachProfile::neutral();
    let coach = FootballObserver::Staff {
        profile: &profile,
        club: Some(12),
        team: Some(21),
    };
    for n in 0..16 {
        player.training_history.record_session(&Fixtures::session(
            slot,
            date - Duration::days(n),
            17.0,
        ));
    }
    let mut direct = RoleSamples::default();
    direct.practice(&player, slot, duty, coach, date);
    for row in RoleAssessment::distinct(player.public_appearances(date)) {
        direct.played(row, slot, duty, date);
    }
    let expected =
        RoleAssessment::interpret(direct, coach, player.id, Some(player.birth_date), date);
    let result = RoleAssessment::placement(&player, slot, duty, coach, date);
    let a = expected.for_shirt().unwrap();
    let b = result.for_shirt().unwrap();
    assert!((a.level - b.level).abs() < 0.001);
    assert!((a.confidence - b.confidence).abs() < 0.00001);
    assert_ne!(
        result,
        RoleAssessment::read(&player, slot, duty, coach, date)
    );
}

#[test]
fn a_cached_debut_uses_the_actual_review_date_for_the_practice_limit() {
    let day = Fixtures::at(28);
    let slot = PlayerPositionType::DefenderLeft;
    let mut debut = Fixtures::game(slot, day, 6.7, 6200);
    debut.starts = Some(0);
    debut.minutes = Some(15);
    let c = Arc::make_mut(&mut debut.context);
    c.team_type = Some(TeamType::Main);
    c.club_id = Some(12);
    c.competition = Some(AppearanceCompetition::League);
    let mut player = TestPlayer::new(401).position(slot).on(day).build();
    for week in 0..70 {
        Fixtures::add(&mut player, day - Duration::weeks(800 + week), 6.7, 2);
    }
    player.statistics.add_appearance_evidence(debut);
    let first = player
        .public_assessment
        .duty(&player, slot, TacticalDuty::Defend, day)
        .unwrap();
    assert_eq!(first.introduction_at(day + Duration::days(42)), Some(12));
    assert_eq!(first.introduction_at(day + Duration::days(43)), None);
}

#[test]
fn a_short_debut_does_not_erase_the_coachs_training_evidence() {
    let day = Fixtures::at(28);
    let duty = TacticalDuty::Defend;
    let slot = PlayerPositionType::DefenderLeft;
    let mut debut = Fixtures::game(slot, day, 6.7, 6200);
    debut.starts = Some(0);
    let c = Arc::make_mut(&mut debut.context);
    c.team_type = Some(TeamType::Main);
    c.club_id = Some(12);
    c.competition = Some(AppearanceCompetition::League);
    let sample = |minutes: u32, sessions: i64| {
        let mut s = RoleSamples::default();
        let mut row = debut.clone();
        row.minutes = Some(minutes);
        s.played(&row, slot, duty, day);
        for i in 1..=sessions {
            let report = Fixtures::session(slot, day - Duration::days(i), 12.0);
            s.trained(&report, slot, duty, day);
        }
        s.established.reading().unwrap().confidence
    };
    let training = sample(0, 20);
    assert!(training > 0.20);
    assert!(sample(5, 0) < 0.02);
    for minutes in [1, 5, 35, 45] {
        assert!(sample(minutes, 20) >= training);
    }
}

#[test]
fn a_youth_game_or_an_old_or_foreign_entry_does_not_change_the_training_limit() {
    let day = Fixtures::at(28);
    let duty = TacticalDuty::Defend;
    let slot = PlayerPositionType::DefenderLeft;
    for (team, club, days, starts) in [
        (TeamType::U18, 12, 1, 0),
        (TeamType::Main, 13, 1, 0),
        (TeamType::Main, 12, 43, 0),
        (TeamType::Main, 12, 1, 1),
    ] {
        let mut s = RoleSamples::default();
        let mut entry = Fixtures::game(slot, day - Duration::days(days), 6.7, 6200);
        let c = Arc::make_mut(&mut entry.context);
        c.club_id = Some(club);
        c.team_type = Some(team);
        c.competition = Some(AppearanceCompetition::League);
        entry.starts = Some(starts);
        entry.minutes = Some(15);
        if starts > 0 {
            let mut first = entry.clone();
            first.starts = Some(0);
            Arc::make_mut(&mut first.context).date = Some(day - Duration::days(7));
            s.played(&first, slot, duty, day);
        }
        s.played(&entry, slot, duty, day);
        let matches = s.established.weight;
        s.trained(&Fixtures::session(slot, day, 12.0), slot, duty, day);
        assert!(matches > 0.0);
        assert!((s.training_weight - 0.20 * matches).abs() < 0.001);
    }
}

#[test]
fn practice_keeps_its_supporting_share_for_an_established_player() {
    let day = Fixtures::at(28);
    let slot = PlayerPositionType::DefenderLeft;
    for (matches, expected) in [(0.0, 2.5), (0.5, 0.1), (1.0, 0.2), (4.0, 0.8), (20.0, 1.5)] {
        let mut s = RoleSamples::default();
        s.established.add(110.0, matches);
        for i in 1..=60 {
            let report = Fixtures::session(slot, day - Duration::days(i), 12.0);
            s.trained(&report, slot, TacticalDuty::Defend, day);
        }
        assert!((s.training_weight - expected).abs() < 0.001);
    }
}

#[test]
fn controlled_records_cover_each_role_and_distinct_spells() {
    use PlayerPositionType::{DefenderLeft, Goalkeeper, MidfielderCenter, Striker};
    for slot in [Goalkeeper, DefenderLeft, MidfielderCenter, Striker] {
        let mut p = TestPlayer::new(401)
            .position(slot)
            .age(17)
            .on(Fixtures::at(28))
            .build();
        for week in 0..8 {
            let date = Fixtures::at(28) - Duration::weeks(7 - week);
            let mut row = Fixtures::game(slot, date, 6.2 + week as f32 * 0.2, 7500);
            let bucket = match week {
                0..=3 => {
                    Fixtures::youth(&mut row);
                    &mut p.friendly_statistics
                }
                4 => {
                    Arc::make_mut(&mut row.context).competition =
                        Some(AppearanceCompetition::Friendly);
                    row.performance = None;
                    &mut p.friendly_statistics
                }
                5 => {
                    row.minutes = Some(22);
                    row.starts = Some(0);
                    &mut p.statistics
                }
                _ => {
                    row.is_loan = true;
                    Arc::make_mut(&mut row.context).team_id = Some(42);
                    &mut p.statistics
                }
            };
            assert!(bucket.add_appearance_evidence(row));
            let report = Fixtures::session(slot, date, 9.0 + week as f32);
            p.training_history.record_session(&report);
            p.training_history.record_session(&report);
        }
        let rows: Vec<_> = p.public_appearances(Fixtures::at(28)).collect();
        assert_eq!(rows.iter().filter(|r| r.competitive_youth()).count(), 4);
        assert_eq!(rows.iter().filter(|r| r.is_loan).count(), 2);
        assert_eq!(
            rows.iter()
                .map(|r| r.context.fixture_id.as_ref().unwrap())
                .collect::<HashSet<_>>()
                .len(),
            8
        );
        assert_eq!(p.training_history.session_reports().count(), 8);
        assert!(rows.iter().all(|r| matches!(r.minutes, Some(22 | 90))));
        assert_eq!(
            rows.iter()
                .filter_map(|r| r.performance?.rating)
                .filter(|g| (6.0..8.0).contains(g))
                .count(),
            7
        );
    }
}
