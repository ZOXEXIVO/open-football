use core::club::staff::PlayerMatchIntent;
use core::context::{NaiveDate, NaiveTime};
use core::r#match::squad::{SelectionCompetition, SelectionContext};
use core::r#match::{CompetitionKind, FootballEngine, MatchEngineConfig, MatchSquad};
use core::shared::fullname::FullName;
use core::{
    MatchTacticType, PersonAttributes, Player, PlayerAttributes, PlayerBuilder, PlayerCollection,
    PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills, Staff, StaffClubContract,
    StaffCollection, StaffPosition, StaffStatus, StaffStub, Tactics, Team, TeamBuilder,
    TeamReputation, TeamType, TrainingSchedule,
};
use rayon::prelude::*;
use std::time::Instant;

/// Two coaches pick from the same player records. Each pair plays with the
/// same match seed, independently of the order in which the pool takes it.
pub(super) struct SelectionReplay {
    home: [Team; 2],
    away: MatchSquad,
    date: NaiveDate,
}

#[derive(Debug, PartialEq, serde::Serialize)]
struct Decision {
    seed: u64,
    youth_coach: bool,
    eleven: Vec<u32>,
    bench: Vec<u32>,
    omissions: String,
    score: [u8; 2],
    changes: Vec<(u32, u32, u64)>,
    aerial_duels: u32,
    prospect_minutes: Option<u16>,
}

impl SelectionReplay {
    const FIRST_SEED: u64 = 1701;
    const PROSPECT: u32 = 119;

