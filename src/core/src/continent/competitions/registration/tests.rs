use super::*;
use crate::PrivateTalkReason;
use crate::club::player::mind::{GoalEvidence, GoalKind, GoalOrigin, MindClock, MindSituation};
use crate::club::player::statistics::TestDisplay;
use crate::continent::competitions::ContinentalMatch;
use crate::league::simulation::context::MatchdaySide;
use crate::league::simulation::matchday::MatchdayPool;
use crate::r#match::SelectionCompetition;
use crate::r#match::squad::selection::model::EligibilityReason;
use crate::transfers::gate::{AppraisalConfig, OfferView, PlayerOfferAppraisal, PlayerStance};
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};
use crate::{MatchTacticType, PlayerPositionType, PlayerSkills, Tactics, TeamType};
use chrono::Duration;

fn opening() -> NaiveDate {
    TestDate::on(2026, 9, 15)
}

fn player(id: u32, position: PlayerPositionType) -> Player {
    let mut p = TestPlayer::new(id)
        .on(opening())
        .age(25)
        .position(position)
        .fit()
        .build();
    TestDisplay::at_level(&mut p, opening(), 110);
    p
}

fn club(id: u32) -> Club {
    let tactics = Tactics::new(MatchTacticType::T442);
    let mut players = Vec::new();
    for i in 0..33 {
        let mut p = player(id * 100 + i, tactics.positions()[i as usize % 11]);
        p.record_registration(id, 1, TestDate::on(2017, 7, 1));
        players.push(p);
    }
    let mut team = TestTeam::new(id * 10).club_id(id).players(players).build();
    team.tactics = Some(tactics);
    TestClub::new(id).teams(vec![team]).build()
}

fn review(year: u16, stage: CompetitionStage) -> Review {
    Review::new(&CompetitionTier::ChampionsLeague, year, stage)
}

fn submit(club: &mut Club, review: Review, day: NaiveDate) -> ContinentalSquad {
    let commitments = MatchdayCommitments::gather([], day);
    club.submit_continental_squad(review, 2, day, &commitments);
    club.continental_squads
        .for_match(review.competition, day)
        .unwrap()
        .clone()
}

