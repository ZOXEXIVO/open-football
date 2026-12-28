use super::*;
mod loans;
use crate::TrainingType;
use crate::club::staff::PlayerMatchIntent;
use crate::club::staff::perception::{FootballObserver, RoleAssessment};
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::league::LeagueResult;
use crate::r#match::CompetitionKind;
use crate::r#match::FixtureContext;
use crate::r#match::Match;
use crate::r#match::MatchResult;
use crate::r#match::PlayerMatchEndStats;
use crate::r#match::engine::substitution::substitutions::Substitutions;
use crate::r#match::engine::{MatchContext, MatchField};
use crate::r#match::{MatchPlayerCollection, MatchSquad, Score, TeamScore};
use crate::transfers::scouting::ScoutingPass;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};
use crate::transfers::{ScoutMatchAssignment, ScoutingAssignment};
use crate::utils::random::engine::RandomEngine;
use crate::world::SimulatorData;
use crate::{Country, StaffClubContract, StaffPosition, StaffStatus};
use rayon::prelude::*;
use std::env::var;
use std::thread::available_parallelism;
use std::time::Instant;

type ScoutReading = (u32, u8, u8, u32);

struct TouchlineCase {
    country: Country,
    coaches: [Staff; 2],
    date: NaiveDate,
}

#[derive(Debug, PartialEq)]
struct Decisions {
    seed: u64,
    starts: [Vec<u32>; 2],
    late_changes: [Vec<(u32, u32)>; 2],
    fullbacks_by_duty: [u32; 2],
    scout_readings: Vec<ScoutReading>,
    next_starters: Vec<u32>,
    duty_splits: usize,
    result_score: (u8, u8),
    minutes: Vec<(u32, u16)>,
}

impl TouchlineCase {
    const SENIOR: u32 = 801;
    const PROSPECT: u32 = 802;
    const DATE_SEED: u64 = 1701;

