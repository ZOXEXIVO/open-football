use super::recruitment_pledge::invite;
use super::*;
use crate::club::player::calculators::PlayerValueCalculator;
use crate::club::player::development::SkillKey;
use crate::club::player::mind::objective::{Action, Measure, Objective};
use crate::club::player::mind::{MindClock, MindSituation};
use crate::club::player::model::ManagerPromiseKind;
use crate::club::player::statistics::{FootballRecord, TestDisplay};
use crate::club::staff::PlannedRole;
use crate::transfers::deal::offer::{PersonalTermsOffer, PromisedSquadStatus};
use crate::transfers::deal::pitch::PitchClaim;
use crate::transfers::gate::{
    AppraisalConfig, OfferKind, OfferView, PlayerOfferAppraisal, PlayerStance,
};
use crate::{PlayerSquadStatus, PrivateTalkReason, TeamType};
use chrono::Duration;

#[test]
fn a_guest_start_reaches_development_and_market_evidence() {
    let role = PlayerPositionType::DefenderLeft;
    let mut p = build_player(role, PersonAttributes::default());
    let date = d(2026, 9, 1);
    p.birth_date = d(2007, 1, 1);
    seed_home(&mut p, "under-19", "academy");
    p.on_matchday_assigned(date, 70);
    let price_signal = |p: &Player| {
        PlayerValueCalculator::football_played_factor(FootballRecord::of(p, date).appearances)
    };
    let before = price_signal(&p);
    assert_eq!(p.development.ledger.this_season().minutes(), 0.0);
    assert_eq!(FootballRecord::of(&p, date).appearances, 0.0);
    let line = PlayerMatchEndStats::neutral(role.position_group(), 90, 8.1);
    let mut game = outcome(
        &line,
        8.1,
        false,
        false,
        false,
        false,
        1,
        0,
        MatchParticipation::Starter,
    );
    game.played_for = Some(MatchTeamRef {
        slug: "senior",
        name: "Senior",
        reputation: 5000,
        league_slug: "league",
        league_name: "League",
    });
    game.slot = Some(role);
    game.match_season_year = 2026;
    let mut sheet = p.clone();
    TestDisplay::fixture(
        &mut sheet,
        date,
        role,
        &line,
        TeamType::Main,
        "senior",
        70,
        true,
    );
    game.appearance = sheet.statistics.appearance_evidence().last().cloned();
    p.on_match_played(&game);
    assert_eq!(p.development.ledger.this_season().minutes(), 90.0);
    assert_eq!(p.statistics.total_games(), 0);
    assert_eq!(p.appearances_for_side(70, role, date), 1);
    assert_eq!(FootballRecord::of(&p, date).appearances, 1.0);
    assert!(price_signal(&p) > before);
}

fn youngster(role: PlayerPositionType) -> Player {
    let mut p = build_player(role, PersonAttributes::default());
    p.birth_date = d(2007, 1, 1);
    p
}

fn review(p: &mut Player, day: NaiveDate) -> Objective {
    p.review_objective(
        &MindSituation {
            pecking_rank: 2,
            age: 19,
            contract_days_left: 420,
            ..MindSituation::neutral()
        },
        day,
        7,
    );
    p.mind.career.objective.unwrap()
}

fn play(
    p: &mut Player,
    date: NaiveDate,
    shirt: PlayerPositionType,
    participation: MatchParticipation,
) {
    let minutes = if matches!(participation, MatchParticipation::Starter) {
        90
    } else {
        14
    };
    let mut line = PlayerMatchEndStats::neutral(shirt.position_group(), minutes, 6.1);
    if !shirt.is_goalkeeper() {
        line.crosses_attempted = 6;
    }
    let mut sheet = youngster(shirt);
    TestDisplay::record_for_team(&mut sheet, date, shirt, &line, TeamType::Main);
    let mut game = outcome(&line, 6.1, false, false, false, false, 0, 1, participation);
    game.date = date;
    game.slot = Some(shirt);
    game.appearance = sheet.statistics.appearance_evidence().last().cloned();
    p.on_match_played(&game);
}