#[test]
fn a_list_belongs_to_one_club_competition_and_edition() {
    let mut competitions = ContinentalCompetitions::new();
    let mut countries = [TestCountry::new(1)
        .clubs(vec![club(1), club(2), club(3)])
        .build()];
    let day = opening();
    for (i, tier) in [
        CompetitionTier::ChampionsLeague,
        CompetitionTier::EuropaLeague,
        CompetitionTier::ConferenceLeague,
        CompetitionTier::CopaLibertadores,
    ]
    .into_iter()
    .enumerate()
    {
        let date = day + Duration::weeks(i as i64);
        let fixture = ContinentalMatch {
            home_team: 1,
            away_team: 2,
            date,
            stage: CompetitionStage::GroupStage,
            match_id: format!("group-{i}"),
            result: None,
        };
        let (year, matches) = match tier {
            CompetitionTier::ChampionsLeague => (
                &mut competitions.champions_league.season_year,
                &mut competitions.champions_league.matches,
            ),
            CompetitionTier::EuropaLeague => (
                &mut competitions.europa_league.season_year,
                &mut competitions.europa_league.matches,
            ),
            CompetitionTier::ConferenceLeague => (
                &mut competitions.conference_league.season_year,
                &mut competitions.conference_league.matches,
            ),
            CompetitionTier::CopaLibertadores => (
                &mut competitions.copa_libertadores.season_year,
                &mut competitions.copa_libertadores.matches,
            ),
        };
        *year = 2026;
        matches.push(fixture);
        competitions.register_matchday(
            &mut countries,
            date,
            &MatchdayCommitments::gather([], date),
            &FootballRules::default(),
        );
        let clubs = countries[0]
            .clubs
            .iter()
            .map(|club| (club.id, club))
            .collect();
        let commitments = MatchdayCommitments::gather([], date);
        let batch =
            match tier {
                CompetitionTier::ChampionsLeague => {
                    competitions
                        .champions_league
                        .prepare_matchday(&clubs, date, &commitments)
                }
                CompetitionTier::EuropaLeague => {
                    competitions
                        .europa_league
                        .prepare_matchday(&clubs, date, &commitments)
                }
                CompetitionTier::ConferenceLeague => competitions
                    .conference_league
                    .prepare_matchday(&clubs, date, &commitments),
                CompetitionTier::CopaLibertadores => competitions
                    .copa_libertadores
                    .prepare_matchday(&clubs, date, &commitments),
            };
        let game = &batch.matches[0];
        assert_eq!(game.fixture.cup_edition, Some(2026));
        for (club_id, sheet) in [(1, &game.home_squad), (2, &game.away_squad)] {
            let club = clubs[&club_id];
            let list = club
                .continental_squads
                .for_match(tier.slug(), date)
                .unwrap();
            let team = club.teams.main().unwrap();
            assert_eq!(sheet.main_squad.len(), 11);
            for player in sheet.main_squad.iter().chain(&sheet.substitutes) {
                assert!(list.admits(team.players.find(player.id).unwrap()));
            }
        }
        for owner in &countries[0].clubs {
            let list = owner.continental_squads.for_match(tier.slug(), date);
            if owner.id == 3 {
                assert!(list.is_none());
            } else {
                let list = list.unwrap();
                assert_eq!((list.club, list.edition()), (owner.id, 2026));
                assert_eq!(
                    list.senior.len(),
                    if tier == CompetitionTier::CopaLibertadores {
                        33
                    } else {
                        25
                    }
                );
            }
        }
    }
    let team = &mut countries[0].clubs[0];
    assert_eq!(team.continental_squads.entries.len(), 4);
    let next = submit(
        team,
        review(2027, CompetitionStage::GroupStage),
        day + Duration::days(365),
    );
    assert_eq!(next.edition(), 2027);
    assert_eq!(team.continental_squads.entries.len(), 4);
}

#[test]
fn opening_invitations_and_vacancies_need_keeper_cover_through_the_qualifier() {
    use crate::PlayerClubContract;
    use crate::continent::{Continent, ContinentalAllocation, DomesticSource};
    use crate::country::country::fixture_calendar_tests::country_with_first_teams;

    let day = TestDate::on(2026, 8, 1);
    let mut country = country_with_first_teams(66);
    let source = DomesticSource::freeze(&country, day).unwrap();
    assert!(source.preliminary);
    // The first club has released its third keeper but he is still on the
    // roster. A vacancy candidate's third keeper leaves before Wednesday.
    let short = [source.clubs[0], source.clubs[5]];
    for owner in &mut country.clubs {
        let squad = club(owner.id);
        let team = owner.teams.main_mut().unwrap();
        team.players = squad.teams.main().unwrap().players.clone();
        let keepers = team
            .players
            .iter_mut()
            .filter(|p| p.position().is_goalkeeper());
        for (i, keeper) in keepers.enumerate() {
            keeper.contract = if i == 2 && owner.id == short[0] {
                None
            } else if i == 2 && owner.id == short[1] {
                Some(PlayerClubContract::new(100, TestDate::on(2026, 8, 4)))
            } else {
                Some(PlayerClubContract::new(100, TestDate::on(2027, 6, 30)))
            };
        }
    }

    let europe = Continent::new(1, "Europe".into(), vec![country], vec![]);
    let draw = ContinentalAllocation::freeze(&europe, &FootballRules::default(), day).unwrap();
    let field = &draw.fields[0];
    assert!(field.deferred.is_none());
    assert_eq!(field.nominations.len(), 2 * field.places);
    assert_eq!(draw.sources[0].clubs, source.clubs);
    assert!(
        field
            .nominations
            .iter()
            .map(|n| n.club)
            .eq(source.clubs.into_iter().filter(|id| !short.contains(id)))
    );
}

