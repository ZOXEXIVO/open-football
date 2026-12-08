//! Moved verbatim out of `loan_market.rs` — see that file's `mod unsolicited_loan_target_tests`.

use super::super::*;
use crate::club::player::builder::PlayerBuilder;
use crate::shared::fullname::FullName;
use crate::transfers::loan::LoanPipeline;
use crate::{
    PersonAttributes, Player, PlayerAttributes, PlayerClubContract, PlayerPosition,
    PlayerPositionType, PlayerPositions, PlayerSkills,
};
use chrono::NaiveDate;

/// Fixtures for the unsolicited-target eligibility policy. Wrapped in a
/// unit struct per the project's no-free-helpers convention.
struct Fx;

impl Fx {
    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 6).unwrap()
    }

    /// A contracted central midfielder. `with_contract = false` leaves
    /// him contract-less (a returning loanee / free agent on the books).
    fn player(with_contract: bool) -> Player {
        let attrs = PlayerAttributes {
            current_ability: 95,
            potential_ability: 150,
            ..Default::default()
        };
        let mut builder = PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("Y".into(), "P".into()))
            .birth_date(NaiveDate::from_ymd_opt(2007, 1, 1).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 16,
                }],
            })
            .player_attributes(attrs);
        if with_contract {
            builder = builder.contract(Some(PlayerClubContract::new(
                20_000,
                NaiveDate::from_ymd_opt(2030, 6, 30).unwrap(),
            )));
        }
        builder.build().unwrap()
    }
}

#[test]
fn young_unlisted_prospect_is_a_development_target() {
    let p = Fx::player(true);
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 18, SquadAssetClass::ProspectDevelopment, false),
        Some(true),
        "an unlisted young prospect is approachable as a development loan"
    );
}

#[test]
fn first_team_contributors_are_never_cold_approached() {
    let p = Fx::player(true);
    for class in [
        SquadAssetClass::CorePlayer,
        SquadAssetClass::FirstTeamUseful,
    ] {
        assert_eq!(
            UnsolicitedLoanTarget::classify(&p, 18, class, false),
            None,
            "a first-team contributor must never be cold-approached"
        );
    }
}

/// …and the same protection read off STANDING rather than off a
/// label. A nineteen-year-old first choice carries
/// `ProspectDevelopment` because the class follows a squad status he
/// gets from his birth year, and that walked straight through the arm
/// above.
#[test]
fn the_parents_own_first_choice_is_never_cold_approached_either() {
    let p = Fx::player(true);
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 19, SquadAssetClass::ProspectDevelopment, true,),
        None,
        "a club does not entertain a cold call about the man who starts for it"
    );
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 19, SquadAssetClass::ProspectDevelopment, false,),
        Some(true),
        "a genuine prospect is still a development target"
    );
}

#[test]
fn unevaluated_player_is_not_a_target() {
    let p = Fx::player(true);
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 18, SquadAssetClass::UnknownNeedsEvaluation, false),
        None,
        "a player the club hasn't evaluated yet is left alone"
    );
}

#[test]
fn older_surplus_is_a_generic_cover_target() {
    let p = Fx::player(true);
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 30, SquadAssetClass::TrueSurplus, false),
        Some(false),
        "older genuine surplus is loanable, but as generic cover (not development)"
    );
}

#[test]
fn rotation_players_can_be_approached_for_development_or_cover() {
    let p = Fx::player(true);
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 20, SquadAssetClass::RotationUseful, false),
        Some(true),
        "a young rotation player can go on a development loan"
    );
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 30, SquadAssetClass::RotationUseful, false),
        Some(false),
        "an established rotation player can discuss cover"
    );
}

#[test]
fn a_surplus_player_can_be_approached_for_cover_at_35() {
    let p = Fx::player(true);
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 35, SquadAssetClass::TrueSurplus, false),
        Some(false),
        "a veteran can discuss a vacant cover role"
    );
}

