use super::cohorts::{Place, Snapshot};
use super::report::Rate;
use super::{Report, Witness};
use chrono::{Duration, NaiveDate};
use simulator_core::club::player::happiness::Arrival;
use simulator_core::club::player::mind::observation::{CareerObserver, CareerReading};
use simulator_core::club::player::model::registration::LoanSpellId;
use simulator_core::shared::fullname::FullName;
use simulator_core::transfers::deal::future::{LoanPurchase, PurchaseId, PurchaseState};
use simulator_core::{
    PersonAttributes, Player, PlayerAttributes, PlayerBuilder, PlayerPosition, PlayerPositionType,
    PlayerPositions, PlayerSkills,
};

struct Case;
impl Case {
    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()
    }
    fn player() -> Player {
        PlayerBuilder::new()
            .id(1)
            .country_id(1)
            .full_name(FullName::new("David".into(), "Larsen".into()))
            .birth_date(NaiveDate::from_ymd_opt(2006, 3, 7).unwrap())
            .attributes(PersonAttributes::default())
            .player_attributes(PlayerAttributes::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::Goalkeeper,
                    level: 18,
                }],
            })
            .skills(PlayerSkills::default())
            .build()
            .unwrap()
    }
    fn observe(r: &mut Report, p: &Player, days: u32) {
        let date = Self::date() + Duration::days(i64::from(days));
        r.observe_player(
            p,
            Snapshot::take(p, Place::default(), date),
            date,
            days,
            false,
        );
    }
    fn reading(registration: u32, club: u32) -> CareerReading {
        CareerReading {
            date: Self::date(),
            player: 1,
            registration,
            club: Some(club),
            leading: None,
            objective: None,
        }
    }
    fn disputed_advice(p: &mut Player) {
        use simulator_core::club::player::development::SkillKey;
        use simulator_core::club::player::model::assurance::AssuranceSource;
        use simulator_core::club::player::model::coaching::{
            Advice, CoachingPlan, Feedback, Reply, WorkRecord,
        };
        use simulator_core::club::player::model::settlement::{AssuranceId, AssuranceSubject};
        let day = Self::date();
        let review = day + Duration::days(42);
        p.decision_history.coaching_plans.push(CoachingPlan {
            id: AssuranceId {
                registration: 1,
                player: p.id,
                speaker: Some(71),
                club: Some(2),
                spell_began: Some(day),
                subject: AssuranceSubject::Coaching,
                made_on: day,
                source: AssuranceSource::PrivateTalk,
            },
            team: 20,
            requested: true,
            focus: SkillKey::Crossing,
            position: None,
            share: 0.6,
            specialist: None,
            block: None,
            target: 4,
            review,
            reply: Reply::JointTrial,
            effort_target: 10.0,
            work: WorkRecord {
                days: 4,
                delivered: 4,
                applied: 3,
                ..Default::default()
            },
            extension: false,
            last_delay: None,
            feedback: Some(Feedback {
                reviewer: Some(97),
                day: review,
                advice: Advice::SeekPlacement,
                duty: None,
                response: -0.2,
            }),
        });
    }
    fn agreement() -> LoanPurchase {
        let date = Self::date();
        let spell = LoanSpellId {
            player: 1,
            registration: 1,
            owner: Some(1),
            borrower: 2,
            started: Some(date),
            expires: date + Duration::days(120),
        };
        LoanPurchase {
            id: PurchaseId {
                country: 3,
                negotiation: 3,
                spell,
            },
            seller_country: 1,
            borrower_country: 2,
            earliest: spell.expires,
            deadline: spell.expires + Duration::days(30),
            prior_option: None,
            asking: 250_000.0,
            speaker: Some(92),
            signed: Some(date),
            state: PurchaseState::Agreed,
            preference: Some(1.0),
            parent_opening: Some(0.1),
            borrower_shortfall: 0.0,
            injured: false,
        }
    }
}
#[test]
fn journey_a10() {
    assert!(!Report::firsthand(0, Some(90)));
    assert!(!Report::firsthand(1, Some(0)));
    assert!(Report::firsthand(1, Some(3)));
    assert!(!Report::eligible_after_bid(true, false, true));
    assert!(Report::eligible_after_bid(true, true, true));
    assert!(!Report::approved(true, false, true));
    assert!(!Report::approved(true, true, false));
    let mut r = Report::default();
    assert!(r.unique_receipt("1/2/3"));
    assert!(!r.unique_receipt("1/2/3"));
    assert!(r.unique_receipt("1/2/4"));
    r.failure(Case::date(), 1, "overlap", "teams 1 and 2".into());
    assert_eq!(r.failures, 1);
    assert_eq!(r.rows[0].0, Case::date());
}

