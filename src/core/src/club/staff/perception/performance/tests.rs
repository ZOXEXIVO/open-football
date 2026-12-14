use super::*;
mod forecast;
mod records;
mod standard;
use crate::club::player::statistics::{AppearanceCompetition, AppearanceContext};
use crate::r#match::PlayerMatchEndStats;
use crate::transfers::tests::kit::{TestDate, TestPlayer};
use crate::{PlayerSkills, TeamInfo, TeamType};

struct Fixtures;

impl Fixtures {
    fn at(day: u32) -> NaiveDate {
        TestDate::on(2027, 4, day)
    }

    fn player() -> Player {
        TestPlayer::new(401).age(19).on(Self::at(1)).build()
    }

    fn add(player: &mut Player, date: NaiveDate, grade: f32, chances: u16) {
        let mut line = PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Defender, 90, grade);
        line.key_passes = chances;
        line.crosses_attempted = chances * 2;
        line.crosses_completed = chances;
        let context = AppearanceContext {
            fixture_id: Some(date.to_string().into()),
            date: Some(date),
            season: 2026,
            cup_edition: None,
            club_id: Some(12),
            team_id: Some(21),
            team_type: Some(TeamType::Main),
            national_side: None,
            side: TeamInfo {
                name: "Home".into(),
                slug: "home".into(),
                reputation: 6200,
                league_name: String::new(),
                league_slug: String::new(),
            },
            competition: Some(AppearanceCompetition::League),
            competition_slug: "league".into(),
            round: None,
            opponent_team_id: Some(31),
            opponent_reputation: Some(6100),
            league_reputation: Some(6200),
            standard: None,
        };
        player
            .statistics
            .add_appearance_evidence(AppearanceEvidence {
                context: context.into(),
                position: Some(PlayerPositionType::DefenderLeft),
                performance: Some(MatchPerformance::from_line(&line)),
                appearances: 1,
                starts: Some(1),
                minutes: Some(90),
                is_loan: false,
            });
    }

    fn read(player: &Player, duty: TacticalDuty, observer: FootballObserver<'_>) -> RoleAssessment {
        RoleAssessment::read(
            player,
            PlayerPositionType::DefenderLeft,
            duty,
            observer,
            Self::at(28),
        )
    }
}

#[test]
fn coverage_form_and_trend_follow_the_football_seen_by_that_date() {
    let mut player = Fixtures::player();
    let read = |p: &Player| Fixtures::read(p, TacticalDuty::Attack, FootballObserver::Public);
    assert_eq!(read(&player), RoleAssessment::default());
    Fixtures::add(&mut player, TestDate::on(2026, 9, 1), 6.7, 1);
    let debut = read(&player);
    assert!(debut.established.is_some() && debut.trend.is_none());
    for day in 2..12 {
        Fixtures::add(&mut player, TestDate::on(2026, 9, day), 6.7, 1);
    }
    let established = read(&player);
    assert!(established.established.unwrap().confidence > debut.established.unwrap().confidence);
    for day in 1..8 {
        Fixtures::add(&mut player, Fixtures::at(day), 8.0, 5);
    }
    let improved = read(&player);
    assert!(improved.trend.unwrap().level > 10.0 && improved.projection().is_some());
    assert!(improved.form.unwrap().level > improved.established.unwrap().level);
    let defensive = Fixtures::read(&player, TacticalDuty::Defend, FootballObserver::Public);
    assert!(defensive.established.is_some() && defensive.duty.is_none());
    for day in 24..27 {
        Fixtures::add(&mut player, Fixtures::at(day), 5.2, 0);
    }
    assert!(read(&player).form.unwrap().level < improved.form.unwrap().level);
    let decision = read(&player);
    Fixtures::add(&mut player, TestDate::on(2027, 5, 1), 9.5, 10);
    assert_eq!(read(&player), decision);
    player.skills = PlayerSkills::flat_for_ability(197);
    assert_eq!(read(&player), decision);
    player.player_attributes.current_ability = 1;
    assert_eq!(read(&player), decision);
    player.player_attributes.potential_ability = 197;
    assert_eq!(read(&player), decision);
}

#[test]
fn legacy_numeric_consumers_report_only_a_sourced_level_or_projection() {
    use crate::club::staff::perception::{AbilityEstimator, EstimationContext, PotentialEstimator};
    let mut player = Fixtures::player();
    player.positions.positions = vec![crate::PlayerPosition {
        position: PlayerPositionType::DefenderLeft,
        level: 20,
    }];
    let date = Fixtures::at(28);
    let profile = CoachProfile::neutral();
    let read = |player: &Player| {
        PotentialEstimator::estimate_from_profile(
            player,
            &profile,
            &EstimationContext::default(),
            date,
        )
    };
    assert_eq!(AbilityEstimator::observable_level(&player), 0);
    assert_eq!(read(&player).confidence, 0.0);
    Fixtures::add(&mut player, TestDate::on(2026, 9, 1), 6.4, 1);
    let earlier = AbilityEstimator::observable_level(&player);
    assert!(earlier > 0 && read(&player).estimated_potential == 0);
    for day in 2..10 {
        Fixtures::add(&mut player, TestDate::on(2026, 9, day), 6.4, 1);
    }
    let flat = AbilityEstimator::on(&player, date);
    assert!(flat.projection().is_some() && flat.supported_growth() < 0.01);
    for day in 1..10 {
        Fixtures::add(&mut player, Fixtures::at(day), 8.5, 6);
    }
    let level = AbilityEstimator::observable_level(&player);
    let forecast = read(&player);
    assert!(level > earlier && forecast.confidence > 0.0);
    assert!(
        forecast.estimated_potential >= forecast.credible_potential
            && forecast.credible_potential > 0
    );
    player.player_attributes.potential_ability = 1;
    player.skills = PlayerSkills::flat_for_ability(195);
    assert_eq!(
        read(&player).estimated_potential,
        forecast.estimated_potential
    );
    assert_eq!(AbilityEstimator::observable_level(&player), level);
}