    fn new() -> Self {
        let date = TestDate::on(2026, 5, 23);
        let tactics = Tactics::new(MatchTacticType::T442);
        let mut players: Vec<_> = tactics
            .positions()
            .iter()
            .enumerate()
            .filter(|(_, pos)| **pos != PlayerPositionType::DefenderLeft)
            .map(|(i, pos)| Self::player(100 + i as u32, *pos, 26, 132, date))
            .collect();
        // The rest of the XI are established in their own shirts. The two
        // full-backs compete for one place, without a second vacancy at centre-back.
        for starter in &mut players {
            TestDisplay::at_level(starter, date, 124);
        }
        let mut senior = Self::player(
            Self::SENIOR,
            PlayerPositionType::DefenderLeft,
            28,
            135,
            date,
        );
        senior.skills.technical.tackling = 18.0;
        senior.skills.mental.positioning = 18.0;
        let mut prospect = Self::player(
            Self::PROSPECT,
            PlayerPositionType::DefenderLeft,
            18,
            132,
            date,
        );
        prospect.skills.technical.crossing = 18.0;
        prospect.skills.physical.acceleration = 18.0;
        Self::fullback_evidence(&mut senior, date, false, 7.35);
        Self::fullback_evidence(&mut prospect, date, true, 7.85);
        players.extend([senior, prospect]);
        let mut team = TestTeam::new(20).club_id(2).players(players).build();
        team.tactics = Some(tactics.clone());
        let away = TestTeam::new(30)
            .club_id(3)
            .players(
                tactics
                    .positions()
                    .iter()
                    .enumerate()
                    .map(|(i, pos)| Self::player(300 + i as u32, *pos, 26, 132, date))
                    .collect(),
            )
            .build();
        let mut buyer = TestClub::new(1).reputation(6000).build();
        buyer
            .transfer_plan
            .scouting_assignments
            .push(ScoutingAssignment::new(
                7,
                70,
                Some(501),
                PlayerPositionType::DefenderLeft,
                105,
                16,
                32,
                2_000_000.0,
            ));
        buyer
            .transfer_plan
            .scout_match_assignments
            .push(ScoutMatchAssignment {
                scout_staff_id: 501,
                target_team_id: 20,
                target_club_id: 2,
                linked_assignment_ids: vec![7],
                last_attended: None,
            });
        let country = TestCountry::new(1)
            .clubs(vec![
                buyer,
                TestClub::new(2).teams(vec![team]).build(),
                TestClub::new(3).teams(vec![away]).build(),
            ])
            .build();
        let mut coaches = [
            TestCoach::build(5, 8, 15, 5, 8, 10, 18, 18),
            TestCoach::good_youth(),
        ];
        use crate::club::staff::CoachingStyle;
        coaches[0].coaching_style = CoachingStyle::Authoritarian;
        coaches[1].coaching_style = CoachingStyle::Transformational;
        coaches[1].staff_attributes.coaching.attacking = 19;
        coaches[1].staff_attributes.coaching.technical = 19;
        coaches[1].staff_attributes.coaching.defending = 5;
        for (i, coach) in coaches.iter_mut().enumerate() {
            coach.id = 77 + i as u32;
            coach.contract = Some(StaffClubContract::new(
                30000,
                TestDate::on(2028, 6, 30),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
        }
        Self {
            country,
            coaches,
            date,
        }
    }

    fn player(
        id: u32,
        position: PlayerPositionType,
        age: u8,
        ability: u8,
        date: NaiveDate,
    ) -> Player {
        let mut p = TestPlayer::new(id)
            .on(date)
            .position(position)
            .age(age)
            .ability(ability)
            .skills_match_ability()
            .fit()
            .contract_until(1200, TestDate::on(2028, 6, 30))
            .build();
        p.traits.clear();
        p.skills.physical.match_readiness = 16.0;
        p.player_attributes.days_since_last_match = 6;
        p.player_attributes.fitness = 9500;
        p.training.sessions_completed = 12;
        p.training.training_performance = if age < 20 { 16.0 } else { 13.0 };
        p.statistics.played = if age < 20 { 3 } else { 12 };
        for _ in 0..p.statistics.played {
            p.statistics
                .record_match_rating(if age < 20 { 7.5 } else { 6.9 }, 90, true);
        }
        p
    }

    fn fullback_evidence(player: &mut Player, date: NaiveDate, reserve: bool, grade: f32) {
        use crate::club::player::statistics::TestDisplay;
        use crate::club::player::training::{
            SessionReport, observation::TrainingPlace, result::PlayerTrainingResult,
        };
        let position = PlayerPositionType::DefenderLeft;
        for i in 1..=if reserve { 4 } else { 15 } {
            let at = date - chrono::Duration::days(i * 5);
            let mut line = PlayerMatchEndStats::neutral(position.position_group(), 90, grade);
            line.crosses_attempted = if reserve { 6 } else { 1 };
            line.crosses_completed = if reserve && grade > 7.0 { 5 } else { 0 };
            line.tackles = if reserve { 3 } else { 5 };
            line.interceptions = if reserve { 0 } else { 4 };
            let team = if reserve {
                TeamType::Reserve
            } else {
                TeamType::Main
            };
            TestDisplay::record_for_team(player, at, position, &line, team);
        }
        if reserve {
            for i in 1..=8 {
                let at = date - chrono::Duration::days(i);
                let mut result = PlayerTrainingResult::empty(player.id);
                result.report = Some(SessionReport {
                    drill: None,
                    registration: player.registration,
                    date: at,
                    place: TrainingPlace {
                        club: Some(2),
                        team: Some(20),
                    },
                    coach: 55,
                    position,
                    session: TrainingType::Crossing,
                    ordinal: 0,
                    grade: if grade > 7.0 { 14.5 } else { 6.0 },
                });
                result.apply_to_player(player, at);
            }
        }
    }

    fn context(&self) -> SelectionContext {
        SelectionContext {
            date: self.date,
            match_importance: 1.0,
            competition: SelectionCompetition::DomesticCup {
                round: 6,
                total_rounds: 6,
                own_reputation: 4500,
                opponent_reputation: 4500,
            },
            ..SelectionContext::default()
        }
    }

    fn late(&self, seed: u64, home: &MatchSquad, away: &MatchSquad, lead: u8) -> Vec<(u32, u32)> {
        let players = MatchPlayerCollection::from_squads(home, away);
        let mut field = MatchField::new(840, 545, home.clone(), away.clone());
        let mut context =
            MatchContext::new_with_seed(&field, players, Score::new(20, 30), false, false, seed);
        context.score.home_team = TeamScore::new_with_score(20, lead);
        context.total_match_time = 87 * 60_000;
        let left_back = field
            .players
            .iter_mut()
            .find(|p| {
                p.team_id == 20
                    && p.tactical_position.current_position == PlayerPositionType::DefenderLeft
            })
            .unwrap();
        left_back.player_attributes.condition = 4200;
        let candidate = home
            .substitutes
            .iter()
            .find(|p| p.tactical_position.current_position == PlayerPositionType::DefenderLeft)
            .unwrap();
        field
            .home_coach_snapshot
            .as_mut()
            .unwrap()
            .player_intents
            .insert(
                candidate.id,
                PlayerMatchIntent {
                    room: 1.0,
                    owed: 1.0,
                    development: candidate.id == Self::PROSPECT,
                    minimum_lead: 2,
                    cameo_from: 75,
                    succeeds: Some(left_back.id),
                    trial: None,
                },
            );
        Substitutions::process(&mut field, &mut context, 5, self.date);
        context
            .substitutions
            .iter()
            .filter(|s| s.team_id == 20)
            .map(|s| (s.player_out_id, s.player_in_id))
            .collect()
    }

    fn decide(&self, seed: u64) -> Decisions {
        use super::super::role_duty::{RoleDutyFitScorer, TacticalDuty};
        let mut country = self.country.clone();
        let team = &mut country.clubs[1].teams.teams[0];
        let squads = self.coaches.each_ref().map(|coach| {
            team.staffs = StaffCollection::new(vec![coach.clone()]);
            team.get_enhanced_match_squad(&[], &self.context())
        });
        let starts = squads
            .each_ref()
            .map(|s| s.main_squad.iter().map(|p| p.id).collect());
        let slot = PlayerPositionType::DefenderLeft;
        let fullbacks_by_duty = [TacticalDuty::Attack, TacticalDuty::Defend].map(|duty| {
            team.players
                .iter()
                .filter(|p| p.position() == slot)
                .max_by(|a, b| {
                    RoleDutyFitScorer::score(a, slot, duty)
                        .total_cmp(&RoleDutyFitScorer::score(b, slot, duty))
                        .then_with(|| b.id.cmp(&a.id))
                })
                .unwrap()
                .id
        });
        let home = &squads[1];
        let away = country.clubs[2].teams.teams[0].get_enhanced_match_squad(&[], &self.context());
        let late_changes = [2, 0].map(|lead| self.late(seed, home, &away, lead));
        let id = format!("cup-{seed}");
        let mut fixture = FixtureContext::new(&id, self.date, CompetitionKind::DomesticCup, true);
        fixture.seed = seed;
        let result = Match::make(id, 1, "replay-cup", home.clone(), away, fixture).play();
        let result_score = (result.score.home_team.get(), result.score.away_team.get());
        let mut minutes: Vec<_> = result
            .details
            .as_ref()
            .unwrap()
            .player_stats
            .iter()
            .map(|(&id, line)| (id, line.minutes_played))
            .collect();
        minutes.sort_unstable();
        let (scout_readings, next_starters, duty_splits) =
            self.settle(country.clone(), result.clone());
        if seed == Self::DATE_SEED {
            for change in 0..3 {
                let mut changed = country.clone();
                for player in &mut changed.clubs[1].teams.teams[0].players.players {
                    match change {
                        0 => {
                            player.skills = PlayerSkills::flat_for_ability(if player.id % 2 == 0 {
                                199
                            } else {
                                2
                            })
                        }
                        1 => {
                            player.player_attributes.current_ability =
                                200 - player.player_attributes.current_ability.min(199)
                        }
                        _ => {
                            player.player_attributes.potential_ability =
                                200 - player.player_attributes.potential_ability.min(199)
                        }
                    }
                }
                let repeat = self.settle(changed, result.clone());
                assert_eq!(
                    (&repeat.0, &repeat.1, repeat.2),
                    (&scout_readings, &next_starters, duty_splits),
                    "seed {seed}, hidden input {change}"
                );
            }
        }
        Decisions {
            seed,
            starts,
            late_changes,
            fullbacks_by_duty,
            scout_readings,
            next_starters,
            duty_splits,
            result_score,
            minutes,
        }
    }

    /// Compare duties on the same settled line, with the grade, minutes,
    /// opponent and observer held fixed. Only the actions differ in relevance.
    fn duty_splits(&self, country: &Country, fixture: &str) -> usize {
        use super::super::role_duty::TacticalDuty;
        country.clubs[1].teams.teams[0]
            .players
            .iter()
            .filter(|player| {
                let Some(row) = player
                    .public_appearances(self.date)
                    .find(|row| row.context.fixture_id.as_deref() == Some(fixture))
                else {
                    return false;
                };
                let Some(slot) = row.position else {
                    return false;
                };
                let read = |duty| {
                    RoleAssessment::fixture(
                        player.id,
                        row,
                        slot,
                        duty,
                        FootballObserver::Public,
                        self.date,
                    )
                    .for_shirt()
                };
                read(TacticalDuty::Defend)
                    .zip(read(TacticalDuty::Support))
                    .is_some_and(|(a, b)| (a.level - b.level).abs() > 0.1)
            })
            .count()
    }

    fn settle(
        &self,
        country: Country,
        mut result: MatchResult,
    ) -> (Vec<ScoutReading>, Vec<u32>, usize) {
        let mut world = SimulatorData::new(
            self.date.and_hms_opt(15, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
            GlobalCompetitions::new(vec![]),
        );
        let played = result.details.as_ref().unwrap();
        let cameos: Vec<_> = played
            .substitutions
            .iter()
            .filter(|s| s.team_id == 20 && [Self::SENIOR, Self::PROSPECT].contains(&s.player_in_id))
            .map(|s| {
                (
                    s.player_in_id,
                    u32::from(played.player_stats[&s.player_in_id].minutes_played),
                )
            })
            .collect();
        LeagueResult::process_cup_match(&mut result, &mut world);
        let country = world.country_mut(1).unwrap();
        ScoutingPass::process_match_scouting(country, self.date);
        let assignment = &country.clubs[0].transfer_plan.scouting_assignments[0];
        for (id, minutes) in cameos {
            let player = country.clubs[1].teams.teams[0].players.find(id).unwrap();
            let appearance = player
                .public_appearances(self.date)
                .find(|row| row.context.fixture_id.as_deref() == Some(&result.id))
                .unwrap();
            assert_eq!(appearance.minutes, Some(minutes));
            assert_eq!(appearance.starts, Some(0));
            let reading = assignment
                .observations
                .iter()
                .find(|row| row.player_id == id);
            let assessed = RoleAssessment::fixture(
                id,
                appearance,
                assignment.target_position,
                assignment.duty,
                FootballObserver::Public,
                self.date,
            )
            .for_shirt();
            let reading = reading.unwrap_or_else(|| {
                panic!(
                    "missing scout report for {id} in {}, {:?} for {minutes} minutes; reports {:?}",
                    result.id,
                    appearance.position,
                    assignment
                        .observations
                        .iter()
                        .map(|r| r.player_id)
                        .collect::<Vec<_>>(),
                )
            });
            let visit = reading
                .fixtures
                .iter()
                .find(|f| f.evidence.example.context.fixture_id.as_deref() == Some(&result.id))
                .unwrap();
            assert_eq!(visit.evidence.example.minutes, Some(minutes));
            // A scout can file the visit and retain his judgement from
            // earlier games without inventing a grade for a brief cameo.
            let (_, opinion) = visit.scouts.iter().find(|r| r.0 == 501).unwrap();
            assert_eq!(opinion.date, self.date);
            assert_eq!(
                opinion.fixture.is_some(),
                assessed.is_some(),
                "fixture assessment of {id} in {} after {minutes} minutes",
                result.id
            );
        }
        let mut next = self.context();
        next.date += chrono::Duration::days(7);
        let next_starters = country.clubs[1].teams.teams[0]
            .get_enhanced_match_squad(&[], &next)
            .main_squad
            .iter()
            .map(|p| p.id)
            .collect();
        let mut scout_readings: Vec<_> = country.clubs[0].transfer_plan.scouting_assignments[0]
            .observations
            .iter()
            .map(|o| {
                (
                    o.player_id,
                    o.assessed_ability,
                    o.assessed_potential,
                    o.confidence.to_bits(),
                )
            })
            .collect();
        scout_readings.sort_unstable_by_key(|r| r.0);
        (
            scout_readings,
            next_starters,
            self.duty_splits(country, &result.id),
        )
    }

    fn cup_left_backs(&self) -> [u32; 2] {
        let ctx = self.context();
        assert_eq!(ctx.room(), 0.0);
        self.coaches.each_ref().map(|coach| {
            let mut team = self.country.clubs[1].teams.teams[0].clone();
            team.staffs = StaffCollection::new(vec![coach.clone()]);
            team.get_enhanced_match_squad(&[], &ctx)
                .main_squad
                .iter()
                .find(|p| p.tactical_position.current_position == PlayerPositionType::DefenderLeft)
                .unwrap()
                .id
        })
    }

    fn batch(&self, workers: usize, first: u64, count: usize) -> Vec<Decisions> {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let start = Instant::now();
        let result = pool.install(|| {
            (0..count)
                .into_par_iter()
                .map(|i| {
                    let seed = first + i as u64;
                    RandomEngine::with_country_stream(seed, || self.decide(seed))
                })
                .collect()
        });
        let elapsed = start.elapsed().as_secs_f64();
        println!(
            "first_seed={first} workers={workers} cases={count} elapsed_s={elapsed:.6} cases_per_second={:.2}",
            count as f64 / elapsed
        );
        result
    }
}

#[test]
#[cfg_attr(
    not(feature = "match-stub"),
    ignore = "optimized full-engine comparison runs independently of the unit suite"
)]
fn controlled_selection_replay() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let inputs = RandomEngine::with_country_stream(1, TouchlineCase::new);
    let workers = available_parallelism().unwrap().get();
    let case = var("OF_REPLAY_SEED")
        .ok()
        .map(|s| s.parse().expect("case seed"));
    let first = case.unwrap_or(TouchlineCase::DATE_SEED);
    let count = if case.is_some() { 1 } else { workers.max(32) };
    let serial = inputs.batch(1, first, count);
    let parallel = inputs.batch(workers, first, count);
    for (a, b) in serial.iter().zip(&parallel) {
        assert_eq!(a, b, "OF_REPLAY_SEED={}", a.seed);
        assert!(a.starts.iter().all(|xi| xi.len() == 11), "seed={}", a.seed);
        assert!(!a.scout_readings.is_empty(), "seed={}", a.seed);
    }
    if case.is_none() {
        let splits = serial.iter().map(|d| d.duty_splits).sum::<usize>();
        println!("role-sensitive appearances={splits}");
        if !cfg!(feature = "match-stub") {
            assert!(
                splits > 0,
                "full-engine actions never affected the assessed duty"
            );
        }
        assert!(serial.iter().any(|d| d.scout_readings.iter().any(|obs| {
            !d.starts[1].contains(&obs.0)
                && d.minutes
                    .iter()
                    .any(|(id, m)| *id == obs.0 && *m > 0 && *m < 90)
        })));
    }
    println!("{:?}", serial[0]);
}

