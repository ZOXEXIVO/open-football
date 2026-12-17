use super::*;
use crate::club::player::events::{MatchOutcome, MatchParticipation};
use crate::club::player::mind::CareerArc;
use crate::club::player::mind::objective::Action;
use crate::club::player::statistics::TestDisplay;
use crate::club::player::training::observation::TrainingPlace;
use crate::club::player::training::{DrillReport, SessionReport};
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::r#match::PlayerMatchEndStats;
use crate::transfers::tests::kit::{TestDate, TestPlayer};
use crate::{HappinessEventType, PlayerClubContract, PlayerSquadStatus, TeamType, TrainingType};
use PlayerPositionType::*;
use std::sync::Arc;

struct Spell;

impl Spell {
    fn day(n: i64) -> NaiveDate {
        TestDate::today() + Duration::days(n)
    }

    fn loan(role: PlayerPositionType, days: i64) -> Player {
        let mut p = TestPlayer::new(1)
            .position(role)
            .age(if role == Goalkeeper { 31 } else { 20 })
            .ability(115)
            .skills_match_ability()
            .fit()
            .build();
        p.attributes.ambition = 16.0;
        let mut contract = PlayerClubContract::new_loan(34_000, Self::day(days), 1, 10, 7)
            .starting_on(Self::day(0));
        contract.loan_playing_time = Some(BorrowerPlayingTime {
            position: role,
            position_slot: 0,
            share: 0.35,
            status: PlayerSquadStatus::FirstTeamSquadRotation,
        });
        p.contract_loan = Some(contract);
        p
    }

    fn open(role: PlayerPositionType) -> Player {
        let mut p = Self::loan(role, if role == Goalkeeper { 84 } else { 365 });
        let mut brief = LoanBrief::read(&p, 0.9, 0.48);
        brief.purpose = Some(LoanOutReason::DevelopmentPathway);
        p.open_placement(brief, 7, Self::day(0));
        p
    }

    fn call(p: &Player, n: i64, share: f32) -> Contact {
        Contact {
            id: p.loan_spell_id(7).unwrap(),
            date: Self::day(n),
            speaker: 53,
            borrower: Some(67),
            share,
            visited: None,
            report: None,
            can_recall: false,
            role: Some(HomeRole {
                position: p.position(),
                slot: 0,
                fixture: Self::day(n + 1),
                share,
                away_share: 0.0,
            }),
            willing: true,
            support: None,
            delivered: true,
            arrange_visit: true,
        }
    }

    fn briefed(role: PlayerPositionType) -> Player {
        let mut p = Self::open(role);
        p.receive_loan_contact(Self::call(&p, 1, 0.4));
        p
    }

    fn train(p: &mut Player) {
        let mut work = SessionWork::default();
        work.practise(p.placement().unwrap().focus, 0.15);
        for n in 29..=36 {
            let session = SessionReport {
                drill: Some(DrillReport {
                    effort: 13.0,
                    execution: 12.0,
                    focus: 15.0,
                }),
                date: Self::day(n),
                registration: p.registration,
                place: TrainingPlace {
                    club: Some(7),
                    team: Some(70),
                },
                session: TrainingType::Crossing,
                ordinal: 0,
                coach: 67,
                position: p.position(),
                grade: 11.0,
            };
            p.attended_work(&session, &work);
            p.attended_work(&session, &work);
        }
    }

    fn play(
        p: &mut Player,
        role: PlayerPositionType,
        n: i64,
        rating: f32,
        minutes: u16,
        met: bool,
    ) {
        let mut stats = PlayerMatchEndStats::neutral(role.position_group(), minutes, rating);
        if met {
            stats.tackles = 5;
            stats.passes_completed = 25;
            stats.passes_attempted = 27;
            stats.shots_faced = 3;
            stats.saves = 3;
        }
        let date = Self::day(n);
        let mut sheet = Self::loan(role, 365);
        TestDisplay::record_for_team(&mut sheet, date, role, &stats, TeamType::Main);
        let mut row = sheet
            .statistics
            .appearance_evidence()
            .last()
            .unwrap()
            .clone();
        let ctx = Arc::make_mut(&mut row.context);
        let club = if p.is_on_loan() { 7 } else { 1 };
        ctx.club_id = Some(club);
        ctx.opponent_reputation = Some(8500);
        p.observe_loan_role_fixture(ctx, true, Some((true, minutes)));
        let game = MatchOutcome {
            appearance: Some(row),
            stats: &stats,
            effective_rating: rating,
            participation: MatchParticipation::Starter,
            is_friendly: false,
            is_cup: false,
            competition_slug: "league",
            is_motm: false,
            team_goals_for: 0,
            team_goals_against: 2,
            league_weight: 1.0,
            world_weight: 1.0,
            is_derby: false,
            team_won: false,
            team_lost: true,
            is_continental: false,
            opponent_team_id: Some(999),
            opponent_club_id: None,
            played_for: None,
            club_id: club,
            team_id: 70,
            standard_of_football: 0.52,
            penalties_saved: 0,
            penalties_missed: 0,
            slot: Some(role),
            won_tie: false,
            match_season_year: 0,
            date,
        };
        p.record_placement_game(&game);
        p.record_placement_game(&game);
    }