    fn player(id: u32, position: PlayerPositionType, ability: u8, age: i32) -> Player {
        let mut skills = PlayerSkills::flat_for_ability(ability);
        skills.physical.match_readiness = 16.0;
        let mut player = PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("Replay".into(), id.to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2026 - age, 1, 1).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(skills)
            .traits(vec![])
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position,
                    level: 20,
                }],
            })
            .player_attributes(PlayerAttributes {
                current_ability: ability,
                potential_ability: 160,
                condition: 9700,
                fitness: 9500,
                days_since_last_match: 6,
                ..Default::default()
            })
            .build()
            .unwrap();
        let (starts, rating) = if age < 20 { (3, 7.5) } else { (12, 6.9) };
        player.statistics.played = starts;
        for _ in 0..starts {
            player.statistics.record_match_rating(rating, 90, true);
        }
        player.training.sessions_completed = 12;
        player.training.training_performance = if age < 20 { 16.0 } else { 13.0 };
        player
    }

    fn coach(youth: bool) -> Staff {
        let mut coach = StaffStub::build();
        coach.id = if youth { 77 } else { 78 };
        coach.contract = Some(StaffClubContract::new(
            30000,
            NaiveDate::from_ymd_opt(2028, 6, 30).unwrap(),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        coach.staff_attributes.coaching.working_with_youngsters = if youth { 18 } else { 6 };
        coach.staff_attributes.mental.adaptability = if youth { 17 } else { 5 };
        coach.staff_attributes.mental.discipline = if youth { 7 } else { 18 };
        coach.staff_attributes.knowledge.judging_player_ability = 16;
        coach.staff_attributes.knowledge.judging_player_potential = 14;
        coach
    }

    fn team(id: u32, youth: bool) -> Team {
        use PlayerPositionType::*;
        let tactics = Tactics::new(MatchTacticType::T442);
        let mut players: Vec<_> = tactics
            .positions()
            .iter()
            .enumerate()
            .map(|(i, &pos)| Self::player(id * 100 + i as u32, pos, 134, 27))
            .collect();
        for (i, pos) in [
            Goalkeeper,
            DefenderCenter,
            DefenderRight,
            MidfielderCenter,
            MidfielderRight,
            Striker,
            MidfielderLeft,
            DefenderLeft,
            DefenderLeft,
        ]
        .into_iter()
        .enumerate()
        {
            let prospect = i == 8;
            players.push(Self::player(
                id * 100 + 11 + i as u32,
                pos,
                if prospect { 131 } else { 124 },
                if prospect { 18 } else { 25 },
            ));
        }
        TeamBuilder::new()
            .id(id)
            .club_id(id)
            .league_id(Some(1))
            .name(format!("Replay {id}"))
            .slug(format!("replay-{id}"))
            .team_type(TeamType::Main)
            .players(PlayerCollection::new(players))
            .staffs(StaffCollection::new(vec![Self::coach(youth)]))
            .tactics(Some(tactics))
            .reputation(TeamReputation::new(4500, 4500, 4500))
            .training_schedule(TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            ))
            .build()
            .unwrap()
    }

    fn context(date: NaiveDate) -> SelectionContext {
        SelectionContext {
            date,
            match_importance: 1.0,
            competition: SelectionCompetition::DomesticCup {
                round: 6,
                total_rounds: 6,
                own_reputation: 4500,
                opponent_reputation: 4500,
            },
            ..Default::default()
        }
    }

    fn new() -> Self {
        let date = NaiveDate::from_ymd_opt(2026, 5, 23).unwrap();
        let away = Self::team(2, false).get_enhanced_match_squad(&[], &Self::context(date));
        let cautious = Self::team(1, false);
        let mut youth = cautious.clone();
        youth.staffs = StaffCollection::new(vec![Self::coach(true)]);
        Self {
            home: [cautious, youth],
            away,
            date,
        }
    }

    fn decide(&self, seed: u64, youth_coach: bool) -> Decision {
        let mut home = self.home[usize::from(youth_coach)]
            .get_enhanced_match_squad(&[], &Self::context(self.date));
        let snapshot = home.coach_snapshot.as_mut().expect("named coach");
        snapshot.player_intents.insert(
            Self::PROSPECT,
            PlayerMatchIntent {
                development: true,
                owed: 1.0,
                room: 0.0,
                cameo_from: 75,
                minimum_lead: 2,
                ..Default::default()
            },
        );
        let eleven = home.main_squad.iter().map(|p| p.id).collect();
        let bench = home.substitutes.iter().map(|p| p.id).collect();
        let omissions = serde_json::to_string(&home.selection_omissions).unwrap();
        let result = FootballEngine::<840, 545>::play_with_config(
            home,
            self.away.clone(),
            MatchEngineConfig {
                today: self.date,
                competition: CompetitionKind::DomesticCup,
                is_knockout: true,
                ..MatchEngineConfig::seeded(seed)
            },
        );
        let (attempts, wins) =
            result
                .player_stats
                .values()
                .fold((0u32, 0u32), |(attempts, wins), line| {
                    let duels = line.aerial_duels.expect("full-engine duel coverage");
                    assert!(duels.wins <= duels.attempts);
                    (
                        attempts + u32::from(duels.attempts),
                        wins + u32::from(duels.wins),
                    )
                });
        assert_eq!(
            attempts,
            wins * 2,
            "one winner for two contestants, seed {seed}"
        );
        let score = result.score.unwrap();
        Decision {
            seed,
            youth_coach,
            eleven,
            bench,
            omissions,
            score: [score.home_team.get(), score.away_team.get()],
            aerial_duels: wins,
            changes: result
                .substitutions
                .iter()
                .map(|s| (s.player_out_id, s.player_in_id, s.match_time_ms))
                .collect(),
            prospect_minutes: result
                .player_stats
                .get(&Self::PROSPECT)
                .map(|p| p.minutes_played),
        }
    }

    fn batch(&self, workers: usize, first: u64, pairs: usize) -> Vec<Decision> {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let start = Instant::now();
        let rows: Vec<_> = pool.install(|| {
            (0..pairs * 2)
                .into_par_iter()
                .map(|i| self.decide(first + (i / 2) as u64, i % 2 == 1))
                .collect()
        });
        let elapsed = start.elapsed().as_secs_f64();
        println!(
            "workers={workers} cases={} elapsed_s={elapsed:.3} cases_per_second={:.2}",
            rows.len(),
            rows.len() as f64 / elapsed
        );
        rows
    }

    pub(super) fn run(args: &[String]) {
        let workers = std::thread::available_parallelism().unwrap().get();
        let pairs = args
            .first()
            .map_or(workers, |s| s.parse().expect("pair count"));
        let seed = args
            .get(1)
            .map_or(Self::FIRST_SEED, |s| s.parse().expect("first seed"));
        assert!(pairs > 0);
        let inputs = Self::new();
        let serial = inputs.batch(1, seed, pairs);
        let parallel = inputs.batch(workers, seed, pairs);
        for (a, b) in serial.iter().zip(&parallel) {
            assert_eq!(
                a, b,
                "selection_replay 1 {} youth_coach={}",
                a.seed, a.youth_coach
            );
            println!("{}", serde_json::to_string(a).unwrap());
        }
    }
}