#[test]
fn the_cup_final_shirt_is_won_on_today_s_evidence() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let mut case = RandomEngine::with_country_stream(1, TouchlineCase::new);
    let picks = case.cup_left_backs();
    assert_eq!(picks, [TouchlineCase::SENIOR, TouchlineCase::PROSPECT]);
    let prospect = case.country.clubs[1].teams.teams[0]
        .players
        .find_mut(TouchlineCase::PROSPECT)
        .unwrap();
    prospect.player_attributes.current_ability = 198;
    prospect.player_attributes.potential_ability = 1;
    prospect.skills = PlayerSkills::flat_for_ability(197);
    assert_eq!(case.cup_left_backs(), picks);
    let prospect = case.country.clubs[1].teams.teams[0]
        .players
        .find_mut(TouchlineCase::PROSPECT)
        .unwrap();
    TouchlineCase::fullback_evidence(prospect, case.date, true, 5.2);
    assert_eq!(case.cup_left_backs(), [TouchlineCase::SENIOR; 2]);
}

#[test]
fn the_census_control_preserves_the_final_team_sheet_and_rng() {
    use crate::club::player::mind::observation::CareerComparison;

    let _seed = RandomEngine::hold_seed_for_test(17);
    let case = RandomEngine::with_country_stream(1, TouchlineCase::new);
    let replay = |control| {
        CareerComparison::fixture(control, None, || {
            RandomEngine::with_country_stream(2, || {
                (case.cup_left_backs(), RandomEngine::gen_f32())
            })
        })
    };
    let baseline = replay(true);
    assert_eq!(baseline.0, [TouchlineCase::SENIOR, TouchlineCase::PROSPECT]);
    assert_eq!(replay(false), baseline);
}

