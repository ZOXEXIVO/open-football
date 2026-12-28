use super::super::model::SeniorTrial;
use super::*;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::statistics::AppearanceCompetition;
use crate::club::staff::perception::DevelopmentFormEvidence;
use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};
use std::sync::Arc;

const CHALLENGER: u32 = 802;
const ROLE: PlayerPositionType = PlayerPositionType::DefenderLeft;

fn today() -> NaiveDate {
    TestDate::on(2026, 9, 20)
}

fn player(id: u32, position: PlayerPositionType) -> Player {
    let mut p = TestPlayer::new(id)
        .on(today())
        .age(if id == CHALLENGER { 19 } else { 26 })
        .position(position)
        .fit()
        .build();
    p.player_attributes.fitness = 9500;
    p.player_attributes.days_since_last_match = 6;
    p
}

fn displays(tier: TeamType, role: PlayerPositionType, minutes: u16, grades: &[f32]) -> Player {
    let mut p = player(CHALLENGER, ROLE);
    for (i, &grade) in grades.iter().enumerate() {
        let line = PlayerMatchEndStats::neutral(role.position_group(), minutes, grade);
        TestDisplay::record_for_team(
            &mut p,
            today() - Duration::days(5 + i as i64 * 6),
            role,
            &line,
            tier,
        );
    }
    p
}

#[test]
fn a_short_or_unrelated_run_earns_no_start() {
    let trial = |p: &Player| DevelopmentFormEvidence::senior_trial(p, 12, today());
    let mut p = displays(TeamType::U19, ROLE, 90, &[8.1; 5]);
    assert!(trial(&p) > 0.9);
    assert_eq!(CareerComparison::fixture(true, None, || trial(&p)), 0.0);
    assert_eq!(trial(&displays(TeamType::U19, ROLE, 90, &[10.0])), 0.0);
    assert_eq!(
        trial(&displays(TeamType::Reserve, ROLE, 12, &[9.0; 6])),
        0.0
    );
    assert_eq!(
        trial(&displays(TeamType::Reserve, ROLE, 90, &[6.8; 6])),
        0.0
    );
    assert_eq!(
        trial(&displays(
            TeamType::Reserve,
            PlayerPositionType::DefenderRight,
            90,
            &[8.0; 6]
        )),
        0.0
    );
    assert_eq!(trial(&displays(TeamType::Main, ROLE, 90, &[8.4; 5])), 0.0);
    assert_eq!(DevelopmentFormEvidence::senior_trial(&p, 13, today()), 0.0);
    for days in [-30, 60] {
        assert_eq!(
            DevelopmentFormEvidence::senior_trial(&p, 12, today() + Duration::days(days)),
            0.0
        );
    }
    let mut rows = p.statistics.appearance_evidence().to_vec();
    let mut unobserved = player(CHALLENGER, ROLE);
    for mut row in rows.clone() {
        row.performance = None;
        unobserved.statistics.add_appearance_evidence(row);
    }
    assert_eq!(trial(&unobserved), 0.0);
    p.statistics = Default::default();
    for row in &mut rows {
        Arc::make_mut(&mut row.context).competition = Some(AppearanceCompetition::Friendly);
        p.friendly_statistics.add_appearance_evidence(row.clone());
    }
    assert_eq!(trial(&p), 0.0);
    // A scheduled U19 league also goes through the friendly bucket.
    p.friendly_statistics = Default::default();
    for mut row in rows {
        Arc::make_mut(&mut row.context).side.league_slug = "league".into();
        p.friendly_statistics.add_appearance_evidence(row);
    }
    assert!(trial(&p) > 0.9);
    let mut p = displays(TeamType::B, ROLE, 90, &[8.2; 4]);
    assert!(trial(&p) > 0.9);
    TestDisplay::record(&mut p, today() - Duration::days(2), ROLE, 7.2);
    assert_eq!(trial(&p), 0.0, "a senior start spends the opportunity");
}

const REGULAR: u32 = 801;

struct Contest {
    team: Team,
    prospect: Player,
    coach: Staff,
}

impl Contest {
    fn new(tier: TeamType, regular_level: u8) -> Self {
        let tactics = Tactics::new(MatchTacticType::T442);
        let mut squad = Vec::new();
        for (i, &shirt) in tactics.positions().iter().enumerate() {
            let id = if shirt == ROLE {
                REGULAR
            } else {
                i as u32 + 100
            };
            let mut p = player(id, shirt);
            TestDisplay::at_level(
                &mut p,
                today(),
                if shirt == ROLE { regular_level } else { 115 },
            );
            squad.push(p);
        }
        let mut team = TestTeam::new(20).club_id(12).players(squad).build();
        team.tactics = Some(tactics);
        Self {
            team,
            // The reserves face stronger opposition than the youth side.
            prospect: displays(
                tier,
                ROLE,
                90,
                &[if tier == TeamType::Reserve { 7.6 } else { 8.05 }; 5],
            ),
            coach: TestCoach::good_youth(),
        }
    }