#[test]
fn loan_interest_depends_on_listing_and_football_evidence() {
    let mut listed = Fx::player(true);
    listed.statuses.add(Fx::date(), PlayerStatusType::Loa);
    assert_eq!(
        UnsolicitedLoanTarget::classify(&listed, 18, SquadAssetClass::ProspectDevelopment, false),
        None,
        "a loan-listed player flows through the normal listed path"
    );

    let mut pinned = Fx::player(true);
    let ordinary =
        UnsolicitedLoanTarget::classify(&pinned, 18, SquadAssetClass::ProspectDevelopment, false);
    assert_eq!(ordinary, Some(true));
    pinned.is_force_match_selection = true;
    assert_eq!(
        UnsolicitedLoanTarget::classify(&pinned, 18, SquadAssetClass::ProspectDevelopment, false),
        ordinary
    );
}

#[test]
fn contract_less_player_is_not_a_target() {
    let p = Fx::player(false);
    assert_eq!(
        UnsolicitedLoanTarget::classify(&p, 18, SquadAssetClass::ProspectDevelopment, false),
        None,
        "a contract-less player (free agent / returning loanee) is not loaned out"
    );
}

#[test]
fn foreign_target_must_sit_clearly_below_the_clubs_best() {
    // Young prospect: a small gap below the club's best is enough.
    assert!(ForeignUnsolicitedLoanTarget::looks_loanable(18, 90, 100));
    assert!(!ForeignUnsolicitedLoanTarget::looks_loanable(18, 98, 100));
    // Older player: needs a clear surplus gap to read as fringe.
    assert!(!ForeignUnsolicitedLoanTarget::looks_loanable(30, 90, 100));
    assert!(ForeignUnsolicitedLoanTarget::looks_loanable(30, 80, 100));
}

#[test]
fn foreign_development_band_tracks_age() {
    assert!(ForeignUnsolicitedLoanTarget::is_development(22));
    assert!(ForeignUnsolicitedLoanTarget::is_development(23));
    assert!(!ForeignUnsolicitedLoanTarget::is_development(24));
}

/// The destination floors are prices now, not walls. A young keeper
/// dropping from a giant (rep 8000) to a tiny club (rep 400) used to
/// fail both the squad-average floor and the reputation-drop floor
/// outright — the case that left U18/U20 keepers stranded. He is
/// discounted for it instead, which is what lets the move happen at all.
#[test]
fn a_raw_youngsters_deep_drop_is_discounted_rather_than_refused() {
    let deep = BorrowerAppetite::of(&LevelFx::reading(0.0, 400.0 / 8000.0, 0.1));
    assert!(
        deep.level_floor > 0.0,
        "the old floors made this exactly zero"
    );
    assert!(deep.score > 0.0);
}

/// …and a near-ready player taking the same drop is discounted harder,
/// because the floors he is held to rise with how ready he already is.
#[test]
fn a_ready_player_pays_more_for_the_same_drop() {
    let raw = BorrowerAppetite::of(&LevelFx::reading(0.0, 0.3, 0.5));
    let ready = BorrowerAppetite::of(&LevelFx::reading(1.0, 0.3, 0.5));
    assert!(ready.level_floor < raw.level_floor);
}

/// A peer-level destination pays nothing at all for the level.
#[test]
fn a_peer_level_destination_is_not_discounted() {
    let peer = BorrowerAppetite::of(&LevelFx::reading(1.0, 0.95, 0.95));
    assert_eq!(peer.level_floor, 1.0);
}

/// Fixtures for the level term: one reading with everything but the two
/// ratios and the readiness held neutral, so each test moves one thing.
struct LevelFx;

impl LevelFx {
    fn reading(readiness: f32, standing_ratio: f32, league_ratio: f32) -> BorrowerReading {
        BorrowerReading {
            base_by_tier: 1.0,
            season_phase: 1.0,
            group: PlayerFieldPositionGroup::Goalkeeper,
            count: 2,
            ideal_depth: 3,
            best_here: 90,
            candidate: 90,
            clearly_better_ahead: 0,
            allowed_ahead: 1,
            band_here: 0.9,
            band_target: 0.9,
            readiness,
            standing_ratio,
            league_ratio,
            need: 0.6,
            slot_room: 1.0,
        }
    }
}

#[test]
fn a_listed_cover_player_and_a_posted_compatriot_can_enter_the_proactive_scan() {
    assert!(LoanPipeline::advertised_to(true, false, 55, 1));
    assert!(LoanPipeline::advertised_to(false, true, 55, 55));
    assert!(!LoanPipeline::advertised_to(false, true, 55, 1));
    assert!(!LoanPipeline::advertised_to(false, false, 55, 55));
}
