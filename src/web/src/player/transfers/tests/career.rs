use super::*;
use crate::I18nManager;
use crate::player::career::CareerNotes;
use chrono::Duration;
use core::club::player::development::SkillKey;
use core::club::player::happiness::Arrival;
use core::club::player::mind::GoalKind;
use core::club::player::mind::objective::{Action, Measure, Objective};
use core::club::player::mind::professional::PracticeExample;
use core::club::player::model::assurance::AssuranceSource;
use core::club::player::model::coaching::{Advice, CoachingPlan, Feedback, Reply, WorkRecord};
use core::club::player::model::registration::LoanSpellId;
use core::club::player::model::settlement::{AssuranceId, AssuranceSubject};
use core::r#match::squad::selection::TacticalDuty;
use core::transfers::deal::future::{LoanPurchase, PurchaseEnd, PurchaseId, PurchaseState};
use core::transfers::deal::{TransferNegotiation, TransferOffer};
use core::transfers::pipeline::ReportBasis;

const LANGS: [&str; 9] = ["en", "ru", "es", "pt", "fr", "de", "tr", "zh", "ja"];

#[test]
fn profile_w01() {
    let mut world = monitoring_world();
    let day = observation_date(10);
    let player = &mut world.free_agents[0];
    player.happiness.arrival = Some(Box::new(Arrival::after_search(
        11,
        day,
        day - Duration::days(170),
        true,
        0,
        None,
        0.8,
    )));
    player.mind.career.objective = Some(Objective {
        reason: GoalKind::PlayFirstTeamFootball,
        plan: None,
        club: 11,
        action: Action::Compete,
        measure: Measure::Minutes,
        baseline: 0,
        progress: 37,
        target: 120,
        chosen: day,
        review: observation_date(28),
        fallback: None,
        strength: 0.8,
    });
    let translations = I18nManager::new();
    for lang in LANGS {
        let tr = translations.for_lang(lang);
        let rows = CareerNotes::aims(&world.free_agents[0], &world, &tr);
        assert!(
            rows[1].contains("37/120") && rows[1].contains(&tr.format_date(observation_date(28)))
        );
        assert!(rows[2].contains("Amkar"));
        assert!(!rows.join("").contains(['{', '}']));
    }
    world.free_agents[0]
        .happiness
        .arrival
        .as_mut()
        .unwrap()
        .unemployed_since = None;
    assert_eq!(
        CareerNotes::aims(&world.free_agents[0], &world, &translations.for_lang("en")).len(),
        2
    );
}
#[test]
fn profile_w02() {
    let mut world = monitoring_world();
    let day = observation_date(10);
    world.free_agents[0].mind.professional.examples[0] = Some(PracticeExample {
        teammate: 2,
        club: 11,
        team: 110,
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
    let p = &world.free_agents[0];
    let row = CareerNotes::aims(p, &world, &I18nManager::new().for_lang("en")).join("");
    assert!(
        row.contains("training")
            && row.contains("Amkar")
            && row.contains("Nava")
            && row.contains("Crossing")
    );
    assert_eq!(p.statistics.total_games(), 0);
}
#[test]
fn profile_w03() {
    let mut world = monitoring_world();
    let day = observation_date(10);
    let p = &mut world.free_agents[0];
    let mut plan = CoachingPlan {
        id: AssuranceId {
            registration: 1,
            player: 1,
            speaker: Some(71),
            club: Some(11),
            spell_began: None,
            subject: AssuranceSubject::Coaching,
            made_on: day,
            source: AssuranceSource::PrivateTalk,
        },
        team: 110,
        requested: true,
        focus: SkillKey::Crossing,
        position: Some(PlayerPositionType::DefenderRight),
        share: 0.2,
        specialist: None,
        block: None,
        target: 4,
        review: observation_date(17),
        reply: Reply::Decline,
        effort_target: 0.8,
        work: WorkRecord::default(),
        extension: false,
        last_delay: None,
        feedback: None,
    };
    p.decision_history.coaching_plans.push(plan);
    plan.id.made_on = observation_date(12);
    plan.reply = Reply::JointTrial;
    plan.work.delivered = 3;
    plan.feedback = Some(Feedback {
        day: observation_date(17),
        reviewer: Some(72),
        advice: Advice::ContinueTrial,
        duty: None,
        response: 0.5,
    });
    p.decision_history.coaching_plans.push(plan);
    let p = &world.free_agents[0];
    let translations = I18nManager::new();
    for lang in LANGS {
        let tr = translations.for_lang(lang);
        let rows = CareerNotes::discussions(p, &world, &tr);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.len(), CareerNotes::count(p));
        assert_eq!(rows[2].title, tr.t("career_declined"));
        assert_eq!(rows[1].title, tr.t("career_joint"));
        assert_eq!(rows[0].title, tr.t("career_continue"));
        assert!(rows[0].details.contains("3/4"));
        assert!(
            rows.iter()
                .all(|note| note.speaker.is_none() && !note.details.contains('{'))
        );
    }
}
#[test]
fn profile_w04() {
    let world = monitoring_world();
    let tr = I18nManager::new().for_lang("en");
    assert!(CareerNotes::aims(&world.free_agents[0], &world, &tr).is_empty());
    assert!(CareerNotes::discussions(&world.free_agents[0], &world, &tr).is_empty());
}
#[test]
fn profile_w05() {
    let mut world = monitoring_world();
    add_appearance_history(&mut world);
    let plan = &mut world.club_mut(11).unwrap().transfer_plan;
    let mut display = plan.appearance_interest[&1][0].evidence.clone();
    display.example.is_loan = true;
    display.example.position = Some(PlayerPositionType::Goalkeeper);
    Arc::make_mut(&mut display.example.context).opponent_team_id = Some(120);
    plan.scout_monitoring[0].basis = Some(ReportBasis {
        current: None,
        projection: None,
        fixture: None,
        advice: None,
        confidence: 0.5,
        observer: Some(101),
        date: observation_date(14),
        duty: TacticalDuty::Defend,
        reason: None,
        evidence: Some(display),
        attended: true,
        question: None,
    });
    let tr = I18nManager::new().for_lang("en");
    let row = PurchaseRow::fixture(&world, 1, 11, 101, &tr).unwrap();
    assert!(row.contains("Real Madrid") && row.contains("dinamo-st-petersburg"));
    assert!(row.contains(tr.t(PlayerPositionType::Goalkeeper.as_i18n_key())));
    assert!(PurchaseRow::fixture(&world, 1, 11, 102, &tr).is_none());
}
struct Deal;
impl Deal {
    fn with(state: PurchaseState) -> SimulatorData {
        let mut world = monitoring_world();
        let day = observation_date(1);
        let offer = TransferOffer::new(CurrencyValue::new(250_000.0, Currency::Usd), 13, day);
        let mut n =
            TransferNegotiation::new(7, 1, u32::MAX, 11, 13, offer, day, 0.5, 0.5, 19, 10.0);
        n.after_loan = Some(Box::new(LoanPurchase {
            id: PurchaseId {
                country: 1,
                negotiation: 7,
                spell: LoanSpellId {
                    player: 1,
                    registration: 1,
                    owner: Some(11),
                    borrower: 12,
                    started: None,
                    expires: observation_date(15),
                },
            },
            seller_country: 1,
            borrower_country: 1,
            earliest: observation_date(16),
            deadline: observation_date(30),
            prior_option: Some(200_000),
            asking: 250_000.0,
            speaker: None,
            signed: Some(day),
            state,
            preference: None,
            parent_opening: None,
            borrower_shortfall: 0.0,
            injured: false,
        }));
        world.continents[0].countries[0]
            .transfer_market
            .negotiations
            .insert(7, n);
        world
    }
}
#[test]
fn profile_w06() {
    let world = Deal::with(PurchaseState::Conditional);
    let translations = I18nManager::new();
    for lang in LANGS {
        let tr = translations.for_lang(lang);
        let rows = PurchaseRow::for_player(&world, 1, &tr);
        let row = &rows[0];
        assert_eq!(row.stage, tr.t("career_option"));
        assert!(row.route.contains("Amkar → Reserves First"));
        assert!(
            row.dates.contains("Dinamo St Petersburg")
                && row.dates.contains(&tr.format_date(observation_date(16)))
        );
        assert!(!row.dates.contains('{'));
    }
    assert!(
        world.continents[0].countries[0]
            .transfer_market
            .transfer_history
            .is_empty()
    );
}
#[test]
fn profile_w07() {
    let day = observation_date(18);
    for (state, key) in [
        (
            PurchaseState::Waiting {
                returned: day,
                registration: 2,
            },
            "career_waiting",
        ),
        (PurchaseState::Completed(day), "career_completed"),
        (
            PurchaseState::Cancelled(day, PurchaseEnd::Deadline),
            "career_cancelled",
        ),
    ] {
        let world = Deal::with(state);
        let tr = I18nManager::new().for_lang("en");
        let rows = PurchaseRow::for_player(&world, 1, &tr);
        assert_eq!(rows[0].stage, tr.t(key));
        assert!(rows[0].dates.contains(&tr.format_date(day)));
        if matches!(state, PurchaseState::Cancelled(..)) {
            assert!(rows[0].dates.contains(tr.t("career_expired")));
        }
    }
}