#[test]
fn web_readings_and_hidden_skills_do_not_change_the_sheet_or_omissions() {
    use crate::club::staff::perception::CoachEye;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let case = RandomEngine::with_country_stream(1, TouchlineCase::new);
    let mut team = case.country.clubs[1].teams.teams[0].clone();
    team.staffs = StaffCollection::new(vec![case.coaches[1].clone()]);
    let sheet = |t: &Team| {
        RandomEngine::with_country_stream(910, || {
            let squad = t.get_enhanced_match_squad(&[], &case.context());
            let ids = |players: &[MatchPlayer]| players.iter().map(|p| p.id).collect::<Vec<_>>();
            assert_eq!(squad.main_squad.len(), 11);
            (
                ids(&squad.main_squad),
                ids(&squad.substitutes),
                format!("{:?}", squad.selection_omissions),
            )
        })
    };
    let original = sheet(&team);
    for p in &mut team.players.players {
        let _ = CoachEye::ratings(
            p,
            team.staffs.head_coach(),
            Some(team.club_id),
            Some(team.id),
            case.date,
        );
        p.player_attributes.current_ability = 2;
        p.player_attributes.potential_ability = 195;
        p.skills = PlayerSkills::flat_for_ability(197);
    }
    assert_eq!(sheet(&team), original);
    let prospect = team.players.find_mut(TouchlineCase::PROSPECT).unwrap();
    for day in 1..=15 {
        TestDisplay::record(
            prospect,
            case.date - Duration::days(day * 2),
            PlayerPositionType::DefenderLeft,
            5.1,
        );
    }
    let revised = sheet(&team);
    assert_ne!(original.0, revised.0);
    assert!(revised.0.contains(&TouchlineCase::SENIOR));
}

