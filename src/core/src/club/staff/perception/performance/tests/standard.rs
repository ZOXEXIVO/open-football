use super::*;
use crate::club::player::statistics::TestDisplay;
use crate::club::staff::perception::AbilityEstimator;
use PlayerPositionType::{DefenderCenter, DefenderLeft, Goalkeeper, MidfielderCenter, Striker};
use chrono::Duration;
use std::sync::Arc;

impl Fixtures {
    pub(super) fn single(r: &AppearanceEvidence) -> RoleAssessment {
        let slot = r.position.unwrap();
        RoleAssessment::fixture(
            401,
            r,
            slot,
            TacticalDuty::for_shirt(slot, None),
            FootballObserver::Public,
            Self::at(28),
        )
    }
}

#[test]
fn historical_level_ignores_employer_and_engine_aggregate() {
    let mut r = Fixtures::game(DefenderLeft, Fixtures::at(28), 6.7, 6200);
    let at_home = Fixtures::single(&r);
    Arc::make_mut(&mut r.context).standard = Some(0.98);
    Arc::make_mut(&mut r.context).club_id = Some(555);
    assert_eq!(at_home, Fixtures::single(&r));
    Arc::make_mut(&mut r.context).opponent_reputation = Some(9400);
    let league = Fixtures::single(&r).for_shirt().unwrap();
    assert!(league.level > at_home.for_shirt().unwrap().level);
    Arc::make_mut(&mut r.context).competition = Some(AppearanceCompetition::DomesticCup);
    assert!(Fixtures::single(&r).for_shirt().unwrap().level > league.level);
    let c = Arc::make_mut(&mut r.context);
    c.opponent_reputation = None;
    c.league_reputation = None;
    let missing = Fixtures::single(&r).for_shirt().unwrap();
    assert!(missing.confidence < league.confidence && missing.level < league.level);
}

#[test]
fn role_actions_separate_equal_grades_without_manufacturing_an_opportunity() {
    for slot in [Goalkeeper, DefenderLeft, MidfielderCenter, Striker] {
        let mut r = Fixtures::game(slot, Fixtures::at(28), 6.7, 7700);
        let before = Fixtures::single(&r);
        let s = r.performance.as_mut().unwrap();
        match slot {
            Goalkeeper => s.saves = [5, 5],
            DefenderLeft => s.pressures = [9, 10],
            MidfielderCenter => s.chances_created = 5,
            Striker => {
                s.goals = 2;
                s.shots = [4, 4];
            }
            _ => unreachable!(),
        }
        let after = Fixtures::single(&r);
        assert!(after.for_shirt().unwrap().level > before.for_shirt().unwrap().level);
        assert!(after.for_shirt().unwrap().confidence <= 0.20);
        r.performance = Some(MatchPerformance::from_line(&PlayerMatchEndStats::neutral(
            slot.position_group(),
            90,
            0.0,
        )));
        assert!(Fixtures::single(&r).for_shirt().is_none());
    }
}

#[test]
fn minutes_youth_leagues_friendlies_and_training_have_distinct_weight() {
    let day = Fixtures::at(28);
    let mut r = Fixtures::game(Striker, day, 7.1, 7700);
    let senior = Fixtures::single(&r).for_shirt().unwrap();
    r.minutes = Some(4);
    assert!(Fixtures::single(&r).for_shirt().unwrap().confidence < senior.confidence / 10.0);
    r.minutes = Some(90);
    Fixtures::youth(&mut r);
    let youth = Fixtures::single(&r).for_shirt().unwrap();
    assert!(youth.level < senior.level && youth.confidence < senior.confidence);
    Arc::make_mut(&mut r.context).team_type = Some(TeamType::Second);
    Arc::make_mut(&mut r.context).competition = Some(AppearanceCompetition::League);
    assert_eq!(Fixtures::single(&r).for_shirt().unwrap().level, youth.level);
    Arc::make_mut(&mut r.context).competition = Some(AppearanceCompetition::Friendly);
    assert!(Fixtures::single(&r).for_shirt().unwrap().confidence < youth.confidence);
    let mut p = TestPlayer::new(401).position(Striker).on(day).build();
    r.performance = None;
    Arc::make_mut(&mut r.context).date = None;
    p.statistics.add_appearance_evidence(r);
    assert!(AbilityEstimator::on(&p, day).for_shirt().is_none());
    p.statistics
        .add_appearance_evidence(Fixtures::game(Striker, day, 7.1, 7700));
    let profile = CoachProfile::neutral();
    let read = |p: &Player| {
        RoleAssessment::read(
            p,
            Striker,
            TacticalDuty::Attack,
            FootballObserver::Staff {
                profile: &profile,
                club: Some(12),
                team: Some(21),
            },
            day,
        )
        .for_shirt()
        .unwrap()
    };
    let before = read(&p);
    for i in 0..32 {
        p.training_history.record_session(&Fixtures::session(
            Striker,
            day - Duration::days(i),
            4.0,
        ));
    }
    let after = read(&p);
    assert!(after.level < before.level && after.level > before.level - 22.0);
    assert!(after.confidence < 0.3);
}

#[test]
fn prepared_and_direct_secondary_roles_share_the_same_live_fixture() {
    let day = Fixtures::at(28);
    let mut p = TestPlayer::new(401).position(Striker).on(day).build();
    let r = Fixtures::game(DefenderCenter, day, 7.1, 6500);
    p.statistics.add_appearance_evidence(r.clone());
    p.friendly_statistics.add_appearance_evidence(r.clone());
    let future = Fixtures::game(DefenderLeft, day.succ_opt().unwrap(), 5.3, 7000);
    let duty = TacticalDuty::Defend;
    let read = RoleAssessment::read(&p, DefenderLeft, duty, FootballObserver::Public, day);
    assert_eq!(Fixtures::single(&r), read);
    let campaign = RoleAssessment::campaign(&p, &[&r, &r, &future], DefenderLeft, day);
    for role in [
        TacticalDuty::Defend,
        TacticalDuty::Support,
        TacticalDuty::Attack,
    ] {
        assert_eq!(
            campaign[role.index()],
            RoleAssessment::read(&p, DefenderLeft, role, FootballObserver::Public, day)
        );
    }
    let group = DefenderLeft.position_group();
    assert_eq!(
        RoleAssessment::for_squad(&p, FootballObserver::Public, day)[group.index()][duty.index()],
        read
    );
    let cache = AbilityEstimator::roles(&p, day).unwrap();
    assert_eq!(cache[0].1[duty.index()], read);
    let clone = p.clone();
    p.statistics
        .add_appearance_evidence(Fixtures::game(DefenderCenter, day, 5.3, 6500));
    assert_ne!(
        AbilityEstimator::roles(&p, day).unwrap()[0].1[duty.index()],
        read
    );
    assert_eq!(
        AbilityEstimator::roles(&clone, day).unwrap()[0].1[duty.index()],
        read
    );
}

#[test]
fn sample_campaigns_span_weak_regular_and_elite_football() {
    let day = Fixtures::at(28);
    let values = [48, 105, 182].map(|level| {
        let mut p = Fixtures::player();
        TestDisplay::at_level(&mut p, day, level);
        AbilityEstimator::level_on(&p, day)
    });
    assert!(
        values[0] < 60 && (95..115).contains(&values[1]) && values[2] >= 170,
        "{values:?}"
    );
}