#[test]
fn journey_a01() {
    let mut r = Report::default();
    let mut p = Case::player();
    let day = Case::date();
    p.happiness.arrival = Some(Box::new(Arrival::after_search(
        3,
        day,
        day - Duration::days(187),
        true,
        1,
        Some(12),
        0.7,
    )));
    Case::observe(&mut r, &p, 1);
    p.happiness.factors.salary_satisfaction = -2.0;
    Case::observe(&mut r, &p, 8);
    p.happiness.last_salary_negotiation = Some(day + Duration::days(15));
    Case::observe(&mut r, &p, 15);
    let moments: Vec<_> = r
        .rows
        .iter()
        .filter(|e| e.2 == "arrival_response")
        .collect();
    assert_eq!(moments.len(), 2);
    assert!(moments[0].3.contains("alternatives: 1"));
    assert!(moments[1].3.contains("days=15"));
}
#[test]
fn journey_a02() {
    let mut r = Report::default();
    let w = Witness::default();
    let day = Case::date();
    let mut p = Case::player();
    use simulator_core::TrainingType;
    use simulator_core::club::player::development::{SessionWork, SkillKey};
    use simulator_core::club::player::mind::professional::PracticeExample;
    use simulator_core::club::player::training::observation::{
        SessionAttribution, TrainingDelivery, TrainingObserver,
    };
    p.id = 257;
    p.mind.professional.examples[0] = Some(PracticeExample {
        teammate: 44,
        club: 3,
        team: 30,
        observed: day,
        first_seen: day,
        helped: None,
        breakthrough: None,
        contacts: 2,
        skill: SkillKey::Crossing,
        standard: 17,
        salience: 80,
        help: 0,
    });
    let attribution = SessionAttribution {
        place: Default::default(),
        session: TrainingType::Crossing,
        coach: 15,
        coach_quality: 0.6,
        individual: vec![],
        redirected: vec![],
    };
    w.delivered(
        &p,
        day,
        &SessionWork::default(),
        TrainingDelivery::Squad {
            attribution: &attribution,
            specialist_delivered: None,
        },
    );
    r.training(day, &w);
    assert!(r.rows[0].3.contains("partner=Some((44, 3"));
    Case::observe(&mut r, &p, 1);
    w.registered(CareerReading {
        player: 257,
        ..Case::reading(2, 7)
    });
    r.drain(day, &w);
    assert!(r.exposure.is_empty());
    assert!(
        r.rows
            .iter()
            .any(|e| e.1 == 257 && e.3.contains("registration=2"))
    );
    assert_eq!(p.statistics.total_games(), 0);
}
#[test]
fn journey_a03() {
    let mut r = Report::default();
    let w = Witness::default();
    w.reflected(Case::reading(1, 2));
    w.reflected(Case::reading(1, 2));
    r.drain(Case::date(), &w);
    let mut p = Case::player();
    Case::observe(&mut r, &p, 1);
    Case::disputed_advice(&mut p);
    Case::observe(&mut r, &p, 42);
    let assessment = r.rows.iter().find(|row| row.2 == "reviewer").unwrap();
    assert!(
        assessment.3.contains("speaker: Some(71)") && assessment.3.contains("reviewer: Some(97)")
    );
    assert!(assessment.3.contains("SeekPlacement"));
    let day = Case::date() + Duration::days(50);
    let arrival = CareerReading {
        date: day,
        ..Case::reading(2, 3)
    };
    w.registered(arrival);
    w.reflected(arrival);
    r.drain(day, &w);
    assert_eq!(r.rows.iter().filter(|e| e.2 == "review").count(), 2);
    assert!(r.rows.last().unwrap().3.contains("club=Some(3)"));
    p.happiness.official_minutes_since_join = 265;
    Case::observe(&mut r, &p, 78);
    assert_eq!(r.current[&1].minutes, 265);
}
#[test]
fn journey_a04() {
    let mut r = Report::default();
    let mut sale = Case::agreement();
    assert!(!r.market.state(&sale, 250_000.0));
    sale.state = PurchaseState::Completed(sale.earliest);
    assert!(!r.market.state(&sale, 250_000.0));
    assert!(!r.market.state(&sale, 250_000.0));
    assert_eq!(r.market.pending(), 0);
    assert_eq!(r.market.settled, 250_000.0);
    sale.state = PurchaseState::Agreed;
    assert!(r.market.state(&sale, 250_000.0));
}
#[test]
fn journey_a05() {
    let mut r = Report::default();
    let mut p = Case::player();
    Case::observe(&mut r, &p, 577);
    p.happiness.official_minutes_since_join = 45;
    Case::observe(&mut r, &p, 584);
    assert!(r.cohort.is_empty());
    assert_eq!(r.current[&1].minutes, 45);
    assert_eq!(r.rows[0].0, Case::date() + Duration::days(577));
    r.unusual(
        Case::date() + Duration::days(589),
        p.id,
        "late_case",
        1,
        "sample".into(),
    );
    assert!(r.focused(p.id));
    assert_eq!(r.rows[0].2, "entry");
    assert_eq!(r.rows[0].1, r.rows.last().unwrap().1);
}
#[test]
fn journey_a06() {
    let mut r = Report::default();
    assert_eq!(Rate::default().per_hundred(), None);
    for hit in [true, false, false, false] {
        r.rate("request", "high_need", hit);
    }
    assert_eq!(
        r.rates[&("request", "high_need".to_owned())].per_hundred(),
        Some(25.0)
    );
}
#[test]
fn journey_a07() {
    let mut r = Report::default();
    r.trace_loan_outcome(1, 2, Case::date(), true, "returned", 0, false);
    assert!(r.rates.is_empty());
    for _ in 0..2 {
        r.trace_loan_outcome(1, 2, Case::date(), true, "returned", 360, true);
    }
    r.trace_loan_outcome(1, 3, Case::date(), true, "sold", 0, true);
    assert_eq!(r.rates[&("returned", "supported".to_owned())].base, 2);
    assert_eq!(r.rates[&("parent_minutes", "supported".to_owned())].base, 1);
}
#[test]
fn journey_a08() {
    let mut r = Report::default();
    r.scout_coverage(Case::date(), 1, true, false, true, false, false);
    r.scout_coverage(Case::date(), 2, true, true, false, false, false);
    r.scout_coverage(Case::date(), 3, true, true, true, true, false);
    r.scout_coverage(Case::date(), 4, false, true, true, true, true);
    assert_eq!(r.flagged.len(), 1);
    assert!(r.flagged.contains(&3));
    assert_eq!(r.failures, 0);
}
#[test]
fn journey_a09() {
    let mut r = Report::default();
    let mut sale = Case::agreement();
    sale.state = PurchaseState::Waiting {
        returned: sale.earliest,
        registration: 2,
    };
    assert!(!r.market.state(&sale, 250_000.0));
    assert_eq!(r.market.pending(), 1);
    assert_eq!(r.market.settled, 0.0);
    assert_eq!(r.market.reserved, 250_000.0);
}
#[test]
fn journey_a11() {
    let mut r = Report::default();
    r.unusual(
        Case::date(),
        1,
        "division_drop",
        3,
        "starter, improved terms".into(),
    );
    assert_eq!(r.failures, 0);
    assert!(r.flagged.contains(&1));
    assert_eq!(r.rows[0].2, "division_drop");
    let mut p = Case::player();
    for id in (1..=8).rev() {
        p.id = id;
        Case::observe(&mut r, &p, 1);
    }
    use std::env::temp_dir;
    use std::fs::{create_dir_all, read_to_string, remove_dir, remove_file};
    use std::process::id;
    let folder = temp_dir().join(format!("journey-a11-{}", id()));
    create_dir_all(&folder).unwrap();
    r.samples(&folder, 17, Case::date());
    let sample = folder.join("samples.tsv");
    let line = read_to_string(&sample).unwrap();
    assert!(line.contains("division_drop\t1\t3\t[2, 3, 4, 5, 6]\tneeds review"));
    assert!(line.contains(&format!("\t{}\t17\t1\n", Case::date())));
    remove_file(sample).unwrap();
    remove_dir(folder).unwrap();
}
#[test]
fn journey_a12() {
    let w = Witness::default();
    let mut control = Report::default();
    let mut changed = Report::default();
    let mut p = Case::player();
    Case::observe(&mut control, &p, 1);
    w.reflected(Case::reading(1, 1));
    changed.drain(Case::date(), &w);
    Case::observe(&mut changed, &p, 1);
    assert_eq!(control.current, changed.current);
    p.happiness.starts_since_join += 1;
    Case::observe(&mut changed, &p, 2);
    assert_ne!(control.current, changed.current);
}
#[test]
fn journey_a13() {
    assert!(
        Report::default()
            .market
            .balance()
            .contains("conditional=unobserved")
    );
}
#[test]
fn journey_a14() {
    let mut r = Report::default();
    let day = Case::date();
    assert!(!r.complete(day, day, true));
    r.residents.push(2_000_000_000);
    r.matches = 2;
    assert!(!r.complete(day, day, true));
    r.lines = 50;
    r.sessions = 1;
    assert!(!r.complete(day, day, true));
    r.scored = 1;
    assert!(r.complete(day, day, true));
    assert!(!r.complete(day, day.succ_opt().unwrap(), true));
    assert!(!r.complete(day, day, false));
    r.missing_games = 1;
    assert!(!r.complete(day, day, true));
}