    fn run(p: &mut Player, role: PlayerPositionType) {
        for i in 1..=8 {
            Self::play(p, role, i * 5, 6.6, 90, true);
        }
    }

    fn review(p: &mut Player, share: f32) -> LoanAssessment {
        let mut call = Self::call(p, 42, share);
        call.report = Some(p.placement().unwrap().practice);
        p.receive_loan_contact(call);
        p.placement().unwrap().assess(Self::day(42), false)
    }

    fn finish(p: &mut Player, share: f32) {
        let date = Self::day(43);
        p.close_loan_evidence(7, date);
        p.close_loan_evidence(7, date);
        p.contract_loan = None;
        p.begin_registration();
        p.review_parent_opening(1, share, 0.75, date);
    }

    fn step(p: &Player) -> Intervention {
        p.placement().unwrap().parent.intervention.unwrap()
    }
}

#[test]
fn a_funded_placement_supports_extension_only_while_the_job_is_real() {
    let mut p = Spell::open(DefenderLeft);
    p.mind.career.history.unresolved = Some(Spell::day(-180));
    p.mind.career.history.waiting_days = 180;
    assert!(p.extension_supported(Spell::day(1)));
    p.placement_mut().unwrap().opportunities.eligible = 10;
    assert!(!p.extension_supported(Spell::day(110)));
    let usage = &mut p.placement_mut().unwrap().opportunities;
    usage.starts = 6;
    usage.minutes = 510;
    assert!(p.extension_supported(Spell::day(110)));
    assert!(!p.extension_supported(Spell::day(365)));
}

#[test]
fn placement_l01() {
    let p = Spell::briefed(MidfielderCenter);
    let mut q = p.clone();
    q.placement_mut().unwrap().home = 0.48;
    let loan = p.placement().unwrap();
    assert_eq!(loan.aim, LoanAim::Return);
    assert!(loan.challenge() > q.placement().unwrap().challenge());
    let mut work = SessionWork::default();
    work.practise(SkillKey::Passing, 0.1);
    assert!(
        p.approaching_review(Spell::day(35), &work) > q.approaching_review(Spell::day(35), &work)
    );
}

#[test]
fn placement_l02() {
    let p = Spell::briefed(DefenderLeft);
    let role = p
        .contract_loan
        .as_ref()
        .unwrap()
        .loan_playing_time
        .as_ref()
        .unwrap();
    assert_eq!(role.share, 0.35);
    assert!(p.mind.career.anchors.summit.is_none());
    assert!(p.loan_involvement(Spell::day(39)).is_none());
    assert!(p.promises.is_empty());
}

#[test]
fn placement_l03() {
    let mut p = Spell::loan(DefenderLeft, 300);
    let mut q = p.clone();
    let mut brief = LoanBrief::read(&p, 0.8, 0.32);
    brief.regular = true;
    p.open_placement(brief, 7, Spell::day(0));
    brief.regular = false;
    q.open_placement(brief, 7, Spell::day(0));
    assert_eq!(p.placement().unwrap().aim, LoanAim::Rebuild);
    assert!(p.placement().unwrap().challenge() > q.placement().unwrap().challenge());
}