#[test]
fn changing_the_fullback_job_reorders_the_chart_and_filed_evidence_stays_put() {
    use crate::club::staff::coach::SquadDepthChart;
    use crate::club::staff::perception::CoachProfile;
    use rustc_hash::FxHashMap;
    let case = TouchlineCase::new();
    let team = &case.country.clubs[1].teams.teams[0];
    let players = team.players.iter().collect::<Vec<_>>();
    let slot = PlayerPositionType::DefenderLeft;
    let first = |shape| {
        let chart =
            SquadDepthChart::build(&players, &Tactics::new(shape), None, None, 0.0, case.date);
        chart.shirts().iter().find(|s| s.slot == slot).unwrap().men[0].0
    };
    assert_eq!(first(MatchTacticType::T442), TouchlineCase::SENIOR);
    assert_eq!(first(MatchTacticType::T433), TouchlineCase::PROSPECT);
    let mut coach = case.coaches[0].clone();
    let profile = CoachProfile::from_staff(&coach);
    let p = team.players.find(TouchlineCase::PROSPECT).unwrap();
    let duty = TacticalDuty::for_shirt(slot, Some(&Tactics::new(MatchTacticType::T433)));
    let assessment = RoleAssessment::read(
        p,
        slot,
        duty,
        FootballObserver::External(&profile),
        case.date,
    );
    let mut reads = FxHashMap::default();
    reads.insert(p.id, (slot, assessment));
    let memory = &mut coach.coach_memory;
    assert!(memory.file_match(team.id, "cup", "final", case.date, &reads));
    assert!(!memory.file_match(team.id, "cup", "final", case.date, &reads));
    reads.clear();
    assert!(memory.file_match(
        team.id,
        "cup",
        "next",
        case.date.succ_opt().unwrap(),
        &reads
    ));
    let filed = memory.filed_for(team.id, "cup", "final").unwrap();
    assert_eq!(filed.len(), 1);
    assert_eq!(
        (filed[0].date, filed[0].duty),
        (case.date, TacticalDuty::Attack)
    );
    assert_eq!(Some(filed[0].level), assessment.for_shirt());
}

