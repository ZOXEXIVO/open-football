use super::*;
use crate::competitions::{ParticipantId, RoundId, TeamLevel};

const LEAGUE: CompetitionId = CompetitionId::DomesticLeague(4);
const CUP: CompetitionId = CompetitionId::DomesticCup(8);
const EUROPE: CompetitionId = CompetitionId::Continental(12);
const HOME: AssociationId = AssociationId::Domestic(3);
const UEFA: AssociationId = AssociationId::Confederation(1);

fn game(n: u8, competition: CompetitionId) -> FixtureId {
    let association = if competition == EUROPE { UEFA } else { HOME };
    FixtureId {
        edition: EditionId {
            competition,
            association,
            level: TeamLevel::Senior,
            start_year: 2026,
            profile_version: 1,
        },
        round: RoundId::League {
            split: None,
            matchday: n,
        },
        leg: 1,
        home: ParticipantId::Club {
            club_id: 7,
            team_id: 71,
        },
        away: ParticipantId::Club {
            club_id: 8,
            team_id: 81,
        },
    }
}
fn card(kind: CardKind) -> CardEvent {
    CardEvent {
        player_id: 1,
        team_id: 71,
        time_ms: 1234,
        kind,
        source: None,
        severity: None,
    }
}
fn case(fixture: FixtureId, ordinal: usize) -> DisciplinaryFixture {
    DisciplinaryFixture {
        fixture,
        ordinal,
        policy: Discipline::EnglishLeague,
        threshold: 5,
    }
}
#[test]
fn bookings_count_completed_league_games_including_the_cutoff_only() {
    for late in [0, 1] {
        let mut team = TeamDiscipline::default();
        let mut player = DisciplinaryRecord::default();
        let caution = [card(CardKind::Caution)];
        for ordinal in 1..=33 {
            // Game 18 is postponed. The team's nineteenth match is
            // scheduled round 20. A duplicate upload cannot add a game.
            let round = if ordinal == 33 {
                18
            } else {
                ordinal + u8::from(ordinal >= 18)
            };
            let fixture = game(round, LEAGUE);
            let record = team
                .complete(fixture, Discipline::EnglishLeague, 5)
                .unwrap();
            assert!(
                team.complete(fixture, Discipline::EnglishLeague, 5)
                    .is_none()
            );
            assert_eq!(record.ordinal, usize::from(ordinal));
            if ordinal == 8 {
                let mut cup = case(game(1, CUP), 1);
                cup.policy = Discipline::DomesticCup;
                assert_eq!(player.record(cup, &caution), 0);
            }
            if [1, 2, 3, 4, 22, 23, 24, 25].contains(&ordinal) {
                assert_eq!(player.record(record, &caution), 0);
            }
            if ordinal == 19 + late {
                assert_eq!(player.record(record, &caution), 1 - late);
                assert!(!player.suspended(CUP, HOME));
            }
            if ordinal == 32 + late {
                assert_eq!(player.record(record, &caution), 2 * (1 - late));
                assert_eq!(player.count(fixture.edition), 10);
            }
        }
    }
}

#[test]
fn a_second_yellow_is_one_dismissal_and_direct_red_depends_on_the_offence() {
    let mut record = DisciplinaryRecord::default();
    let match_one = game(1, LEAGUE);
    assert_eq!(
        record.record(
            case(match_one, 1),
            &[card(CardKind::Caution), card(CardKind::SecondYellow)]
        ),
        1
    );
    assert_eq!(record.count(match_one.edition), 0);
    assert_eq!(record.sanctions.len(), 1);
    assert!(record.serve(game(2, CUP)));
    let red = card(CardKind::DirectRed);
    assert_eq!(record.record(case(game(3, LEAGUE), 3), &[red]), 1);
    let violent = CardEvent {
        severity: Some(FoulSeverity::Violent),
        ..red
    };
    assert_eq!(record.record(case(game(1, EUROPE), 1), &[violent]), 3);
}

#[test]
fn appeals_service_and_transfer_leave_other_sanctions_intact() {
    let mut record = DisciplinaryRecord::default();
    for n in 1..=5 {
        record.record(
            case(game(n, LEAGUE), n as usize),
            &[card(CardKind::Caution)],
        );
    }
    let dismissal = game(7, LEAGUE);
    record.record(case(dismissal, 7), &[card(CardKind::DirectRed)]);
    record.record(case(game(1, EUROPE), 1), &[card(CardKind::DirectRed)]);
    assert!(!record.serve(game(1, CompetitionId::National(1))));
    let cup = game(1, CUP);
    assert!(record.ruling(dismissal, Appeal::Stayed));
    assert!(!record.serve(cup));
    assert!(record.ruling(dismissal, Appeal::Enforced));
    assert!(record.serve(cup));
    assert!(!record.serve(cup));
    assert!(record.suspended(LEAGUE, HOME));
    assert!(!record.suspended(CUP, HOME));
    assert!(record.suspended(EUROPE, UEFA));
    assert!(!record.suspended(LEAGUE, AssociationId::Domestic(2)));
    let mut next_season = game(1, LEAGUE);
    next_season.edition.start_year += 1;
    next_season.home = ParticipantId::Club {
        club_id: 99,
        team_id: 999,
    };
    assert_eq!(record.count(next_season.edition), 0);
    assert!(record.serve(next_season));
    assert!(!record.suspended(LEAGUE, HOME));
    assert!(record.suspended(EUROPE, UEFA));
    assert!(record.ruling(game(1, EUROPE), Appeal::Overturned));
    assert!(!record.suspended(EUROPE, UEFA));
    assert!(!record.serve(game(2, EUROPE)));
}