#[test]
fn placement_l04() {
    let mut p = Spell::loan(DefenderLeft, 270);
    p.mind.career.football.closed_on = Some(Spell::day(-2));
    p.open_placement(LoanBrief::read(&p, 0.8, 0.4), 7, Spell::day(0));
    p.receive_loan_contact(Spell::call(&p, 1, 0.0));
    assert_eq!(p.placement().unwrap().aim, LoanAim::FindEmployer);
    assert_eq!(Spell::review(&mut p, 0.1).prefers, LoanRoute::Permanent);
}

#[test]
fn placement_l05() {
    let mut p = Spell::briefed(Goalkeeper);
    assert_eq!(p.placement().unwrap().aim, LoanAim::Cover);
    Spell::run(&mut p, Goalkeeper);
    let result = Spell::review(&mut p, 0.1);
    assert_eq!(result.prefers, LoanRoute::Permanent);
    assert!(result.proven() && !result.underused);
}

#[test]
fn placement_l06() {
    let mut p = Spell::briefed(DefenderRight);
    let dream = p.mind.career.anchors.dream;
    Spell::run(&mut p, DefenderRight);
    Spell::review(&mut p, 0.05);
    assert_eq!(p.placement().unwrap().aim, LoanAim::Stay);
    assert!(
        p.happiness
            .has_recent_event(&HappinessEventType::WantsLoanMadePermanent, 7)
    );
    assert_eq!(p.mind.career.anchors.dream, dream);
}

#[test]
fn placement_l07() {
    let p = Spell::briefed(MidfielderCenter);
    let loan = p.placement().unwrap();
    assert_eq!(
        (loan.parent.speaker, loan.parent.borrower),
        (Some(53), Some(67))
    );
    assert_eq!(loan.focus, SkillKey::Passing);
    assert_eq!(loan.review_on, Spell::day(42));
    let mut short = Spell::loan(MidfielderCenter, 30);
    short.open_placement(LoanBrief::read(&short, 0.75, 0.6), 7, Spell::day(0));
    assert_eq!(short.placement().unwrap().review_on, Spell::day(15));
}

#[test]
fn placement_review_t11() {
    let p = Spell::briefed(MidfielderCenter);
    let mut work = SessionWork::default();
    work.practise(SkillKey::Heading, 0.1);
    assert_eq!(p.approaching_review(Spell::day(41), &work), 0.0);
    work.practise(SkillKey::Passing, 0.1);
    assert!(
        p.approaching_review(Spell::day(41), &work) > p.approaching_review(Spell::day(2), &work)
    );
    assert_eq!(
        Spell::open(MidfielderCenter).approaching_review(Spell::day(41), &work),
        0.0
    );
}

#[test]
fn placement_l08() {
    let mut p = Spell::briefed(MidfielderCenter);
    Spell::train(&mut p);
    let loan = p.placement().unwrap();
    assert_eq!(loan.practice.days, 8);
    assert!(loan.assess(Spell::day(40), false).application.is_none());
    let log = Spell::review(&mut p, 0.4);
    assert!(log.application.unwrap() > 0.9 && !log.proven());
    assert_eq!(Spell::step(&p), Intervention::SeekMatchTest);
    assert!(
        p.placement()
            .unwrap()
            .assess(Spell::day(135), false)
            .application
            .is_none()
    );
}

#[test]
fn placement_l09() {
    let mut p = Spell::briefed(MidfielderCenter);
    Spell::play(&mut p, MidfielderCenter, 34, 7.3, 90, false);
    let mut call = Spell::call(&p, 42, 0.4);
    call.visited = Some(Spell::day(34));
    p.receive_loan_contact(call);
    p.receive_loan_contact(call);
    let loan = p.placement().unwrap();
    assert_eq!(loan.games.relevant, 1);
    assert_eq!(loan.opportunities.appearances, 1);
    assert_eq!(Spell::step(&p), Intervention::CorrectDuty);
    assert_eq!(loan.focus, SkillKey::FirstTouch);
}

#[test]
fn placement_l10() {
    for role in [MidfielderCenter, AttackingMidfielderCenter] {
        let mut p = Spell::open(role);
        p.placement_mut().unwrap().duty = DefensiveMidfielder;
        p.receive_loan_contact(Spell::call(&p, 1, 0.4));
        assert_eq!(Spell::step(&p), Intervention::AlignDuties);
        assert!(p.promises.is_empty() && !p.is_force_match_selection);
    }
}

