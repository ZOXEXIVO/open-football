//! Tests for the two units the staff-recommendation split made reachable.
//!
//! Both were previously only exercisable through a whole-country tick, which
//! is why neither had a test: the guards that decide whether a club is scanned
//! at all, and the cap the commit applies when it writes the staged
//! recommendations back. Extracting them is what pays for the extraction.

use super::*;
use crate::transfers::gate::TransferMoveStage;
use crate::transfers::pipeline::StaffRecommendations;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

/// Fixtures: a club the guards should let through, the tick it is scanned
/// against, a one-club country to scan it in, and a recommendation row.
struct Fx;

impl Fx {
    /// A club whose plan has been built and which is under the cap — the ordinary
    /// case the guards are supposed to let through.
    fn scannable_club(id: u32) -> Club {
        let mut club = TestClub::new(id)
            .players(vec![
                TestPlayer::new(id * 100 + 1).ability(120).age(24).build(),
                TestPlayer::new(id * 100 + 2).ability(110).age(27).build(),
            ])
            .build();
        club.transfer_plan.initialized = true;
        club.transfer_plan.total_budget = 5_000_000.0;
        club
    }

    fn tick(date: NaiveDate) -> AdviceTick {
        AdviceTick {
            date,
            is_january: false,
            current_window: None,
        }
    }

    /// Opens a scan against a one-club country, or reports why it refused.
    fn open_against(club: Club) -> Option<()> {
        let date = TestDate::today();
        let country = TestCountry::new(1).clubs(vec![club]).build();
        let lookup = CountryPlayerLookup::build(&country);
        let snapshots: Vec<PlayerSnapshot> = Vec::new();
        ClubAdviceScan::open(
            &country,
            &country.clubs[0],
            &snapshots,
            &lookup,
            WorldPool::empty(),
            &MarketMap::default(),
            Fx::tick(date),
        )
        .map(|_| ())
    }

    /// A reading that lets the club do anything with him.
    fn reading(date: NaiveDate) -> FileReading {
        FileReading {
            stage: TransferMoveStage::CanCompleteMove,
            stopped_by: None,
            read_on: date,
        }
    }

    fn recommendation(player_id: u32, date: NaiveDate) -> StaffRecommendation {
        StaffRecommendation {
            player_id,
            recommender_staff_id: 7,
            source: RecommendationSource::ScoutNetwork,
            recommendation_type: RecommendationType::ReadyForStepUp,
            assessed_ability: 120,
            assessed_potential: 140,
            confidence: 0.6,
            estimated_fee: 1_000_000.0,
            date_recommended: date,
        }
    }
}

#[test]
fn an_ordinary_club_opens_a_scan() {
    assert!(
        Fx::open_against(Fx::scannable_club(1)).is_some(),
        "a club with a squad, an initialised plan and room under the cap is scannable"
    );
}

#[test]
fn a_club_with_no_squad_is_not_scanned() {
    let mut club = TestClub::new(1).teams(Vec::new()).build();
    club.transfer_plan.initialized = true;

    assert!(
        Fx::open_against(club).is_none(),
        "the scan indexes teams[0]; a club with no squad must be refused before that"
    );
}

#[test]
fn a_club_whose_plan_was_never_built_is_not_scanned() {
    let mut club = Fx::scannable_club(1);
    club.transfer_plan.initialized = false;

    assert!(
        Fx::open_against(club).is_none(),
        "recommendations are staged against a plan; without one there is nothing to stage into"
    );
}

#[test]
fn a_club_already_at_the_recommendation_cap_is_not_scanned() {
    let date = TestDate::today();
    let mut club = Fx::scannable_club(1);
    for player_id in 0..10 {
        club.transfer_plan
            .staff_recommendations
            .push(Fx::recommendation(player_id, date));
    }

    assert!(
        Fx::open_against(club).is_none(),
        "ten is the ceiling the commit applies; scanning past it only produces work to throw away"
    );

    let mut just_under = Fx::scannable_club(1);
    for player_id in 0..9 {
        just_under
            .transfer_plan
            .staff_recommendations
            .push(Fx::recommendation(player_id, date));
    }
    assert!(
        Fx::open_against(just_under).is_some(),
        "nine is under the ceiling, so the club still gets scanned"
    );
}

#[test]
fn the_commit_writes_no_more_than_the_club_rates() {
    let date = TestDate::today();
    let mut country = TestCountry::new(1)
        .clubs(vec![Fx::scannable_club(1)])
        .build();

    let team = country.clubs[0].teams.teams.first().unwrap();
    let cap = StaffRecommendations::staff_recommendation_cap_score(
        team.reputation.level(),
        team.reputation.overall_score(),
    );

    // Twice the cap, staged. The commit is the only thing standing between a
    // productive week of scouting and a plan nobody can read.
    let staged: Vec<Vec<(RecommendationAction, FileReading)>> = vec![
        (0..(cap as u32 * 2))
            .map(|player_id| {
                (
                    RecommendationAction {
                        club_id: 1,
                        recommendation: Fx::recommendation(player_id, date),
                    },
                    Fx::reading(date),
                )
            })
            .collect(),
    ];

    AdviceCommit::apply(&mut country, staged, date);

    assert_eq!(
        country.clubs[0].transfer_plan.staff_recommendations.len(),
        cap,
        "the commit stops at the cap the club's reputation earns it"
    );
}

