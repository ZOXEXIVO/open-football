use super::*;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::r#match::squad::selection::model::EligibilityReason;
use crate::r#match::squad::selection::observation::{
    CandidateEligibility, LoanConsideration, LoanOmission, SelectionObservation, SelectionObserver,
    SelectionPool,
};
use rayon::ThreadPoolBuilder;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct LoanSheets(Mutex<BTreeMap<u32, LoanConsideration>>);

#[derive(Debug, PartialEq)]
struct LoanResult {
    starters: Vec<u32>,
    bench: Vec<u32>,
    entered: Vec<u32>,
    minutes: [u16; 3],
    score: [u8; 2],
    next: f64,
}

impl SelectionObserver for LoanSheets {
    fn selected(&self, pool: SelectionPool<'_>) -> u64 {
        for p in pool.team.players.iter() {
            if let Some(view) = pool.consideration(p) {
                self.0.lock().unwrap().insert(p.id, view);
            }
        }
        1
    }
}

impl TouchlineCase {
    const STARTER: u32 = 901;
    const ROTATION: u32 = 902;
    const KEEPER: u32 = 903;

    fn loan_fixture(&self, injury: bool) -> Team {
        use PlayerPositionType::*;
        let mut team = self.country.clubs[1].teams.teams[0].clone();
        team.reputation = TeamReputation::new(9500, 9500, 9500);
        team.staffs = StaffCollection::new(vec![self.coaches[0].clone()]);
        team.players.players.retain(|p| p.id != Self::PROSPECT);
        for p in team.players.iter_mut() {
            if p.position() == DefenderLeft {
                p.statistics = Default::default();
                TestDisplay::at_level(p, self.date, 70);
            }
        }
        // A full bench removes emergency promotion for the young full-back.
        for (i, &position) in [
            Goalkeeper,
            DefenderCenter,
            DefenderRight,
            MidfielderCenter,
            MidfielderLeft,
            Striker,
            Striker,
        ]
        .iter()
        .enumerate()
        {
            let mut p = Self::player(920 + i as u32, position, 27, 105, self.date);
            TestDisplay::at_level(&mut p, self.date, 105);
            team.players.add(p);
        }
        for (id, position, age, level, share) in [
            (Self::STARTER, DefenderLeft, 18, 88, 0.70),
            (Self::ROTATION, MidfielderRight, 24, 112, 0.35),
            (Self::KEEPER, Goalkeeper, 29, 180, 0.70),
        ] {
            let mut p = Self::player(id, position, age, level, self.date);
            TestDisplay::at_level(&mut p, self.date, level);
            let mut loan = PlayerClubContract::new_loan(
                1000,
                self.date + Duration::days(180),
                9,
                90,
                team.club_id,
            );
            loan.loan_playing_time = Some(BorrowerPlayingTime {
                position,
                position_slot: 0,
                share,
                status: if share > 0.5 {
                    PlayerSquadStatus::FirstTeamRegular
                } else {
                    PlayerSquadStatus::FirstTeamSquadRotation
                },
            });
            p.contract_loan = Some(loan);
            p.player_attributes.is_injured = id == Self::KEEPER && injury;
            team.players.add(p);
        }
        team
    }

    fn loan_replay(&self, injury: bool, observe: bool) -> LoanResult {
        let team = self.loan_fixture(injury);
        let mut ctx = self.context();
        ctx.bench_size = 7;
        let tactics = team.tactics();
        let coach = team.staffs.head_coach();
        let mut engine = ScoringEngine::for_fixture(coach, &team, &ctx);
        engine.prepare(
            &team.players.players(),
            coach,
            team.club_id,
            team.id,
            ctx.date,
        );
        let shirt = PlayerPositionType::DefenderLeft;
        let raw = |id| {
            engine.score_player_for_slot(
                team.players.find(id).unwrap(),
                shirt,
                shirt.position_group(),
                coach,
                &tactics,
                ctx.date,
                false,
                &[],
            )
        };
        assert!(
            raw(Self::STARTER) > raw(Self::SENIOR),
            "raw {} vs {}",
            raw(Self::STARTER),
            raw(Self::SENIOR)
        );
        let sheets = Arc::new(LoanSheets::default());
        let pick = || team.get_enhanced_match_squad(&[], &ctx);
        let home = if observe {
            SelectionObservation::observe_fixture(sheets.clone(), pick)
        } else {
            pick()
        };
        let away = self.country.clubs[2].teams.teams[0].get_enhanced_match_squad(&[], &ctx);
        let mut fixture =
            FixtureContext::new("loan-replay", ctx.date, CompetitionKind::DomesticCup, true);
        fixture.seed = Self::DATE_SEED;
        let result = Match::make("loan-replay".into(), 1, "cup", home, away, fixture).play();
        let details = result.details.unwrap();
        let side = details.left_team_players;
        if observe {
            let views = sheets.0.lock().unwrap();
            let omission = |id| {
                views[&id].omission(
                    side.main.contains(&id),
                    side.substitutes.contains(&id),
                    side.substitutes_used.contains(&id),
                )
            };
            assert_eq!(
                omission(Self::STARTER),
                Some(LoanOmission::OutsideStarterGroup)
            );
            assert!(views[&Self::ROTATION].ordinary && views[&Self::ROTATION].bench_pool);
            if injury {
                assert!(side.substitutes.contains(&Self::ROTATION));
                // A change in the match can change the coach's substitutions.
                // Exercise both outcomes on this sheet, then check the one
                // that occurred. LoanResult compares the actual substitutions
                // and minutes with the unobserved run across worker counts.
                let rotation = &views[&Self::ROTATION];
                assert_eq!(
                    rotation.omission(false, true, false),
                    Some(LoanOmission::UnusedSubstitute)
                );
                assert_eq!(rotation.omission(false, true, true), None);
                let entered = side.substitutes_used.contains(&Self::ROTATION);
                assert_eq!(
                    omission(Self::ROTATION),
                    (!entered).then_some(LoanOmission::UnusedSubstitute)
                );
                assert_eq!(
                    omission(Self::KEEPER),
                    Some(LoanOmission::Unavailable(CandidateEligibility::Blocked(
                        EligibilityReason::Injured
                    )))
                );
            } else {
                assert!(side.main.contains(&Self::KEEPER));
                assert_eq!(omission(Self::KEEPER), None);
            }
        }
        LoanResult {
            starters: side.main,
            bench: side.substitutes,
            entered: side.substitutes_used,
            minutes: [Self::STARTER, Self::ROTATION, Self::KEEPER].map(|id| {
                details
                    .player_stats
                    .get(&id)
                    .map_or(0, |p| p.minutes_played)
            }),
            score: [result.score.home_team.get(), result.score.away_team.get()],
            next: RandomEngine::gen_f64(),
        }
    }
}

#[test]
fn loan_replay_explains_the_first_omissions_without_changing_the_sheet() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let case = RandomEngine::with_country_stream(1, TouchlineCase::new);
    let replay = |workers, observe| {
        let pool = ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        pool.install(|| {
            [true, false]
                .into_par_iter()
                .map(|injury| {
                    RandomEngine::with_country_stream(2, || case.loan_replay(injury, observe))
                })
                .collect::<Vec<_>>()
        })
    };
    let reference = replay(1, false);
    for (workers, observe) in [(1, true), (8, false), (8, true)] {
        assert_eq!(reference, replay(workers, observe));
    }
    println!("loan replay {reference:?}");
}