#[test]
fn placement_l11() {
    let mut p = Spell::briefed(MidfielderCenter);
    Spell::train(&mut p);
    let before = p.placement().unwrap().parent.confidence;
    let trust = p.borrower_role_trust(7, Spell::day(42));
    for n in [42, 49] {
        let mut missed = Spell::call(&p, n, 0.5);
        missed.delivered = false;
        p.receive_loan_contact(missed);
    }
    let low = p.placement().unwrap().parent.confidence;
    assert!(low < before);
    assert_eq!(p.borrower_role_trust(7, Spell::day(49)), trust);
    let mut repair = Spell::call(&p, 56, 0.5);
    repair.report = Some(p.placement().unwrap().practice);
    p.receive_loan_contact(repair);
    assert!(p.placement().unwrap().parent.confidence > low);
}

#[test]
fn placement_l12() {
    let mut p = Spell::briefed(MidfielderCenter);
    Spell::train(&mut p);
    let mut call = Spell::call(&p, 42, 0.4);
    let mut sent = p.placement().unwrap().practice;
    sent.executed = 1;
    call.support = Some(63);
    call.report = Some(sent);
    p.receive_loan_contact(call);
    let loan = p.placement().unwrap();
    assert_eq!(loan.parent.partner, Some(63));
    assert!(loan.assess(Spell::day(42), false).application.unwrap() > 0.9);
}

#[test]
fn eligible_omissions_bring_reviews_forward_without_inventing_a_recall() {
    let mut p = Spell::briefed(DefenderRight);
    for n in 1..=12 {
        Spell::fixture(&mut p, 5 * n - 1, TeamType::Main, false, 0);
        Spell::fixture(&mut p, 5 * n, TeamType::Main, true, 0);
        let loan = p.placement().unwrap();
        assert_eq!(i64::from(loan.omissions), n);
        if n % 3 == 0 {
            assert!(loan.review_on <= Spell::day(5 * n));
            p.receive_loan_contact(Spell::call(&p, 5 * n, 0.4));
            assert_eq!(
                Spell::step(&p),
                match n {
                    3 => Intervention::RequestReport,
                    6 => Intervention::AskForMinutes,
                    _ => Intervention::AtExpiry,
                }
            );
            assert!(!p.recall_after_review());
        }
    }
    Spell::fixture(&mut p, 66, TeamType::Main, true, 55);
    assert_eq!(p.placement().unwrap().omissions, 0);
}

#[test]
fn placement_l13() {
    for can_recall in [true, false] {
        let mut p = Spell::briefed(DefenderRight);
        let mut call = Spell::call(&p, 42, 0.4);
        for n in 1..=6 {
            Spell::fixture(&mut p, 6 * n, TeamType::Main, true, 0);
        }
        call.can_recall = can_recall;
        p.receive_loan_contact(call);
        assert_eq!(Spell::step(&p), Intervention::AskForMinutes);
        assert!(!p.recall_after_review());
        for n in 7..=9 {
            Spell::fixture(&mut p, 7 * n, TeamType::Main, true, 0);
        }
        call.date = Spell::day(84);
        p.receive_loan_contact(call);
        assert_eq!(p.recall_after_review(), can_recall);
        if !can_recall {
            assert_eq!(Spell::step(&p), Intervention::AtExpiry);
        }
    }
}

#[test]
fn placement_l14() {
    let mut p = Spell::briefed(DefenderRight);
    let mut call = Spell::call(&p, 18, 0.15);
    call.speaker = 98;
    p.receive_loan_contact(call);
    let loan = p.placement().unwrap();
    assert_eq!(loan.parent.first_speaker, Some(53));
    assert_eq!(loan.parent.speaker, Some(98));
    assert_eq!(loan.parent.borrower, Some(67));
    assert_eq!(Spell::step(&p), Intervention::Reassess);
}

#[test]
fn placement_l15() {
    let mut p = Spell::briefed(MidfielderCenter);
    Spell::run(&mut p, MidfielderCenter);
    let mut football = p.clone();
    Spell::train(&mut p);
    let both = Spell::review(&mut p, 0.5);
    let games = Spell::review(&mut football, 0.5);
    assert!(both.score > games.score && games.proven());
    assert_eq!(both.route, LoanRoute::Audition);
    Spell::finish(&mut p, 0.52);
    assert_eq!(p.mind.career.plan.unwrap().arc, CareerArc::ClaimMyPlace);
    assert!(p.promises.is_empty());
}

