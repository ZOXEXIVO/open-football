use super::*;
use crate::club::player::events::{MatchOutcome, MatchParticipation};
use crate::club::player::mind::CareerArc;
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
            underuse: false,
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
fn placement_l13() {
    for can_recall in [true, false] {
        let mut p = Spell::briefed(DefenderRight);
        let mut call = Spell::call(&p, 42, 0.4);
        call.underuse = true;
        call.can_recall = can_recall;
        p.receive_loan_contact(call);
        assert_eq!(Spell::step(&p), Intervention::AskForMinutes);
        assert!(!p.recall_after_review());
        p.placement_mut().unwrap().opportunities.eligible = 5;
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