#[test]
fn a_loan_answers_the_request_for_starts_but_not_for_a_place_at_home() {
    let date = d(2026, 9, 1);
    let role = PlayerPositionType::Goalkeeper;
    let mut p = youngster(role);
    p.mind.career.history.owner = 9;
    p.mind.career.history.unresolved = Some(date);
    let mut aim = review(&mut p, date);
    aim.club = 9;
    aim.action = Action::SeekPlacement;
    aim.measure = Measure::Starts(role);
    aim.target = 3;
    p.mind.career.objective = Some(aim);
    p.begin_registration();
    assert_eq!(p.mind.career.history.football.anywhere.unwrap().progress, 0);
    for week in [1, 1, 2, 3, 4] {
        play(
            &mut p,
            date + Duration::weeks(week),
            role,
            MatchParticipation::Starter,
        );
        assert_eq!(
            p.mind.career.history.football.anywhere.unwrap().progress,
            week.min(3) as u32
        );
    }
    let history = p.mind.career.history;
    assert_eq!(
        history.football.anywhere.unwrap().delivered,
        Some((date + Duration::weeks(3), 7))
    );
    assert_eq!(history.football.home.unwrap().progress, 0);
    assert_eq!(history.unresolved, Some(date));
    assert_eq!(count_events(&p, &HappinessEventType::SeniorDebut), 1);
    p.begin_registration();
    for week in 5..=7 {
        let line = PlayerMatchEndStats::neutral(role.position_group(), 90, 7.0);
        let mut game = outcome(
            &line,
            7.,
            false,
            false,
            false,
            false,
            0,
            0,
            MatchParticipation::Starter,
        );
        game.date = date + Duration::weeks(week);
        game.club_id = 9;
        game.slot = Some(role);
        let mut sheet = youngster(role);
        TestDisplay::record_for_team(&mut sheet, game.date, role, &line, TeamType::Main);
        game.appearance = sheet.statistics.appearance_evidence().last().cloned();
        p.on_match_played(&game);
    }
    assert_eq!(
        p.mind.career.history.football.home.unwrap().delivered,
        Some((date + Duration::weeks(7), 9))
    );
    assert_eq!(count_events(&p, &HappinessEventType::SeniorDebut), 1);
}

#[test]
fn football_objective_m01() {
    let date = d(2026, 9, 1);
    let mut p = youngster(PlayerPositionType::Striker);
    p.ensure_free_agent_state(date, 5000);
    p.free_agent_state.as_mut().unwrap().last_squad_status = PlayerSquadStatus::DecentYoungster;
    assert!(p.wants_first_minutes(date));
    let terms = PersonalTermsOffer {
        squad_status_promise: Some(PromisedSquadStatus::FirstTeamSquadRotation),
        ..Default::default()
    };
    p.complete_free_agent_signing(
        &Career::team("senior", "first"),
        date,
        7,
        5000,
        Some(&terms),
    );
    p.review_objective(
        &MindSituation {
            age: 19,
            ..MindSituation::neutral()
        },
        date,
        7,
    );
    let aim = p.mind.career.objective.unwrap();
    assert_eq!((aim.action, aim.target), (Action::SeekAssessment, 1));
    assert_eq!(
        p.objective_request(date),
        Some(PrivateTalkReason::Development)
    );
}

#[test]
fn football_objective_m02() {
    let date = d(2026, 9, 1);
    let role = PlayerPositionType::Striker;
    let mut p = youngster(role);
    assert_eq!(review(&mut p, date).target, 1);
    play(&mut p, date, role, MatchParticipation::Substitute);
    let next = review(&mut p, date + Duration::days(7));
    assert_eq!(next.action, Action::Compete);
    assert_eq!((next.baseline, next.progress, next.target), (14, 0, 180));
    play(
        &mut p,
        date + Duration::days(8),
        role,
        MatchParticipation::Starter,
    );
    assert_eq!(review(&mut p, date + Duration::days(14)).progress, 90);
}

#[test]
fn football_objective_m03() {
    let mut p = youngster(PlayerPositionType::DefenderLeft);
    let role = PlayerPositionType::WingbackLeft;
    let pitch = invite(&p, PitchClaim::PlayPosition(role));
    let start = pitch.proposed_on;
    let end = pitch.until;
    p.accept_recruitment_pitch(pitch, start, false);
    let trial = review(&mut p, start);
    assert_eq!(trial.action, Action::TryRole(role));
    assert!(p.mind.career.trial_in_progress(start));
    assert!(!p.mind.career.trial_in_progress(end));
}