#[test]
fn opening_qualifiers_reserve_keeper_places_before_the_unrestricted_quota_fills() {
    let mut club = club(1);
    let day = TestDate::on(2026, 8, 5);
    for p in club.teams.players_mut() {
        p.playing_record.spells[0].from = day;
        if p.position().is_goalkeeper() {
            p.statistics = Default::default();
        }
    }
    let list = submit(&mut club, review(2026, CompetitionStage::Qualifying), day);
    assert_eq!(list.senior.len(), 17);
    assert!(list.youth.is_empty());
    assert!(list.valid());
    let side = club.teams.main().unwrap();
    assert_eq!(side.players.iter().filter(|p| list.admits(p)).count(), 17);
}

#[test]
fn list_b_keepers_can_take_a_required_senior_place_but_cannot_count_twice() {
    let mut club = club(1);
    let mut keepers = club
        .teams
        .players_mut()
        .filter(|p| p.position().is_goalkeeper());
    let first = keepers.next().unwrap().id;
    for p in keepers {
        p.birth_date = TestDate::on(2007, 1, 1);
        p.playing_record.spells[0].from = opening() - Duration::days(800);
    }
    let group = review(2026, CompetitionStage::Qualifying);
    let list = submit(&mut club, group, opening());
    assert!(list.valid());
    assert_eq!(list.youth.len(), 1);
    assert!(!list.senior.contains(&list.youth[0]));
    club.teams
        .main_mut()
        .unwrap()
        .players
        .take_player(&first)
        .unwrap();
    let next = submit(
        &mut club,
        review(2027, CompetitionStage::Qualifying),
        opening() + Duration::days(365),
    );
    assert!(!next.valid());
}

#[test]
fn two_club_trained_plus_six_association_trained_leave_two_places_empty() {
    let mut club = club(1);
    for (i, p) in club.teams.players_mut().enumerate() {
        let spell = &mut p.playing_record.spells[0];
        if i >= 2 {
            spell.club = 3;
        }
        if i >= 8 {
            spell.association = AssociationId::Domestic(2);
        }
        p.record_registration(1, 1, opening());
    }
    let list = submit(
        &mut club,
        review(2026, CompetitionStage::GroupStage),
        opening(),
    );
    assert_eq!(list.senior.len(), 23);
    assert!(list.keeper_minimum_met);
    let initial = list.senior.clone();
    for player in club
        .teams
        .players_mut()
        .filter(|p| initial.contains(&Place::of(p)))
        .take(5)
    {
        player.begin_registration();
    }
    let next = submit(
        &mut club,
        review(2026, CompetitionStage::RoundOf16),
        TestDate::on(2027, 2, 1),
    );
    assert_eq!(
        next.senior.iter().filter(|p| !initial.contains(p)).count(),
        3
    );
    assert!(next.waives_prior_appearance());
    let copa = Review::new(
        &CompetitionTier::CopaLibertadores,
        2026,
        CompetitionStage::RoundOf16,
    );
    assert_eq!(copa.limits(), (50, 50, 50, 5));
    assert!(!copa.waives_prior_appearance());
}