#[test]
fn the_coach_can_split_a_close_pair_before_a_plan_review() {
    use crate::club::staff::perception::AbilityEstimator;
    let seed = RandomEngine::hold_seed_for_test(17);
    let case = RandomEngine::with_country_stream(1, TouchlineCase::new);
    let mut team = case.country.clubs[1].teams.teams[0].clone();
    let mut coach = case.coaches[0].clone();
    coach.staff_attributes.knowledge.judging_player_ability = 20;
    team.staffs = StaffCollection::new(vec![coach]);
    let pick = |team: &Team| {
        RandomEngine::with_country_stream(53, || {
            team.get_enhanced_match_squad(&[], &case.context())
                .main_squad
                .iter()
                .find(|p| p.tactical_position.current_position == PlayerPositionType::DefenderLeft)
                .unwrap()
                .id
        })
    };
    let identical = team.players.find(TouchlineCase::SENIOR).unwrap().clone();
    let twin = team.players.find_mut(TouchlineCase::PROSPECT).unwrap();
    *twin = identical;
    twin.id = TouchlineCase::PROSPECT;
    for (a, b) in [(121, 131), (131, 121)] {
        for (id, level) in [(TouchlineCase::SENIOR, a), (TouchlineCase::PROSPECT, b)] {
            let p = team.players.find_mut(id).unwrap();
            p.statistics = Default::default();
            p.training_history = Default::default();
            TestDisplay::at_level(p, case.date, level);
            let reading = AbilityEstimator::on(p, case.date).for_shirt().unwrap();
            assert!((115.0..132.0).contains(&reading.level));
        }
        assert_eq!(
            pick(&team),
            if a > b {
                TouchlineCase::SENIOR
            } else {
                TouchlineCase::PROSPECT
            }
        );
    }
    drop(seed);
}