#[test]
fn placement_l16() {
    let mut p = Spell::briefed(DefenderRight);
    Spell::run(&mut p, DefenderRight);
    let verdict = Spell::review(&mut p, 0.18);
    assert_eq!(verdict.route, LoanRoute::StrongerLoan);
    Spell::finish(&mut p, 0.18);
    let plan = p.mind.career.plan.unwrap();
    assert_eq!(plan.arc, CareerArc::ProveOnLoan);
    assert!(plan.band_target < plan.loan_band);
}

#[test]
fn placement_l18() {
    let mut p = Spell::briefed(DefenderRight);
    Spell::train(&mut p);
    p.placement_mut().unwrap().opportunities.eligible = 12;
    let review = Spell::review(&mut p, 0.4);
    assert!(review.underused && !review.proven());
    assert_eq!(review.route, LoanRoute::Audition);
    Spell::finish(&mut p, 0.4);
    assert_eq!(p.statistics_history.completed_loans.len(), 1);
    let frozen = p.reviewed_placement(1, Spell::day(43)).unwrap();
    assert_eq!(frozen.usage.eligible, 12);
    assert_eq!(frozen.practice.unwrap().days, 8);
}

#[test]
fn placement_l19() {
    let mut p = Spell::briefed(DefensiveMidfielder);
    Spell::run(&mut p, Striker);
    let verdict = Spell::review(&mut p, 0.4);
    assert_eq!(verdict.games.wrong_role, 8);
    assert!(!verdict.proven());
    assert_eq!(verdict.route, LoanRoute::ChangeRole);
}

#[test]
fn placement_l20() {
    let mut p = Spell::briefed(DefenderCenter);
    let mut q = p.clone();
    for n in 1..=8 {
        Spell::play(&mut p, DefenderCenter, n * 5, 6.2, 90, true);
        Spell::play(&mut q, DefenderCenter, n * 5, 6.2, 90, false);
    }
    let reliable = Spell::review(&mut p, 0.5);
    let poor = Spell::review(&mut q, 0.5);
    assert!(reliable.proven() && reliable.score > poor.score && !poor.proven());
}

#[test]
fn placement_l21() {
    let mut p = Spell::briefed(MidfielderCenter);
    Spell::play(&mut p, MidfielderCenter, 7, 9.5, 12, true);
    let log = Spell::review(&mut p, 0.5);
    assert_eq!((log.games.cameo, log.games.relevant), (1, 0));
    assert!(!log.proven());
}

#[test]
fn placement_l22() {
    let mut p = Spell::briefed(DefenderRight);
    p.player_attributes.is_injured = true;
    Spell::train(&mut p);
    let log = Spell::review(&mut p, 0.2);
    assert_eq!(log.route, LoanRoute::Restart);
    assert!(log.application.is_none() && !log.underused);
}

#[test]
fn placement_l23() {
    let mut p = Spell::briefed(DefenderRight);
    Spell::run(&mut p, DefenderRight);
    Spell::train(&mut p);
    let log = Spell::review(&mut p, 0.1);
    assert_eq!(log.at_home(0.10, true), LoanRoute::Permanent);
    assert_eq!(log.at_home(0.10, false), LoanRoute::StrongerLoan);
}

#[test]
fn placement_l24() {
    let mut p = Spell::briefed(DefenderRight);
    Spell::run(&mut p, DefenderRight);
    assert_eq!(Spell::review(&mut p, 0.6).route, LoanRoute::Audition);
    Spell::finish(&mut p, 0.05);
    let log = p.reviewed_placement(1, Spell::day(43)).unwrap();
    assert_ne!(log.route, LoanRoute::Audition);
    assert!(log.resolved.is_none() && log.audition_minutes == 0);
}

#[test]
fn placement_l25() {
    let mut p = Spell::briefed(DefenderRight);
    Spell::run(&mut p, DefenderRight);
    Spell::review(&mut p, 0.55);
    Spell::finish(&mut p, 0.5);
    let review = |p: &Player| p.reviewed_placement(1, Spell::day(43)).unwrap();
    assert!(review(&p).resolved.is_none());
    Spell::play(&mut p, MidfielderRight, 45, 7.2, 90, true);
    for n in 1..=4 {
        Spell::play(&mut p, DefenderRight, 45 + n * 7, 7.2, 90, true);
    }
    assert_eq!(review(&p).audition_minutes, 360);
    assert_eq!(review(&p).resolved, Some(Spell::day(73)));
    assert!(p.mind.career.plan.is_none());
}