#[test]
fn every_committed_recommendation_reaches_the_scout_s_books() {
    let date = TestDate::today();
    let mut country = TestCountry::new(1)
        .clubs(vec![Fx::scannable_club(1)])
        .build();

    let staged: Vec<Vec<(RecommendationAction, FileReading)>> = vec![vec![(
        RecommendationAction {
            club_id: 1,
            recommendation: Fx::recommendation(4_242, date),
        },
        Fx::reading(date),
    )]];

    AdviceCommit::apply(&mut country, staged, date);

    let plan = &country.clubs[0].transfer_plan;
    assert_eq!(plan.staff_recommendations.len(), 1);
    assert!(
        plan.scout_monitoring
            .iter()
            .any(|row| row.player_id == 4_242 && row.scout_staff_id == 7),
        "a recommendation is mirrored into a monitoring row so the recruitment \
         meeting and the UI see the player on that scout's books too"
    );
}

/// What a scout remembers is read again before it is put forward: a foreign
/// name the club can still reach is recommended, one whose standing no
/// longer fits is not, and one who cannot be read at all is dropped.
#[test]
fn a_remembered_foreign_player_is_read_before_he_is_recommended() {
    use crate::PlayerPositionType;
    use crate::transfers::pipeline::KnownPlayerMemory;
    use crate::transfers::tests::kit::TestSummary;
    use crate::transfers::view::world::WorldPoolIndex;

    let date = TestDate::today();
    let mut club = Fx::scannable_club(1);
    for player_id in [61, 62, 63] {
        club.transfer_plan.remember_known_player(KnownPlayerMemory {
            projection: None,
            evidence: None,
            player_id,
            last_known_club_id: 70,
            last_known_country_id: 2,
            position: PlayerPositionType::MidfielderCenter,
            position_group: PlayerFieldPositionGroup::Midfielder,
            age: 25,
            assessed_ability: 125,
            assessed_potential: 130,
            confidence: 0.6,
            estimated_fee: 1_000_000.0,
            last_seen: date,
            official_appearances_seen: 2,
            friendly_appearances_seen: 0,
        });
    }
    let country = TestCountry::new(1).clubs(vec![club]).build();
    let in_reach = TestSummary::new(61)
        .club_id(70)
        .country(2, "es")
        .league(4_000, 0.4)
        .salary(100_000)
        .build();
    let out_of_reach = TestSummary::new(62)
        .club_id(70)
        .country(2, "es")
        .league(4_000, 0.4)
        .salary(100_000)
        .asking_wage(1.0e10)
        .build();
    let pool = vec![in_reach, out_of_reach];
    let index = WorldPoolIndex::build(&pool);
    let lookup = CountryPlayerLookup::build(&country);
    let snapshots: Vec<PlayerSnapshot> = Vec::new();
    let map = MarketMap::default();
    let scan = ClubAdviceScan::open(
        &country,
        &country.clubs[0],
        &snapshots,
        &lookup,
        WorldPool::new(&pool, &index),
        &map,
        Fx::tick(date),
    )
    .expect("the club is scannable");
    let mut actions = Vec::new();
    scan.scout_memories(&mut actions);
    let recommended: Vec<u32> = actions.iter().map(|a| a.recommendation.player_id).collect();
    assert_eq!(recommended, vec![61]);
}

#[test]
fn manager_can_propose_a_familiar_player_outside_the_shortlist_for_an_open_shirt() {
    use crate::club::mind::organs::memory::MindClock;
    use crate::club::staff::coach::dossier::record::{PlayerDossier, SeparationCause};
    use crate::transfers::pipeline::{TransferNeedPriority, TransferNeedReason, TransferRequest};
    use crate::{StaffClubContract, StaffCollection, StaffPosition, StaffStatus, StaffStub};
    let date = TestDate::today();
    let day = MindClock::day(date);
    let mut club = Fx::scannable_club(1);
    let mut manager = StaffStub::build();
    manager.id = 61;
    manager.contract = Some(StaffClubContract::new(
        80000,
        date + chrono::Duration::days(400),
        StaffPosition::Manager,
        StaffStatus::Active,
    ));
    let mut previous = PlayerDossier::opened(300, 8, day - 360);
    previous.add_matches(64);
    previous.set_reads(0.95, 1.0, 7.8, 0.9, 0.8, 0.9, 0.8);
    previous.set_warmth(0.93);
    previous.close(SeparationCause::IMovedOn, 8, 25, day - 7);
    manager.dossiers.insert(previous, day);
    club.teams.main_mut().unwrap().staffs = StaffCollection::new(vec![manager]);
    club.transfer_plan
        .transfer_requests
        .push(TransferRequest::new(
            4,
            PlayerPositionType::Striker,
            TransferNeedPriority::Important,
            TransferNeedReason::FormationGap,
            40,
            80,
            500000.0,
        ));
    let seller = TestClub::new(8)
        .players(vec![
            TestPlayer::new(300)
                .ability(100)
                .skills_match_ability()
                .proven()
                .build(),
        ])
        .build();
    let country = TestCountry::new(1).clubs(vec![club, seller]).build();
    let lookup = CountryPlayerLookup::build(&country);
    let map = MarketMap::default();
    let scan = ClubAdviceScan::open(
        &country,
        &country.clubs[0],
        &[],
        &lookup,
        WorldPool::empty(),
        &map,
        Fx::tick(date),
    )
    .unwrap();
    let mut actions = Vec::new();
    scan.former_player(&mut actions);
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].recommendation.player_id, 300);
    assert_eq!(actions[0].recommendation.recommender_staff_id, 61);
    assert_eq!(
        actions[0].recommendation.source,
        RecommendationSource::HeadCoach
    );
    assert!(country.clubs[0].transfer_plan.shortlists.is_empty());
}