#[test]
fn a_balanced_list_preserves_club_trained_opportunities() {
    let mut club = club(1);
    let mut youngster = player(777, PlayerPositionType::DefenderLeft);
    youngster.birth_date = TestDate::on(2007, 1, 1);
    youngster.record_registration(1, 1, opening() - Duration::days(800));
    club.teams.teams.push(
        TestTeam::new(13)
            .club_id(1)
            .team_type(TeamType::U20)
            .players(vec![youngster])
            .build(),
    );
    let first = submit(
        &mut club,
        review(2026, CompetitionStage::GroupStage),
        opening(),
    );
    assert_eq!(first.youth.len(), 1);
    assert_eq!(first.senior.len(), 25);
    let mut groups = [0; 4];
    for p in club
        .teams
        .main()
        .unwrap()
        .players
        .iter()
        .filter(|p| first.admits(p))
    {
        groups[p.position().position_group().index()] += 1;
    }
    for (actual, minimum) in groups.into_iter().zip(ContinentalSquad::COVER) {
        assert!(actual >= minimum);
    }
    for p in club.teams.players_mut() {
        p.player_attributes.current_ability = 1;
        p.player_attributes.potential_ability = 200;
        p.skills = PlayerSkills::flat_for_ability(1);
    }
    let second = submit(
        &mut club,
        review(2026, CompetitionStage::RoundOf16),
        opening() + Duration::days(1),
    );
    assert_eq!(first.senior, second.senior);
    assert_eq!(first.youth, second.youth);
}

#[test]
fn a_borrowed_keeper_requires_a_senior_place_at_the_next_submission() {
    use crate::PlayerClubContract;
    let mut borrower = club(1);
    let group = review(2026, CompetitionStage::GroupStage);
    let sheet = submit(&mut borrower, group, opening());
    assert_eq!(sheet.senior.len(), ContinentalSquad::LIMIT);
    let mut arrival = player(999, PlayerPositionType::Goalkeeper);
    let start = opening() + Duration::days(7);
    let end = start + Duration::days(14);
    let mut loan = PlayerClubContract::new_loan(0, end, 2, 20, 1);
    loan.started = Some(start);
    arrival.contract_loan = Some(loan);
    assert!(!sheet.admits(&arrival));
    borrower.teams.main_mut().unwrap().players.add(arrival);
    let current = submit(&mut borrower, group, start);
    assert_eq!(current.senior, sheet.senior);
    let other = submit(&mut club(2), group, start);
    let arrival = borrower.teams.main().unwrap().players.find(999).unwrap();
    assert!(!current.admits(arrival));
    assert!(!other.admits(arrival));
    let knockout = review(2026, CompetitionStage::RoundOf16);
    let next = submit(&mut borrower, knockout, start + Duration::days(7));
    let arrival = borrower.teams.main().unwrap().players.find(999).unwrap();
    assert_eq!(
        next.admits(arrival),
        next.senior.contains(&Place::of(arrival))
    );
    assert_eq!(next.senior.len(), sheet.senior.len());
    assert_eq!(
        arrival.mind.career.football.continental_exclusions,
        u8::from(!next.admits(arrival))
    );
    let after = submit(&mut borrower, knockout, end + Duration::days(1));
    assert!(!after.admits(borrower.teams.main().unwrap().players.find(999).unwrap()));
}

#[test]
fn registration_follows_the_spell_and_reviews() {
    let mut club = club(1);
    let group = review(2026, CompetitionStage::GroupStage);
    let first = submit(&mut club, group, opening());
    let id = first.senior[0].player;
    let main = club.teams.main_mut().unwrap();
    let mut moved = main.players.take_player(&id).unwrap();
    assert!(first.admits(&moved));
    moved.begin_registration();
    main.players.add(moved);
    let second = submit(&mut club, group, opening() + Duration::days(7));
    let main = club.teams.main().unwrap();
    assert!(!second.admits(main.players.find(id).unwrap()));
    let renewed = submit(
        &mut club,
        review(2026, CompetitionStage::RoundOf16),
        opening() + Duration::days(80),
    );
    assert!(renewed.admits(club.teams.main().unwrap().players.find(id).unwrap()));
}