#[test]
fn football_objective_m04() {
    let date = d(2026, 9, 1);
    let role = PlayerPositionType::Goalkeeper;
    let mut p = youngster(role);
    assert_eq!(review(&mut p, date).measure, Measure::Starts(role));
    let stance = PlayerStance::neutral().with_mind(&p.mind, 0.0, MindClock::day(date));
    let bid = |share, standing| {
        let terms = OfferView {
            kind: OfferKind::Loan,
            buyer_standing: standing,
            projected_shares: Some((share, 0.1)),
            ..OfferView::neutral()
        };
        PlayerOfferAppraisal::appraise(&stance, &terms, 0.0, &AppraisalConfig::default())
    };
    let run = bid(0.9, 0.45);
    let bench = bid(0.1, 0.8);
    assert!(run.utility > bench.utility);
    assert!(run.role > bench.role && run.career == 0.0);
    play(&mut p, date, role, MatchParticipation::Substitute);
    play(
        &mut p,
        date + Duration::days(4),
        PlayerPositionType::Striker,
        MatchParticipation::Starter,
    );
    assert_eq!(p.mind.career.objective.unwrap().progress, 0);
    play(
        &mut p,
        date + Duration::days(7),
        role,
        MatchParticipation::Starter,
    );
    assert_eq!(p.mind.career.objective.unwrap().progress, 1);
}

#[test]
fn football_objective_m05() {
    let date = d(2026, 9, 1);
    let role = PlayerPositionType::DefenderLeft;
    let mut p = youngster(role);
    p.record_promise(ManagerPromiseKind::StartingRole, date, 70);
    for week in 0..3 {
        play(
            &mut p,
            date + Duration::weeks(week),
            role,
            MatchParticipation::Starter,
        );
    }
    let day = date + Duration::weeks(3);
    let target = review(&mut p, day);
    assert_eq!(target.action, Action::Practise(SkillKey::Crossing));
    assert_eq!(
        p.objective_request(day),
        Some(PrivateTalkReason::Development)
    );
}

#[test]
fn football_objective_m06() {
    let date = d(2026, 9, 1);
    let mut p = youngster(PlayerPositionType::Goalkeeper);
    let before = review(&mut p, date);
    play(
        &mut p,
        date,
        PlayerPositionType::Goalkeeper,
        MatchParticipation::Substitute,
    );
    assert_eq!(review(&mut p, date + Duration::weeks(1)), before);
}

#[test]
fn football_objective_m07() {
    let date = d(2026, 9, 1);
    let mut p = youngster(PlayerPositionType::Striker);
    let first = review(&mut p, date);
    let closed = date + Duration::days(7);
    p.on_told_where_he_stands(closed, PlannedRole::NotInPlans);
    assert!(p.mind.career.objective.unwrap().review < first.review);
    let next = review(&mut p, closed);
    assert_eq!(next.action, Action::SeekPlacement);
    assert_eq!(next.fallback, Some(Action::Compete));
}

fn offer_value(p: &Player, date: NaiveDate, offer: &OfferView) -> f32 {
    let stance = PlayerStance::neutral().with_mind(&p.mind, 0.0, MindClock::day(date));
    PlayerOfferAppraisal::appraise(&stance, offer, 0.0, &AppraisalConfig::default()).utility
}

fn regular() -> MindSituation {
    MindSituation {
        in_first_team: true,
        pecking_rank: 1,
        starter_ratio: 0.85,
        appearances_tracked: 14,
        age: 25,
        ambition: 16.0,
        ..MindSituation::neutral()
    }
}

#[test]
fn competition_objective_m12() {
    let today = d(2027, 4, 7);
    let last = d(2027, 5, 20);
    let mut p = build_player(PlayerPositionType::Striker, PersonAttributes::default());
    let race = MindSituation {
        promotion_until: Some(last),
        ..regular()
    };
    p.review_objective(&race, today, 7);
    let now = OfferView {
        available_from: Some(today),
        ..OfferView::neutral()
    };
    let later = OfferView {
        available_from: Some(last + Duration::days(1)),
        ..now
    };
    assert!(offer_value(&p, today, &later) > offer_value(&p, today, &now));
    let out = today + Duration::weeks(2);
    p.review_objective(&regular(), out, 7);
    assert_eq!(offer_value(&p, out, &later), offer_value(&p, out, &now));
}

#[test]
fn competition_objective_m13() {
    use crate::{SeasonOutcomeContext, SeasonOutcomeKind};
    let date = d(2027, 6, 1);
    let mut p = build_player(PlayerPositionType::Striker, PersonAttributes::default());
    p.on_season_outcome(
        HappinessEventType::Relegated,
        365,
        1.0,
        date,
        SeasonOutcomeContext::new(SeasonOutcomeKind::Relegated),
    );
    let mut promised = p.clone();
    promised.record_promise(ManagerPromiseKind::StartingRole, date, 35);
    p.review_objective(&regular(), date, 7);
    promised.review_objective(&regular(), date, 7);
    let offer = OfferView::neutral();
    assert!(offer_value(&promised, date, &offer) < offer_value(&p, date, &offer));
    let failed = date + Duration::days(36);
    promised.review_objective(&regular(), failed, 7);
    assert_eq!(
        offer_value(&promised, failed, &offer),
        offer_value(&p, failed, &offer)
    );
}