    fn pin_regular(&mut self, pinned: bool) {
        let regular = self.team.players.find_mut(REGULAR).unwrap();
        regular.is_force_match_selection = pinned;
    }

    fn team_sheet(&self, stakes: f32) -> PlayerSelectionResult {
        let ctx = SelectionContext {
            date: today(),
            match_importance: stakes,
            eligibility: FixtureEligibility {
                team_id: self.team.id,
                club_id: Some(self.team.club_id),
                ..Default::default()
            },
            ..Default::default()
        };
        SquadSelector::select_with_context(&self.team, &self.coach, &[&self.prospect], &ctx)
    }

    fn starter(&self, stakes: f32) -> u32 {
        let sheet = self.team_sheet(stakes);
        assert_eq!(sheet.main_squad.len(), 11);
        sheet
            .main_squad
            .iter()
            .find(|p| p.tactical_position.current_position == ROLE)
            .unwrap()
            .id
    }
}

#[test]
fn a_left_back_competes_against_the_actual_full_back_and_still_needs_evidence() {
    use crate::club::staff::coach::projection::BorrowerPlayingTime;
    use crate::{PlayerClubContract, PlayerSquadStatus};
    use std::iter::once;

    let eligible = |challenger: &Player, regular_level| {
        let contest = Contest::new(TeamType::Reserve, regular_level);
        let team = &contest.team;
        let ctx = SelectionContext {
            date: today(),
            match_importance: 1.0,
            eligibility: FixtureEligibility {
                team_id: team.id,
                club_id: Some(team.club_id),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut engine = ScoringEngine::for_fixture(&contest.coach, team, &ctx);
        let pool: Vec<_> = team.players.iter().chain(once(challenger)).collect();
        engine.prepare(&pool, &contest.coach, team.club_id, team.id, ctx.date);
        let tactics = team.tactics();
        let opposite = PlayerPositionType::DefenderRight;
        if challenger.contract_loan.is_some() {
            assert!(
                engine
                    .reading_for(challenger, opposite, TacticalDuty::Defend)
                    .for_shirt()
                    .is_none()
            );
        }
        FixtureCandidates::read(team, &pool, &ctx, &tactics, &engine)
            .starters(&tactics)
            .iter()
            .any(|p| p.id == CHALLENGER)
    };
    let mut p = player(CHALLENGER, ROLE);
    assert!(!eligible(&p, 80));
    let mut loan = PlayerClubContract::new_loan(5000, today() + Duration::days(120), 9, 90, 12)
        .starting_on(today());
    loan.loan_playing_time = Some(BorrowerPlayingTime {
        position: ROLE,
        position_slot: 0,
        share: 0.7,
        status: PlayerSquadStatus::FirstTeamRegular,
    });
    p.contract_loan = Some(loan.clone());
    assert!(!eligible(&p, 80));
    loan.loan_arrival_assessment = Some((today(), 95));
    p.contract_loan = Some(loan.clone());
    assert!(eligible(&p, 80));
    assert!(!eligible(&p, 135));
    for (club, start, offered, grade) in [
        (13, 0, 0, 95),
        (12, 1, 0, 95),
        (12, -43, -43, 95),
        (12, 0, 0, 0),
    ] {
        loan.loan_to_club_id = Some(club);
        loan.started = Some(today() + Duration::days(start));
        loan.loan_arrival_assessment = Some((today() + Duration::days(offered), grade));
        p.contract_loan = Some(loan.clone());
        assert!(!eligible(&p, 80));
    }
    p.contract_loan = None;
    TestDisplay::at_level(&mut p, today(), 95);
    assert!(eligible(&p, 80));
    assert!(!eligible(&p, 135));
}

#[test]
fn an_agreed_trial_uses_the_secondary_shirt_until_its_deadline() {
    let mut contest = Contest::new(TeamType::Reserve, 122);
    let p = &mut contest.prospect;
    p.positions.positions = vec![
        PlayerPosition {
            position: PlayerPositionType::WingbackLeft,
            level: 20,
        },
        PlayerPosition {
            position: ROLE,
            level: 19,
        },
    ];
    assert_ne!(p.position(), ROLE);
    let has_trial = |contest: &Contest| {
        let team = &contest.team;
        let ctx = SelectionContext {
            date: today(),
            match_importance: 0.1,
            eligibility: FixtureEligibility {
                team_id: team.id,
                club_id: Some(team.club_id),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut engine = ScoringEngine::for_fixture(&contest.coach, team, &ctx);
        let pool = SquadSelector::available_pool(team, &[&contest.prospect], &ctx);
        engine.prepare(&pool, &contest.coach, team.club_id, team.id, ctx.date);
        let tactics = team.tactics();
        FixtureCandidates::read(team, &pool, &ctx, &tactics, &engine)
            .trials(team, &ctx, &tactics, &engine)
            .contains_key(&CHALLENGER)
    };
    assert!(!has_trial(&contest));
    contest.prospect.mind.career.football.role_trial = Some((ROLE, today() + Duration::days(7)));
    assert!(has_trial(&contest));
    contest.pin_regular(true);
    assert!(!has_trial(&contest));
    contest.pin_regular(false);
    contest.prospect.mind.career.football.role_trial = Some((ROLE, today()));
    assert!(!has_trial(&contest));
}

#[test]
fn a_youth_full_back_earns_a_senior_start() {
    let mut contest = Contest::new(TeamType::U19, 122);
    assert_eq!(
        CareerComparison::fixture(true, None, || contest.starter(0.12)),
        REGULAR
    );
    assert_eq!(contest.starter(0.12), CHALLENGER);
    contest.prospect.player_attributes.current_ability = 1;
    contest.prospect.player_attributes.potential_ability = 1;
    contest.prospect.skills = PlayerSkills::flat_for_ability(1);
    assert_eq!(contest.starter(0.12), CHALLENGER);
}

#[test]
fn a_reserve_can_win_an_open_shirt() {
    let contest = Contest::new(TeamType::Reserve, 128);
    assert_eq!(
        CareerComparison::fixture(true, None, || contest.starter(0.15)),
        REGULAR
    );
    assert_eq!(contest.starter(0.15), CHALLENGER);
    assert!(!contest.team.players.contains(CHALLENGER));
}

#[test]
fn a_decider_preserves_the_stronger_regular() {
    let contest = Contest::new(TeamType::U19, 122);
    assert_eq!(contest.starter(1.0), REGULAR);
    assert_eq!(contest.starter(0.12), CHALLENGER);
}

#[test]
fn a_run_cannot_bridge_a_clear_gap() {
    let contest = Contest::new(TeamType::Reserve, 160);
    assert_eq!(contest.starter(0.0), REGULAR);
}

#[test]
fn a_run_respects_pins_eligibility_and_assignments() {
    let mut contest = Contest::new(TeamType::U19, 122);
    contest.pin_regular(true);
    assert_eq!(contest.starter(0.0), REGULAR);
    contest.pin_regular(false);
    contest.prospect.player_attributes.is_injured = true;
    let sheet = contest.team_sheet(0.0);
    assert!(
        !sheet
            .main_squad
            .iter()
            .chain(&sheet.substitutes)
            .any(|p| p.id == CHALLENGER)
    );
    contest.prospect.player_attributes.is_injured = false;
    contest.prospect.on_matchday_assigned(today(), 21);
    assert_eq!(contest.starter(0.0), REGULAR);
}

#[test]
fn the_coach_must_be_prepared_to_offer_the_trial() {
    let mut contest = Contest::new(TeamType::U19, 122);
    let mut context = SelectionContext {
        date: today(),
        match_importance: 0.12,
        ..Default::default()
    };
    let mut model = MatchSelectionGameModel::build(&context, &contest.coach, 12);
    for (trust, expected) in [(0.0, REGULAR), (1.0, CHALLENGER)] {
        model.coach_tendencies.academy_trust = trust;
        context.game_model = Some(model.clone());
        let result = SquadSelector::select_with_context(
            &contest.team,
            &contest.coach,
            &[&contest.prospect],
            &context,
        );
        assert!(result.main_squad.iter().any(|p| p.id == expected));
    }
    contest.prospect.player_attributes.condition = 4600;
    assert_eq!(contest.starter(0.12), REGULAR);
}

#[test]
fn two_managers_can_make_different_choices() {
    let mut contest = Contest::new(TeamType::U19, 122);
    assert_eq!(contest.starter(0.12), CHALLENGER);
    let bold = CoachProfile::from_staff(&contest.coach);
    let mut cautious = bold.clone();
    cautious.risk_tolerance = 0.1;
    cautious.conservatism = 0.9;
    let mut inexperienced = bold.clone();
    inexperienced.youth_preference = 0.1;
    let priority = |profile| {
        SeniorTrial::for_fixture(profile, &SelectionContext::default()).priority(
            &contest.prospect,
            &contest.team,
            today(),
        )
    };
    assert!(priority(&bold) > priority(&cautious));
    assert!(priority(&bold) > priority(&inexperienced));
    contest.coach = TestCoach::build(5, 8, 15, 5, 8, 10, 18, 18);
    assert_eq!(contest.starter(0.12), REGULAR);
    assert_eq!(contest.starter(1.0), REGULAR);
}

#[test]
fn senior_exposure_and_club_policy_shape_a_trial() {
    let mut contest = Contest::new(TeamType::Reserve, 128);
    let profile = CoachProfile::from_staff(&contest.coach);
    let policy = |philosophy| {
        SeniorTrial::for_fixture(
            &profile,
            &SelectionContext {
                philosophy: Some(philosophy),
                date: today(),
                ..Default::default()
            },
        )
    };
    let selling = policy(ClubPhilosophy::DevelopAndSell);
    let buying = policy(ClubPhilosophy::SignToCompete);
    let p = &mut contest.prospect;
    let first = selling.priority(p, &contest.team, today());
    assert!(first > buying.priority(p, &contest.team, today()));
    let line = PlayerMatchEndStats::neutral(ROLE.position_group(), 90, 7.3);
    for week in 8..=15 {
        let then = today() - Duration::weeks(week);
        TestDisplay::fixture(
            p,
            then,
            ROLE,
            &line,
            TeamType::Main,
            &format!("old-{week}"),
            20,
            true,
        );
    }
    assert!(selling.priority(p, &contest.team, today()) < first);
}

#[test]
fn the_board_can_recommend_a_trial_but_the_manager_chooses() {
    use crate::club::board::{BoardPromise, PromiseType};
    use crate::league::simulation::context::MatchdaySide;
    use crate::transfers::tests::kit::TestClub;
    use crate::{StaffClubContract, StaffPosition, StaffStatus};

    let mut contest = Contest::new(TeamType::U19, 122);
    // The vacant-seat stub (id zero) cannot act as the appointed manager.
    contest.coach.id = 7;
    contest.coach.contract = Some(StaffClubContract::new(
        30000,
        today() + Duration::days(300),
        StaffPosition::Manager,
        StaffStatus::Active,
    ));
    contest.team.staffs = StaffCollection::new(vec![contest.coach]);
    let mut club = TestClub::new(12).teams(vec![contest.team]).build();
    let opponent = TestTeam::new(90).club_id(91).build();
    club.board.promises.add(BoardPromise::new(
        PromiseType::YouthMinutes,
        today(),
        today() + Duration::days(45),
    ));
    let main = club.teams.main().unwrap();
    let cautious = TestCoach::build(5, 8, 15, 5, 8, 10, 18, 18);
    let starts = |coach: &Staff, stakes, advice: bool| {
        let side = MatchdaySide {
            competition_id: None,
            team: main,
            club: Some(&club),
            opponent: &opponent,
            date: today(),
            home: true,
            stakes,
            competition: SelectionCompetition::League,
            derby: false,
            friendly: false,
            season_matches_played: Some(5.0),
            cup_slug: None,
            bench_size: 7,
        };
        let mut ctx = side.selection_context();
        let model = ctx.game_model.as_mut().unwrap();
        assert!(model.board_advice.recommends(CHALLENGER, true));
        if !advice {
            model.board_advice = Default::default();
        }
        let sheet = SquadSelector::select_with_context(main, coach, &[&contest.prospect], &ctx);
        sheet.main_squad.iter().any(|p| p.id == CHALLENGER)
    };
    let bold = main.staffs.head_coach();
    let swing = (0..100)
        .map(|i| i as f32 / 100.0)
        .find(|&stakes| !starts(bold, stakes, false) && starts(bold, stakes, true));
    let stakes = swing.expect("a close choice should be open to board advice");
    assert!(!starts(&cautious, stakes, true));
    assert!(!starts(bold, 1.0, true));
    assert!(club.board.promises.has_active(PromiseType::YouthMinutes));
}

#[test]
fn board_advice_is_dated_and_player_specific() {
    use crate::club::board::{ClubBoard, ForcedSaleTarget, PromiseType};
    let mut board = ClubBoard::new();
    let target = ForcedSaleTarget {
        player_id: CHALLENGER,
        asking_price: 50000.0,
    };
    board.open_sale_mandate(target, 0.0, today());
    let advice = board.selection_advice(today());
    assert!(advice.recommends(CHALLENGER, false));
    assert!(!advice.recommends(REGULAR, true));
    let deadline = board.promises.active().next().unwrap().due_date;
    for day in [today() - Duration::days(1), deadline] {
        assert_eq!(board.selection_advice(day), Default::default());
    }
    board.promises.fulfil(PromiseType::SaleMandate);
    assert_eq!(board.selection_advice(today()), Default::default());
}

#[test]
fn a_brief_introduction_earns_a_live_option_only_while_the_owner_is_reviewing_it() {
    use crate::club::player::mind::access::campaign::{Decision, NextAction};
    use crate::club::player::mind::access::follow_up::Selection;
    use crate::club::staff::PlayerMatchIntent;

    let mut contest = Contest::new(TeamType::Reserve, 175);
    let owner = contest.team.club_id;
    let tactics = contest.team.tactics.as_ref().unwrap();
    let decision = Decision {
        action: NextAction::SeekLoan,
        due: today() + Duration::days(7),
    };
    let p = &mut contest.prospect;
    let first = today() - Duration::days(12);
    let h = &mut p.mind.career.history;
    h.senior_selection(owner, first, Selection::Substitute, Some(ROLE), 14);
    h.home.available = true;
    h.senior_selection(
        owner,
        first + Duration::days(7),
        Selection::Omitted,
        None,
        0,
    );
    let r = h.follow_up.as_mut().unwrap();
    r.reviewed = Some(today() - Duration::days(2));
    r.decision = Some(decision);
    let intent = |p: &Player, club, day, room| {
        PlayerMatchIntent::assess(p, &contest.coach, room).for_bench(p, club, day, tactics)
    };
    let bench = intent(p, Some(owner), today(), 0.6);
    assert!(bench.development && bench.bench_adjustment() > 0.0);
    assert_eq!(bench.cameo_for(ROLE, 78, 0, 1.0, REGULAR), 0.0);
    assert!(bench.cameo_for(ROLE, 78, 2, 1.0, REGULAR) > 0.0);
    assert_eq!(bench.cameo_for(ROLE, 78, 2, 0.3, REGULAR), 0.0);
    for (club, day, room) in [
        (None, today(), 0.6),
        (Some(owner + 1), today(), 0.6),
        (Some(owner), today(), 0.1),
        (Some(owner), first + Duration::days(43), 0.6),
    ] {
        assert_eq!(intent(p, club, day, room).bench_adjustment(), 0.0);
    }
    let h = &mut p.mind.career.history;
    h.follow_up
        .as_mut()
        .unwrap()
        .decision
        .as_mut()
        .unwrap()
        .action = NextAction::InTalks;
    assert_eq!(p.follow_up_shirt(owner, today()), None);
    let h = &mut p.mind.career.history;
    h.follow_up.as_mut().unwrap().decision = Some(decision);
    h.senior_selection(owner, today(), Selection::Substitute, Some(ROLE), 31);
    assert_eq!(p.follow_up_shirt(owner, today() + Duration::days(4)), None);
    assert_eq!(contest.starter(0.1), REGULAR);
}

#[test]
fn a_booked_trial_earns_one_place_subject_to_the_normal_matchday_decision() {
    use crate::club::player::mind::access::RoleTrial;
    for (level, stakes, pinned, unavailable, expected) in [
        (122, 0.1, false, false, CHALLENGER),
        (122, 0.1, true, false, REGULAR),
        (122, 1.0, false, false, REGULAR),
        (122, 0.1, false, true, REGULAR),
        (175, 0.1, false, false, REGULAR),
    ] {
        let mut contest = Contest::new(TeamType::U19, level);
        let p = &mut contest.prospect;
        p.mind.career.history.home.trial = Some(RoleTrial {
            started: Some(today() - Duration::days(7)),
            fixture: Some(today()),
            last_fixture: Some(today()),
            senior_team: Some(contest.team.id),
            ..RoleTrial::new(ROLE, today(), 0)
        });
        p.player_attributes.is_injured = unavailable;
        contest.pin_regular(pinned);
        assert_eq!(
            contest.starter(stakes),
            expected,
            "{level} {stakes} {pinned} {unavailable}"
        );
        let sheet = contest.team_sheet(stakes);
        let selected = sheet
            .main_squad
            .iter()
            .chain(&sheet.substitutes)
            .filter(|p| p.id == CHALLENGER)
            .count();
        assert!(selected <= 1);
        if unavailable {
            assert_eq!(selected, 0);
        }
        assert!(!contest.team.players.contains(CHALLENGER));
        let trial = contest.prospect.mind.career.history.home.trial.unwrap();
        assert_eq!((trial.starts, trial.minutes), (0, 0));
    }
}