#[test]
fn an_omitted_domestic_keeper_cannot_be_pinned_or_owe_minutes_but_can_play_in_a_cup() {
    use crate::country::rules::registration::DomesticSheet;
    let mut club = club(1);
    let date = opening();
    let mut edition = review(2026, CompetitionStage::GroupStage).identity;
    edition.competition = CompetitionId::DomesticLeague(5);
    edition.association = AssociationId::Domestic(1);
    let mut keepers = Vec::new();
    for player in club.teams.players_mut() {
        player.country_id = if player.positions.is_goalkeeper() {
            2
        } else {
            1
        };
        if player.positions.is_goalkeeper() {
            keepers.push(player.id);
        }
    }
    assert!(keepers.len() > 1);
    DomesticSheet::submit(
        &mut club,
        edition,
        Registration::Passport { limit: 1 },
        date,
        None,
    );
    let list = club.domestic_squad.clone().unwrap();
    let mut pinned = None;
    for player in club.teams.players_mut().filter(|p| keepers.contains(&p.id)) {
        if list.admits(player, 1, date) {
            player.player_attributes.is_injured = true;
        } else {
            player.is_force_match_selection = true;
            pinned = Some(player.id);
        }
    }
    let id = pinned.unwrap();
    let opponent = TestTeam::new(20).club_id(2).build();
    let main = club.teams.main().unwrap();
    let side = MatchdaySide {
        competition_id: Some(edition.competition),
        team: main,
        club: Some(&club),
        opponent: &opponent,
        home: true,
        stakes: 1.0,
        competition: SelectionCompetition::League,
        derby: false,
        friendly: false,
        date,
        season_matches_played: None,
        cup_slug: None,
        bench_size: 9,
    };
    let player = main.players.find(id).unwrap();
    assert!(!EligibilityEvaluator::loan_opportunity(
        player,
        &side.selection_context().eligibility,
        date,
        false
    ));
    let sheet = MatchdayPool::competitive_squad(&side, &MatchdayCommitments::gather([], date));
    assert!(
        !sheet
            .main_squad
            .iter()
            .chain(&sheet.substitutes)
            .any(|p| p.id == id)
    );
    assert!(!sheet.selection_omissions.iter().any(|o| o.player_id == id));
    assert!(!sheet.overlooked.contains(&id));
    let cup = FixtureEligibility {
        competition: Some(CompetitionId::DomesticCup(7)),
        club_id: Some(1),
        cup_slug: Some("cup".into()),
        team_id: 10,
        ..Default::default()
    };
    assert!(EligibilityEvaluator::loan_opportunity(
        player, &cup, date, false
    ));
}

#[test]
fn parent_clause_depends_on_fixture_and_cannot_waive_unrelated_ineligibility() {
    use crate::PlayerClubContract;
    let mut club = club(1);
    let date = opening();
    let mut loan = PlayerClubContract::new_loan(0, TestDate::on(2027, 6, 30), 2, 20, 1);
    loan.started = Some(date);
    let mut p = club.teams.players_mut().next().unwrap().clone();
    p.contract_loan = Some(loan);
    let sheet = submit(&mut club, review(2026, CompetitionStage::GroupStage), date);
    assert!(sheet.admits(&p));
    let mut fixture = FixtureEligibility {
        opponent_club_id: Some(2),
        club_id: Some(1),
        team_id: 10,
        ..Default::default()
    };
    assert!(matches!(
        EligibilityEvaluator::evaluate(&p, &fixture, date, false),
        EligibilityDecision::HardBlocked {
            reason: EligibilityReason::LoanClause
        }
    ));
    fixture.family = CompetitionFamily::Continental;
    fixture.continental = Some(sheet);
    assert!(EligibilityEvaluator::loan_opportunity(
        &p, &fixture, date, false
    ));
    p.player_attributes.is_injured = true;
    assert!(!EligibilityEvaluator::loan_opportunity(
        &p, &fixture, date, false
    ));
}