#[test]
fn competition_objective_m14() {
    let date = d(2026, 8, 2);
    let mut p = build_player(PlayerPositionType::Striker, PersonAttributes::default());
    let state = MindSituation {
        age: 33,
        ..regular()
    };
    p.review_objective(&state, date, 7);
    let pitch = invite(
        &p,
        PitchClaim::Challenge {
            league_id: 1,
            season: 2026,
        },
    );
    let rotation = OfferView {
        projected_shares: Some((0.45, 0.80)),
        pitch: Some(pitch),
        ..OfferView::neutral()
    };
    let bench = OfferView {
        projected_shares: Some((0.1, 0.8)),
        ..rotation
    };
    let fallback = OfferView {
        projected_shares: Some((0.60, 0.8)),
        pitch: None,
        ..rotation
    };
    let first = offer_value(&p, date, &rotation);
    let unused = offer_value(&p, date, &bench);
    assert!(first > offer_value(&p, date, &fallback));
    p.remember_season_outcome(&HappinessEventType::TrophyWon, 7, date);
    p.review_objective(&state, date, 7);
    assert!(first > offer_value(&p, date, &rotation));
    assert_eq!(unused, offer_value(&p, date, &bench));
}

#[test]
fn competition_objective_m15() {
    let today = d(2026, 10, 1);
    let mut p = youngster(PlayerPositionType::Striker);
    p.favorite_clubs.push(12);
    play(
        &mut p,
        today,
        PlayerPositionType::Striker,
        MatchParticipation::Substitute,
    );
    p.review_objective(
        &MindSituation {
            age: 19,
            heart_club: 12,
            pecking_rank: 2,
            ..MindSituation::neutral()
        },
        today,
        7,
    );
    let reserve = OfferView {
        buyer_club_id: 12,
        is_favourite_club: true,
        projected_shares: Some((0.1, 0.35)),
        ..OfferView::neutral()
    };
    let rival = OfferView {
        buyer_club_id: 13,
        is_favourite_club: false,
        projected_shares: Some((0.45, 0.35)),
        ..reserve
    };
    assert!(offer_value(&p, today, &rival) > offer_value(&p, today, &reserve));
    let return_offer = OfferView {
        projected_shares: rival.projected_shares,
        ..reserve
    };
    assert!(offer_value(&p, today, &return_offer) > offer_value(&p, today, &rival));
    assert!(p.favorite_clubs.contains(&12));
}

#[test]
fn personal_ties_m18() {
    use crate::PlayerClubContract;
    let today = d(2027, 4, 1);
    let mut p = build_player(PlayerPositionType::Striker, PersonAttributes::default());
    let mut first = PlayerClubContract::new_loan(40000, d(2026, 6, 30), 1, 1, 6);
    first.started = Some(d(2026, 1, 1));
    p.contract_loan = Some(first);
    p.close_loan_evidence(6, d(2026, 6, 30));
    p.begin_registration();
    let mut second = PlayerClubContract::new_loan(40000, d(2027, 6, 30), 1, 1, 7);
    second.started = Some(d(2026, 9, 1));
    p.contract_loan = Some(second);
    let state = MindSituation {
        is_on_loan: true,
        adaptability: 5.0,
        days_at_club: 200,
        ..regular()
    };
    let stay = OfferView {
        buyer_club_id: 7,
        contract_years: Some(3),
        ..OfferView::neutral()
    };
    let another = OfferView {
        buyer_club_id: 8,
        kind: OfferKind::Loan,
        contract_years: Some(1),
        ..stay
    };
    p.review_objective(&state, today, 7);
    let before = offer_value(&p, today, &stay) - offer_value(&p, today, &another);
    p.happiness
        .add_event(HappinessEventType::SettledIntoSquad, 7.0);
    p.review_objective(&state, today, 7);
    let after = offer_value(&p, today, &stay) - offer_value(&p, today, &another);
    assert!(after > before);
    assert!(
        offer_value(&p, today, &stay)
            > offer_value(
                &p,
                today,
                &OfferView {
                    contract_years: Some(1),
                    ..stay
                }
            )
    );
}