impl Spell {
    fn signed() -> Player {
        let mut p = Self::loan(DefenderRight, 365);
        let contract = p.contract_loan.as_mut().unwrap();
        contract.loan_min_appearances = Some(10);
        contract.loan_expected_fixtures = Some(10);
        contract.loan_playing_time.as_mut().unwrap().share = 0.6;
        p.open_placement(LoanBrief::read(&p, 0.9, 0.48), 7, Self::day(0));
        p.receive_loan_contact(Self::call(&p, 1, 0.5));
        p
    }

    fn fixture(p: &mut Player, day: i64, side: TeamType, eligible: bool, minutes: u16) {
        use crate::club::player::statistics::AppearanceCompetition;
        let mut sheet = Self::loan(DefenderRight, 365);
        let stats = PlayerMatchEndStats::neutral(DefenderRight.position_group(), 90, 6.8);
        TestDisplay::record_for_team(&mut sheet, Self::day(day), DefenderRight, &stats, side);
        let mut row = sheet
            .statistics
            .appearance_evidence()
            .last()
            .unwrap()
            .clone();
        let ctx = Arc::make_mut(&mut row.context);
        ctx.club_id = Some(7);
        ctx.competition = Some(AppearanceCompetition::League);
        for _ in 0..2 {
            p.observe_loan_role_fixture(
                ctx,
                eligible,
                (minutes > 0).then_some((minutes == 90, minutes)),
            );
        }
    }

    fn check_usage(p: &mut Player, day: i64, recall: bool, share: f32) {
        let mut call = Self::call(p, day, share);

        call.can_recall = recall;
        p.receive_loan_contact(call);
    }
}

#[test]
fn the_owner_follows_signed_minutes_independently_of_an_appearance_clause() {
    let mut p = Spell::signed();
    for n in 1..=10 {
        Spell::fixture(&mut p, 7 * n, TeamType::Main, true, 30);
    }
    let day = Spell::day(71);
    let assessment = p.assess_placement(day).unwrap();
    let involvement = p.loan_involvement(day).unwrap();
    assert_eq!(
        (involvement.expected_apps, involvement.actual_apps),
        (10, 10)
    );
    assert_eq!(involvement.delivery, assessment.delivery);
    let delivery = assessment.delivery.unwrap();
    assert_eq!((delivery.due, delivery.missed), (540, 240));
    assert!(assessment.underused);
    Spell::check_usage(&mut p, 71, true, 0.5);
    assert_eq!(Spell::step(&p), Intervention::AskForMinutes);
    let objective = p.mind.career.objective.unwrap();
    assert_eq!(objective.club, 7);
    assert_eq!(objective.action, Action::DiscussRole);
    assert_eq!(p.placement().unwrap().id.owner, Some(1));
    assert!(objective.review > day && !p.recall_after_review());
    for n in [11, 12] {
        Spell::fixture(&mut p, 7 * n, TeamType::Main, true, 90);
    }
    Spell::check_usage(&mut p, 85, true, 0.5);
    assert!(!p.recall_after_review());
    let mut continued = p.clone();
    Spell::fixture(&mut continued, 91, TeamType::Main, true, 0);
    Spell::check_usage(&mut continued, 92, true, 0.6);
    assert!(!continued.recall_after_review());
    assert!(continued.placement().unwrap().parent.usage_review.is_none());
    for _ in 0..2 {
        continued.close_loan_evidence(7, Spell::day(93));
    }
    let history = &continued.statistics_history.completed_loans;
    assert_eq!(history.len(), 1);
    assert!(history[0].assessment.unwrap().underused);
    for n in 13..=17 {
        Spell::fixture(&mut p, 7 * n, TeamType::Main, true, 90);
    }
    Spell::check_usage(&mut p, 120, true, 0.6);
    assert!(p.placement().unwrap().parent.usage_review.is_none());
    assert_eq!(
        p.assess_placement(Spell::day(120))
            .unwrap()
            .delivery
            .unwrap()
            .missed,
        0
    );
    assert!(!p.recall_after_review());
}