#[test]
fn an_unregistered_pin_cannot_play_or_owe_minutes() {
    let mut club = club(1);
    let group = review(2026, CompetitionStage::GroupStage);
    let first = submit(&mut club, group, opening());
    let main = club.teams.main_mut().unwrap();
    let excluded = main.players.iter_mut().find(|p| !first.admits(p)).unwrap();
    excluded.is_force_match_selection = true;
    let id = excluded.id;
    let opponent = TestTeam::new(20).club_id(2).build();
    let main = club.teams.main().unwrap();
    let side = MatchdaySide {
        competition_id: None,
        team: main,
        club: Some(&club),
        opponent: &opponent,
        home: true,
        stakes: 0.6,
        competition: SelectionCompetition::ContinentalCup,
        derby: false,
        friendly: false,
        date: opening(),
        season_matches_played: None,
        cup_slug: Some((group.competition, Some(2026))),
        bench_size: 12,
    };
    let player = main.players.find(id).unwrap();
    let ctx = side.selection_context();
    assert!(matches!(
        EligibilityEvaluator::evaluate(player, &ctx.eligibility, opening(), false),
        EligibilityDecision::HardBlocked {
            reason: EligibilityReason::Unregistered
        }
    ));
    assert!(!EligibilityEvaluator::loan_opportunity(
        player,
        &ctx.eligibility,
        opening(),
        false
    ));
    let sheet = MatchdayPool::competitive_squad(&side, &MatchdayCommitments::gather([], opening()));
    assert_eq!(sheet.main_squad.len(), 11);
    assert!(
        !sheet
            .main_squad
            .iter()
            .chain(&sheet.substitutes)
            .any(|p| p.id == id)
    );
    assert!(!sheet.selection_omissions.iter().any(|o| o.player_id == id));
    assert!(!sheet.overlooked.contains(&id));
    let mut domestic = side;
    domestic.competition = SelectionCompetition::League;
    domestic.cup_slug = None;
    let league =
        MatchdayPool::competitive_squad(&domestic, &MatchdayCommitments::gather([], opening()));
    assert!(league.main_squad.iter().any(|p| p.id == id));
}

#[test]
fn emergency_cover_lasts_one_fixture() {
    let mut club = club(1);
    let group = review(2026, CompetitionStage::GroupStage);
    let first = submit(&mut club, group, opening());
    let main = club.teams.main_mut().unwrap();
    for p in main
        .players
        .iter_mut()
        .filter(|p| p.positions.is_goalkeeper())
    {
        p.player_attributes.is_injured = true;
    }
    main.players
        .add(player(800, PlayerPositionType::Goalkeeper));
    let mut injured = player(801, PlayerPositionType::Goalkeeper);
    injured.player_attributes.is_injured = true;
    main.players.add(injured);
    let without = submit(&mut club, group, opening() + Duration::days(6));
    assert!(without.cover.is_empty());
    let injured = club
        .teams
        .main()
        .unwrap()
        .players
        .iter()
        .find(|p| p.positions.is_goalkeeper() && first.admits(p))
        .unwrap()
        .id;
    assert!(club.approve_continental_keeper(KeeperApproval {
        edition: group.identity,
        club: 1,
        replacement: 800,
        injured,
        from: opening() + Duration::days(7),
        through: opening() + Duration::days(10),
        source: "association approval".to_owned(),
    }));
    let emergency = submit(&mut club, group, opening() + Duration::days(7));
    assert_eq!(emergency.cover.len(), 1);
    assert_eq!(emergency.cover[0].player, 800);
    for p in club.teams.players_mut().filter(|p| first.admits(p)) {
        p.player_attributes.is_injured = false;
    }
    let restored = submit(&mut club, group, opening() + Duration::days(14));
    assert!(restored.cover.is_empty());
    assert_eq!(restored.senior, first.senior);
}