#[test]
fn calibrated_forecasts_are_scored_against_later_football() {
    let profiles = [0.20, 0.95].map(|accuracy| CoachProfile {
        coach_seed: 418,
        judging_accuracy: accuracy,
        potential_accuracy: accuracy,
        ..CoachProfile::neutral()
    });
    let shirt = PlayerPositionType::DefenderLeft;
    let cutoff = Fixtures::at(28);
    let mut brier = [0.0_f32; 2];
    let mut squared = [0.0_f32; 2];
    let mut confidence = [0.0_f32; 2];
    for case in 0..64 {
        let mut player = TestPlayer::new(1000 + case)
            .on(cutoff)
            .position(shirt)
            .build();
        let grade = 6.5 + (case % 9) as f32 * 0.10 - 0.4;
        for days in [170, 150, 128, 28, 17, 7] {
            Fixtures::add(&mut player, cutoff - chrono::Duration::days(days), grade, 0);
        }
        let forecast = profiles.each_ref().map(|p| {
            RoleAssessment::read(
                &player,
                shirt,
                TacticalDuty::Defend,
                FootballObserver::External(p),
                cutoff,
            )
            .projection()
            .unwrap()
        });
        let next = cutoff + chrono::Duration::weeks(2);
        Fixtures::add(
            &mut player,
            next,
            grade + ((case % 3) as f32 - 1.0) * 0.05,
            0,
        );
        let held_out = player
            .public_appearances(next)
            .find(|r| r.context.date == Some(next))
            .unwrap();
        let actual = RoleAssessment::fixture(
            player.id,
            held_out,
            shirt,
            TacticalDuty::Defend,
            FootballObserver::Public,
            next,
        )
        .for_shirt()
        .unwrap()
        .level;
        for (i, prediction) in forecast.iter().enumerate() {
            let again = RoleAssessment::read(
                &player,
                shirt,
                TacticalDuty::Defend,
                FootballObserver::External(&profiles[i]),
                cutoff,
            )
            .projection()
            .unwrap();
            assert_eq!(
                *prediction, again,
                "forecast used a later result in case {case}"
            );
            let scale = 1.0 + 8.0 * (1.0 - prediction.confidence);
            let above = 1.0 / (1.0 + (-(prediction.level - 97.0) / scale).exp());
            brier[i] += (above - f32::from(actual >= 97.0)).powi(2);
            squared[i] += (prediction.level - actual).powi(2);
            confidence[i] += prediction.confidence;
        }
    }
    println!(
        "64 held-out roles, Brier {:?}, mean squared level error {:?}, mean confidence {:?}",
        brier.map(|s| s / 64.0),
        squared.map(|s| s / 64.0),
        confidence.map(|s| s / 64.0)
    );
    assert!(squared[1] < squared[0] && brier[1] < brier[0] && confidence[1] > confidence[0]);
}

#[test]
fn the_same_day_correction_replaces_a_cached_read_and_an_inherited_clone_keeps_its_source() {
    use crate::club::staff::perception::AbilityEstimator;
    let date = Fixtures::at(1);
    let mut player = TestPlayer::new(401)
        .position(PlayerPositionType::DefenderLeft)
        .on(date)
        .build();
    Fixtures::add(&mut player, date, 6.1, 0);
    let original = AbilityEstimator::on(&player, date);
    let clone = player.clone();
    Fixtures::add(&mut player, date, 8.2, 0);
    let corrected = AbilityEstimator::on(&player, date);
    assert!(corrected.for_shirt().unwrap().level > original.for_shirt().unwrap().level);
    assert_eq!(AbilityEstimator::on(&clone, date), original);
    assert_eq!(
        AbilityEstimator::on(&player, date.pred_opt().unwrap()),
        RoleAssessment::default()
    );
    player.statistics = Default::default();
    assert_eq!(
        AbilityEstimator::on(&player, date),
        RoleAssessment::default()
    );
}

#[test]
fn a_famous_shirt_cannot_establish_a_forecast_and_scouts_can_disagree_on_a_glimpse() {
    let date = Fixtures::at(1);
    let mut player = Fixtures::player();
    player.player_attributes.world_reputation = 9800;
    let mut first = CoachProfile::neutral();
    first.coach_seed = 10;
    first.judging_accuracy = 0.3;
    let mut second = first.clone();
    second.coach_seed = 82;
    let read = |player: &Player, profile: &CoachProfile| {
        RoleAssessment::read(
            player,
            PlayerPositionType::DefenderLeft,
            TacticalDuty::Attack,
            FootballObserver::External(profile),
            date,
        )
    };
    assert!(read(&player, &first).for_shirt().is_none());
    Fixtures::add(&mut player, date, 7.7, 3);
    let a = read(&player, &first);
    let b = read(&player, &second);
    assert!(a.projection().is_none() && b.projection().is_none());
    let a = a.for_shirt().unwrap();
    let b = b.for_shirt().unwrap();
    assert!(a.confidence < 0.35 && b.confidence < 0.35);
    assert_ne!(a.level, b.level);
}