#[test]
fn personal_ties_m19() {
    let today = d(2027, 1, 1);
    let mut p = build_player(PlayerPositionType::Striker, PersonAttributes::default());
    let mut abroad = MindSituation {
        is_abroad: true,
        speaks_local_language: false,
        familiar_teammates: 0,
        ..regular()
    };
    p.happiness
        .add_event(HappinessEventType::FeelingIsolated, -5.0);
    p.review_objective(&abroad, today, 7);
    assert_eq!(p.objective_request(today), None);
    p.on_close_friend_sold(20, 90.0, true, false);
    p.review_objective(&abroad, today, 7);
    assert_eq!(
        p.objective_request(today),
        Some(PrivateTalkReason::SettlingIn)
    );
    let later = today + Duration::days(49);
    p.review_objective(&abroad, later, 7);
    assert_eq!(p.mind.career.objective.unwrap().action, Action::ReturnHome);
    abroad.familiar_teammates = 2;
    p.review_objective(&abroad, later, 7);
    assert!(p.mind.career.objective.is_none());
}

#[test]
fn playing_prospects_m23() {
    use crate::club::player::mind::{CareerDream, DreamKind};
    let date = d(2027, 1, 20);
    let last = date - Duration::days(300);
    let mut p = build_player(PlayerPositionType::Striker, PersonAttributes::default());
    p.attributes.ambition = 17.0;
    let modest = MindSituation {
        division_reputation: 4000,
        own_level: 90,
        club_reputation: 0.4,
        has_club_standing: true,
        ..regular()
    };
    let here = MindSituation {
        division_reputation: 5200,
        recent_rating: 7.6,
        ..modest
    };
    let first = p.mind_context(last, Some(7));
    p.mind.tick_with(&first, &modest);
    let dream = CareerDream {
        kind: DreamKind::MakeACareer,
        conviction: 0.65,
        standing_at_review: 0.4,
        ..CareerDream::default_on(MindClock::day(last))
    };
    p.mind.career.anchors.dream = Some(dream);
    let ctx = p.mind_context(date, Some(7));
    p.mind.tick_with(&ctx, &here);
    let mut control = p.clone();
    let signal = make_signal(TransferInterestStage::BidSubmitted);
    assert!(p.on_transfer_interest_signal(&signal));
    p.review_objective(&here, date, 7);
    let career = &p.mind.career;
    assert_eq!(
        career.invitation,
        Some((MindClock::day(date), signal.interested_club_id))
    );
    assert_eq!(
        career.objective.unwrap().measure,
        Measure::Challenge(signal.interested_club_id)
    );
    assert_eq!(career.anchors.dream, control.mind.career.anchors.dream);
    assert_eq!(career.anchors.dream.unwrap().reviewed_on, dream.reviewed_on);
    let before = career.anchors.summit;
    let next = last + Duration::days(365);
    let ctx = p.mind_context(next, Some(7));
    p.mind.tick_with(&ctx, &here);
    control.mind.tick_with(&ctx, &here);
    let after = p.mind.career.anchors.dream.unwrap();
    assert_eq!(after.reviewed_on, MindClock::day(next));
    assert!(after.conviction > control.mind.career.anchors.dream.unwrap().conviction);
    assert_eq!(
        before.unwrap().league_reputation,
        p.mind.career.anchors.summit.unwrap().league_reputation
    );
    assert_eq!(
        p.mind.career.progress_for_review(MindClock::day(next)),
        p.mind.career.improvement()
    );
}

#[test]
fn only_known_trial_dates_credit_the_last_day_of_an_agreed_shirt() {
    use crate::club::player::mind::access::RoleTrial;
    let shirt = PlayerPositionType::DefenderLeft;
    let end = d(2026, 8, 24);
    let start = d(2026, 8, 12);
    for started in [Some(start), None] {
        let mut p = youngster(shirt);
        let home = &mut p.mind.career.history.home;
        home.club = 7;
        home.trial = Some(RoleTrial {
            started,
            fixture: Some(start),
            last_fixture: Some(end),
            ..RoleTrial::new(shirt, end, 0)
        });
        for date in [d(2026, 8, 2), start, end, d(2026, 8, 31)] {
            play(&mut p, date, shirt, MatchParticipation::Starter);
            let trial = p.mind.career.history.home.trial.unwrap();
            assert_eq!(trial.delivered(), started.is_some() && date >= end);
        }
        let t = p.mind.career.history.home.trial.unwrap();
        assert_eq!(t.minutes, if started.is_some() { 180 } else { 0 });
    }
}