#[test]
fn journey_a06_a_withdrawn_request_is_still_a_response() {
    use simulator_core::PlayerStatusType;

    let mut report = Report::default();
    let mut player = Case::player();
    let day = Case::date();
    player.happiness.arrival = Some(Box::new(Arrival::after_search(
        606,
        day,
        day - Duration::days(1),
        true,
        1,
        Some(1667),
        0.14,
    )));
    Case::observe(&mut report, &player, 1);
    assert!(report.arrivals[&player.id].unanswered_shortfall(292, 31.66));

    player
        .statuses
        .add(day + Duration::days(159), PlayerStatusType::Req);
    Case::observe(&mut report, &player, 159);
    player.statuses.remove(PlayerStatusType::Req);
    Case::observe(&mut report, &player, 292);
    assert!(!report.arrivals[&player.id].unanswered_shortfall(292, 31.66));
}

#[test]
fn journey_a03_tracks_new_plans_when_the_history_is_full() {
    let mut report = Report::default();
    let mut player = Case::player();
    Case::disputed_advice(&mut player);
    let plans = &mut player.decision_history.coaching_plans;
    let mut current = plans[0];
    current.feedback = None;
    for offset in 1..8 {
        current.id.made_on = Case::date() + Duration::days(offset * 7);
        plans.push(current);
    }
    Case::observe(&mut report, &player, 50);
    let plans = &mut player.decision_history.coaching_plans;
    plans.remove(0);
    current.id.made_on = Case::date() + Duration::days(56);
    plans.push(current);
    Case::observe(&mut report, &player, 57);
    Case::observe(&mut report, &player, 64);
    assert_eq!(report.rows.iter().filter(|e| e.2 == "coaching").count(), 1);
}