#[test]
fn discussion_requires_a_conversation_and_three_new_senior_opportunities() {
    let mut p = Spell::signed();
    for n in 1..=5 {
        Spell::fixture(&mut p, 7 * n, TeamType::Main, true, 0);
    }
    Spell::check_usage(&mut p, 36, true, 0.6);
    assert!(p.placement().unwrap().parent.usage_review.is_none());
    Spell::fixture(&mut p, 42, TeamType::Main, true, 0);
    let mut call = Spell::call(&p, 43, 0.6);
    call.delivered = false;
    p.receive_loan_contact(call);
    Spell::check_usage(&mut p, 43, true, 0.6);
    call.delivered = true;
    call.date = Spell::day(44);
    call.borrower = None;
    p.receive_loan_contact(call);
    assert!(p.placement().unwrap().parent.usage_review.is_none());
    Spell::check_usage(&mut p, 45, true, 0.6);
    for n in 7..=8 {
        Spell::fixture(&mut p, 7 * n, TeamType::Main, true, 0);
        Spell::fixture(&mut p, 7 * n + 1, TeamType::U18, true, 90);
    }
    p.statistics = Default::default();
    Spell::check_usage(&mut p, 58, true, 0.6);
    assert!(p.placement().unwrap().parent.follow_up.is_none());
    Spell::fixture(&mut p, 63, TeamType::Main, true, 0);
    for (rights, share, away, willing, expected) in [
        (true, 0.25, 0.1, true, true),
        (true, 0.249, 0.1, true, false),
        (true, 0.5, 0.5, true, false),
        (true, 0.5, 0.6, true, false),
        (true, 0.5, 0.1, false, false),
        (false, 0.5, 0.1, true, false),
    ] {
        let mut trial = p.clone();
        let mut call = Spell::call(&trial, 64, share);
        call.role.as_mut().unwrap().away_share = away;
        call.willing = willing;
        call.can_recall = rights;
        trial.receive_loan_contact(call);
        assert_eq!(trial.recall_after_review(), expected);
        let parent = trial.placement().unwrap().parent;
        assert_eq!(parent.usage_review.unwrap().date, Spell::day(45));
        assert_eq!(parent.follow_up.unwrap().date, Spell::day(64));
        assert_eq!(parent.follow_up.unwrap().willing, willing);
        trial.registration += 1;
        assert!(!trial.recall_after_review());
    }
}

#[test]
fn both_periods_need_severe_exclusion_and_unsigned_cover_is_protected() {
    for (target, total, recent, expected) in [
        (Some(0.6), 243, 0, false),
        (Some(0.6), 81, 81, false),
        (Some(0.6), 242, 80, true),
        (None, 0, 0, true),
        (None, 1, 0, false),
    ] {
        let mut p = Spell::signed();
        let loan = p.placement_mut().unwrap();
        loan.promised_share = target;
        loan.opportunities = PlayerUsage {
            eligible: 6,
            minutes: total - recent,
            appearances: u16::from(total > recent),
            tracked: true,
            ..Default::default()
        };
        Spell::check_usage(&mut p, 43, true, 0.6);
        let loan = p.placement_mut().unwrap();
        loan.opportunities.eligible += 3;
        loan.opportunities.minutes = total;
        Spell::check_usage(&mut p, 64, true, 0.6);
        assert_eq!(p.recall_after_review(), expected);
        if target.is_none() {
            p.placement_mut().unwrap().aim = LoanAim::Cover;
            assert!(!p.recall_after_review());
        }
    }
}

#[test]
fn a_senior_obligation_survives_youth_and_reserve_games_and_a_season_reset() {
    let mut p = Spell::signed();
    for n in 1..=2 {
        Spell::fixture(&mut p, n, TeamType::Main, false, 0);
    }
    Spell::fixture(&mut p, 5, TeamType::U19, true, 90);
    assert!(p.loan_usage().delivery(Some(0.6)).is_none());
    for n in 1..=6 {
        Spell::fixture(&mut p, 7 * n, TeamType::Main, true, 0);
        Spell::fixture(&mut p, 7 * n + 1, TeamType::Reserve, true, 90);
        if n == 3 {
            p.statistics = Default::default();
        }
    }
    let usage = p.loan_usage();
    assert_eq!((usage.minutes, usage.eligible), (0, 6));
    let assessment = p.assess_placement(Spell::day(45)).unwrap();
    assert_eq!(assessment.delivery.unwrap().missed, 324);
    let mut legacy = Spell::loan(DefenderRight, 365);
    legacy.contract_loan.as_mut().unwrap().loan_playing_time = None;
    legacy.open_placement(LoanBrief::read(&legacy, 0.9, 0.48), 7, Spell::day(1));
    Spell::fixture(&mut legacy, 7, TeamType::Main, true, 0);
    assert!(
        legacy
            .assess_placement(Spell::day(45))
            .unwrap()
            .delivery
            .is_none()
    );
}