#[test]
fn registration_decisions_are_distinct_from_matchdays() {
    let mut club = club(1);
    let group = review(2026, CompetitionStage::GroupStage);
    let first = submit(&mut club, group, opening());
    for days in [0, 7, 14] {
        submit(&mut club, group, opening() + Duration::days(days));
    }
    for p in club.teams.players_mut() {
        assert_eq!(
            p.mind.career.football.continental_exclusions,
            u8::from(!first.admits(p))
        );
    }
    let knockout = review(2026, CompetitionStage::RoundOf16);
    let day = opening() + Duration::days(21);
    let second = submit(&mut club, knockout, day);
    club.submit_continental_squad(
        group,
        2,
        opening(),
        &MatchdayCommitments::gather([], opening()),
    );
    assert!(
        club.continental_squads
            .for_match(knockout.competition, day)
            .is_some()
    );
    for p in club.teams.players_mut() {
        assert_eq!(
            p.mind.career.football.continental_exclusions,
            if second.admits(p) {
                0
            } else {
                1 + u8::from(!first.admits(p))
            }
        );
    }
}

#[test]
fn continental_opportunity_m11() {
    let mut club = club(1);
    let group = review(2026, CompetitionStage::GroupStage);
    let first = submit(&mut club, group, opening());
    let day = opening() + Duration::days(7);
    let last = submit(&mut club, review(2026, CompetitionStage::RoundOf16), day);
    let mut p = club
        .teams
        .players_mut()
        .find(|p| !first.admits(p) && !last.admits(p))
        .unwrap()
        .clone();
    let situation = MindSituation::neutral();
    p.review_objective(&situation, day, 1);
    assert_eq!(p.objective_request(day), None);
    let ctx = p.mind_context(day, Some(1));
    p.mind.pursue(
        GoalKind::PlayContinentalFootball,
        GoalOrigin::SelfDrive,
        GoalEvidence::default(),
        0.9,
        &ctx,
    );
    p.review_objective(&situation, day, 1);
    assert_eq!(
        p.objective_request(day),
        Some(PrivateTalkReason::ContinentalRegistration)
    );
    let stance = PlayerStance::neutral().with_mind(&p.mind, 0.0, MindClock::day(day));
    let appraise = |club: &Club, s: &PlayerStance| {
        let view = OfferView {
            continental_entry: club.continental_squads.open_to_signing(),
            projected_shares: Some((0.6, 0.4)),
            sporting_drop: -0.3,
            ..OfferView::neutral()
        };
        PlayerOfferAppraisal::appraise(s, &view, 0.0, &AppraisalConfig::default())
    };
    club.continental_squads.next = Some(last.review);
    let locked = appraise(&club, &stance);
    let untroubled = appraise(&club, &PlayerStance::neutral());
    let next = review(2027, CompetitionStage::GroupStage);
    club.continental_squads.next = Some(next);
    let fresh = appraise(&club, &stance);
    assert!(fresh.utility > locked.utility);
    assert_eq!(fresh.money, locked.money);
    assert_eq!(fresh.role, locked.role);
    assert_eq!(
        untroubled.utility,
        appraise(&club, &PlayerStance::neutral()).utility
    );
    let mut receiving = TestClub::new(1)
        .teams(vec![TestTeam::new(10).club_id(1).players(vec![p]).build()])
        .build();
    submit(&mut receiving, next, day + Duration::days(365));
    let p = receiving.teams.players_mut().next().unwrap();
    assert_eq!(p.mind.career.football.continental_exclusions, 0);
    assert!(p.mind.career.objective.is_none());
}

#[test]
fn reassignment_preserves_the_entry_and_signings_wait_for_review() {
    let mut club = club(1);
    let group = review(2026, CompetitionStage::GroupStage);
    let first = submit(&mut club, group, opening());
    let id = first.senior[3].player;
    let main = club.teams.main_mut().unwrap();
    let p = main.players.take_player(&id).unwrap();
    main.players.add(player(900, PlayerPositionType::Striker));
    club.teams.teams.push(
        TestTeam::new(12)
            .club_id(1)
            .team_type(TeamType::U20)
            .players(vec![p])
            .build(),
    );
    let held = submit(&mut club, group, opening() + Duration::days(7));
    assert!(held.admits(club.teams.by_id(12).players.find(id).unwrap()));
    assert!(!held.admits(club.teams.by_id(10).players.find(900).unwrap()));
}