#[test]
fn return_review_measures_the_home_shirt_and_keeps_an_unused_search_open() {
    let date = Spell::day(43);
    let mut p = Spell::briefed(DefenderRight);
    Spell::run(&mut p, DefenderRight);
    Spell::finish(&mut p, 0.6);
    p.review_return_objective(1, true, date);
    let aim = p.mind.career.objective.unwrap();
    assert_eq!(aim.action, Action::Compete);
    assert_eq!(aim.plan, Some(CareerArc::ClaimMyPlace));
    assert_eq!(aim.club, 1);
    assert!(aim.review > date);

    let mut p = Spell::signed();
    p.mind.career.history.unresolved = Some(Spell::day(-60));
    for n in 1..=6 {
        Spell::fixture(&mut p, n * 7, TeamType::Main, true, 0);
    }
    Spell::finish(&mut p, 0.05);
    p.review_return_objective(1, false, date);
    let history = p.mind.career.history;
    assert!(history.last_loan.unwrap().unused());
    assert_eq!(history.unresolved, Some(Spell::day(-60)));
    let aim = p.mind.career.objective.unwrap();
    assert_eq!(aim.action, Action::SeekPlacement);
    assert_eq!(aim.fallback, Some(Action::Move));
    assert!(aim.review > date);
    assert_eq!(
        p.statistics_history.completed_loans[0].spell.average_rating,
        None
    );
}

#[test]
fn two_real_deputy_games_are_judged_against_their_own_minimum() {
    for (minimum, played, missed) in [
        (Some(2), 0, true),
        (Some(2), 1, true),
        (Some(2), 2, false),
        (None, 0, false),
    ] {
        let mut p = Spell::loan(Goalkeeper, 43);
        let loan = p.contract_loan.as_mut().unwrap();
        loan.loan_min_appearances = minimum;
        loan.loan_expected_fixtures = Some(2);
        loan.loan_playing_time.as_mut().unwrap().share = 0.1;
        p.open_placement(LoanBrief::read(&p, 0.9, 0.1), 7, Spell::day(0));
        for day in 1..=2 {
            Spell::fixture(
                &mut p,
                day * 7,
                TeamType::Main,
                true,
                if day <= played { 90 } else { 0 },
            );
        }
        Spell::finish(&mut p, 0.1);
        let use_at_club = p.mind.career.history.last_loan.unwrap();
        assert_eq!(use_at_club.eligible, 2);
        assert_eq!(use_at_club.missed_promise, missed);
        assert_eq!(p.statistics_history.completed_loans.len(), 1);
    }
}

#[test]
fn the_next_search_remembers_the_borrower_who_did_not_deliver() {
    use crate::transfers::squad::development::DevelopmentCapacity;
    use crate::transfers::tests::kit::{TestClub, TestCountry};
    let date = Spell::day(43);
    let country = TestCountry::new(1)
        .clubs(vec![
            TestClub::new(1).build(),
            TestClub::new(7).build(),
            TestClub::new(8).build(),
        ])
        .build();
    let mut p = Spell::signed();
    let choices = |player: &Player| {
        DevelopmentCapacity::in_country(&country.clubs[0], &country, Some(player.id), date)
            .for_placement(player, date)
            .likely_destinations(player.position().position_group(), 100, 1, 10000, 0.0, &[])
    };
    assert_eq!(choices(&p)[0].unwrap().club, 7);
    for n in 1..=6 {
        Spell::fixture(&mut p, 7 * n, TeamType::Main, true, 20);
    }
    Spell::finish(&mut p, 0.2);
    assert_eq!(choices(&p)[0].unwrap().club, 8);
}
