//! Expiry-day last-chance renewal: a player whose contract lapses must
//! get one synchronous offer from his club before the release sweep
//! clears the contract. Acceptance keeps him under a fresh deal and out
//! of the same-day free-agent flow; rejection falls through to the
//! existing release path.
//!
//! Worlds are built by [`crate::transfers::tests::kit`]; only what this
//! module is actually about — the personality that decides the answer and
//! the decision-history it leaves — is spelled out here.

use super::super::*;
use crate::club::player::contract::{RENEWAL_OFFERED_LABEL, RENEWAL_REJECTED_LABEL};
use crate::club::result::ClubResult;
use crate::club::team::squad::WageStructureSnapshot;
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::country::result::transfers::free::FreeAgentPass;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};
use crate::{
    Club, PersonAttributes, Player, PlayerClubContract, PlayerContractProposal, PlayerMailbox,
    PlayerMessage, PlayerMessageType, PlayerPositionType, PlayerResult, PlayerSquadStatus, Team,
};
use chrono::Duration;

struct ExpiryRenewalFixtures;

impl ExpiryRenewalFixtures {
    fn young_striker(id: u32, expiry: NaiveDate) -> Player {
        TestPlayer::new(id)
            .age(19)
            .on(expiry)
            .proven()
            .drive(8.0, 10.0)
            .contract_until(10_000, expiry)
            .squad_status(PlayerSquadStatus::FirstTeamRegular)
            .build()
    }

    fn anchor(date: NaiveDate) -> Player {
        TestPlayer::new(9)
            .contract_until(700_000, date + Duration::days(730))
            .build()
    }

    fn record_pending_offer(
        player: &mut Player,
        terms: PlayerContractProposal,
        offered: NaiveDate,
    ) {
        player.decision_history.add(
            offered,
            format!("{}y", terms.years),
            RENEWAL_OFFERED_LABEL.into(),
            "Coach".into(),
        );
        player.mailbox.push(PlayerMessage {
            message_type: PlayerMessageType::ContractProposal(terms),
        });
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        TestDate::on(y, m, day)
    }

    /// A steady professional with the ambition / loyalty pair the test is
    /// about; every other trait sits at the middle of the scale.
    fn attrs(ambition: f32, loyalty: f32) -> PersonAttributes {
        PersonAttributes {
            adaptability: 12.0,
            ambition,
            controversy: 5.0,
            loyalty,
            pressure: 12.0,
            professionalism: 12.0,
            sportsmanship: 12.0,
            temperament: 12.0,
            consistency: 12.0,
            important_matches: 12.0,
            dirtiness: 5.0,
        }
    }

    fn player(
        id: u32,
        position: PlayerPositionType,
        attrs: PersonAttributes,
        salary: u32,
        squad_status: PlayerSquadStatus,
        expiration: NaiveDate,
    ) -> Player {
        TestPlayer::new(id)
            .position(position)
            .person(attrs)
            .ability(100)
            .potential(110)
            .age(28)
            .on(Self::d(2026, 6, 10))
            .proven()
            .contract_until(salary, expiration)
            .squad_status(squad_status)
            .build()
    }

    fn team(id: u32, club_id: u32, players: Vec<Player>) -> Team {
        TestTeam::new(id)
            .club_id(club_id)
            .name(&format!("Team{id}"))
            .players(players)
            .build()
    }

    fn club(id: u32, main: Team) -> Club {
        TestClub::new(id)
            .name(&format!("Club{id}"))
            .teams(vec![main])
            .build()
    }

    fn country(clubs: Vec<Club>) -> Country {
        TestCountry::new(1).clubs(clubs).build()
    }

    fn run(country: &mut Country, date: NaiveDate) -> Vec<GlobalFreeAgentSigning> {
        let mut summary = TransferActivitySummary::new();
        let config = TransferConfig::default();
        let mut domestic_signed_ids = Vec::new();
        let mut global_offered_ids = Vec::new();
        let mut global_rejected_ids = Vec::new();
        let mut global_blocked = Vec::new();
        FreeAgentPass::handle_free_agents(
            country,
            date,
            &FreeAgentWorld {
                global_pool: &[],
                market_map: &MarketMap::default(),
                config: &config,
            },
            &mut FreeAgentLedger {
                summary: &mut summary,
                domestic_signed_ids: &mut domestic_signed_ids,
                global_offered_ids: &mut global_offered_ids,
                global_rejected_ids: &mut global_rejected_ids,
                global_blocked: &mut global_blocked,
            },
        )
    }

    fn find_player(country: &Country, club_id: u32, player_id: u32) -> &Player {
        country
            .clubs
            .iter()
            .find(|c| c.id == club_id)
            .expect("club exists")
            .teams
            .teams
            .iter()
            .flat_map(|t| t.players.players.iter())
            .find(|p| p.id == player_id)
            .expect("player still in roster")
    }

    fn history_count(player: &Player, label: &str) -> usize {
        player
            .decision_history
            .items
            .iter()
            .filter(|d| d.decision == label)
            .count()
    }
}

#[test]
fn an_extension_request_and_an_earlier_offer_are_each_settled_once() {
    let date = TestDate::on(2026, 6, 30);
    for accepts_pending in [true, false] {
        let requester = ExpiryRenewalFixtures::young_striker(1, date);
        let mut already_offered = ExpiryRenewalFixtures::young_striker(2, date);
        let years = if accepts_pending { 4 } else { 1 };
        let mut terms = PlayerContractProposal::basic(250_000, years, 15, 0, 0, None);
        terms.valuation_expected_wage = Some(210_000);
        terms.valuation_min_acceptable = Some(180_000);
        ExpiryRenewalFixtures::record_pending_offer(
            &mut already_offered,
            terms,
            date.pred_opt().unwrap(),
        );
        let club = TestClub::new(100)
            .players(vec![
                requester,
                already_offered,
                ExpiryRenewalFixtures::anchor(date),
            ])
            .build();
        let country = ExpiryRenewalFixtures::country(vec![club]);
        let mut world = SimulatorData::new(
            date.and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
            GlobalCompetitions::new(vec![]),
        );
        for id in [1, 2] {
            let mut request = PlayerResult::new(id);
            PlayerMailbox::process(world.player_mut(id).unwrap(), &mut request, date);
            request.contract.want_extend_contract = true;
            ClubResult::process_player_contract_interaction(&request, &mut world, 100);
        }
        assert!(world.player(1).unwrap().mailbox.is_empty());
        assert_eq!(world.player(2).unwrap().mailbox.len(), 1);
        for day in [date, date.succ_opt().unwrap()] {
            world.date = day.and_hms_opt(12, 0, 0).unwrap();
            ExpiryRenewalFixtures::run(world.country_mut(1).unwrap(), day);
            world.sweep_released_to_free_agents();
            for id in [1, 2] {
                let accepted = id == 1 || accepts_pending;
                let pool = world.free_agents.iter().any(|p| p.id == id);
                assert_ne!(
                    pool,
                    accepted,
                    "id={id}, day={day}, prior offer accepted={accepts_pending}, decisions={:?}",
                    world
                        .free_agents
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| &p.decision_history.items)
                );
                let p = if accepted {
                    let p = world.country_mut(1).unwrap().clubs[0].teams.teams[0]
                        .players
                        .find_mut(id)
                        .unwrap();
                    let contract = p.contract.as_ref().unwrap();
                    assert_eq!(contract.started, Some(date));
                    assert!(contract.expiration > day);
                    if id == 2 {
                        assert_eq!(contract.salary, 250_000);
                    }
                    p
                } else {
                    world.free_agents.iter_mut().find(|p| p.id == id).unwrap()
                };
                assert!(p.mailbox.is_empty());
                PlayerMailbox::process(p, &mut PlayerResult::new(id), day);
                assert_eq!(p.contract.is_some(), accepted);
                assert_eq!(
                    ExpiryRenewalFixtures::history_count(p, RENEWAL_OFFERED_LABEL),
                    1
                );
                assert_eq!(
                    ExpiryRenewalFixtures::history_count(p, "dec_contract_renewal_signed"),
                    usize::from(accepted)
                );
                assert_eq!(
                    ExpiryRenewalFixtures::history_count(p, RENEWAL_REJECTED_LABEL),
                    usize::from(!accepted)
                );
                let rows: Vec<_> = world
                    .country(1)
                    .unwrap()
                    .transfer_market
                    .transfer_history
                    .iter()
                    .filter(|t| t.player_id == id)
                    .collect();
                assert_eq!(rows.len(), usize::from(!accepted));
                if let Some(row) = rows.first() {
                    assert_eq!(
                        (row.from_club_id, row.to_club_id, row.transfer_date),
                        (100, 0, date)
                    );
                    assert_eq!(row.reason.key, "dec_reason_contract_expired");
                }
            }
        }
    }
}

#[test]
fn simultaneous_expiries_share_headroom_and_release_a_refused_raise() {
    let date = TestDate::on(2026, 6, 30);
    for first_refuses in [false, true] {
        // Reverse roster order so priority's player-id tiebreak matters.
        let players = vec![
            ExpiryRenewalFixtures::young_striker(2, date),
            ExpiryRenewalFixtures::young_striker(1, date),
            ExpiryRenewalFixtures::anchor(date),
        ];
        let mut club = TestClub::new(100).players(players).build();
        let main = club.teams.main().unwrap();
        let structure = WageStructureSnapshot::from_team(main);
        let (mut quote, _) = ContractRenewalManager::try_build_expiry_day_offer(
            main,
            main.players.find(1).unwrap(),
            date,
            None,
            5_000,
            &structure,
        )
        .unwrap();
        let owner = quote.renewing_club.unwrap();
        assert_eq!(owner.id, club.id);
        assert_eq!(
            owner.standing,
            Some(main.reputation.market_value_score() as f32 / 10_000.0)
        );
        let raise = quote.salary - 10_000;
        // The anchor has an outstanding offer of its own.
        let budget = structure.current_bill + 100_000 + raise;
        club.finance.wage_budget = Some(CurrencyValue::new(f64::from(budget), Currency::Usd));
        let main = club.teams.main_mut().unwrap();
        ExpiryRenewalFixtures::record_pending_offer(
            main.players.find_mut(9).unwrap(),
            PlayerContractProposal::basic(800_000, 3, 10, 0, 0, None),
            date,
        );
        if first_refuses {
            quote.years = 1;
            ExpiryRenewalFixtures::record_pending_offer(
                main.players.find_mut(1).unwrap(),
                quote,
                date.pred_opt().unwrap(),
            );
        }
        let mut country = ExpiryRenewalFixtures::country(vec![club]);
        ExpiryRenewalFixtures::run(&mut country, date);
        for id in [1, 2] {
            let p = ExpiryRenewalFixtures::find_player(&country, 100, id);
            let accepted = (id == 2) == first_refuses;
            assert_eq!(
                p.contract.is_some(),
                accepted,
                "id={id}, first_refuses={first_refuses}, headroom={raise}, decisions={:?}, ask={:?}",
                p.decision_history.items,
                p.pending_contract_ask
            );
            assert_eq!(
                ExpiryRenewalFixtures::history_count(p, RENEWAL_OFFERED_LABEL),
                1
            );
            if let Some(c) = &p.contract {
                assert!(c.salary > 10_000 && c.salary <= 10_000 + raise);
            }
        }
        assert_eq!(
            ExpiryRenewalFixtures::find_player(&country, 100, 9)
                .mailbox
                .len(),
            1
        );
    }
}

#[test]
fn accepted_expiry_offer_renews_contract_and_keeps_player() {
    let date = ExpiryRenewalFixtures::d(2026, 6, 10);
    // Low current salary against a 700k top earner: the wage-structure
    // cap leaves the offer well above the player's own market
    // valuation (his absolute walk-away floor), so the acceptance
    // handler takes the big raise deterministically.
    let renewer = ExpiryRenewalFixtures::player(
        1,
        PlayerPositionType::MidfielderCenter,
        ExpiryRenewalFixtures::attrs(8.0, 12.0),
        10_000,
        PlayerSquadStatus::FirstTeamRegular,
        date,
    );
    let anchor = ExpiryRenewalFixtures::player(
        2,
        PlayerPositionType::Striker,
        ExpiryRenewalFixtures::attrs(8.0, 12.0),
        700_000,
        PlayerSquadStatus::KeyPlayer,
        ExpiryRenewalFixtures::d(2028, 6, 30),
    );
    let main = ExpiryRenewalFixtures::team(10, 100, vec![renewer, anchor]);
    let club = ExpiryRenewalFixtures::club(100, main);
    let mut country = ExpiryRenewalFixtures::country(vec![club]);

    let global_signings = ExpiryRenewalFixtures::run(&mut country, date);

    assert!(global_signings.is_empty());
    let p = ExpiryRenewalFixtures::find_player(&country, 100, 1);
    let contract = p
        .contract
        .as_ref()
        .expect("accepted expiry offer must install a fresh contract");
    assert!(
        contract.expiration > date,
        "renewed contract must run past today, got {}",
        contract.expiration
    );
    assert_eq!(
        ExpiryRenewalFixtures::history_count(p, RENEWAL_OFFERED_LABEL),
        1,
        "expiry-day offer must be recorded in decision history"
    );
    assert_eq!(
        ExpiryRenewalFixtures::history_count(p, RENEWAL_REJECTED_LABEL),
        0
    );
}

#[test]
fn a_contract_quote_uses_the_same_football_on_both_sides_of_an_audit_band() {
    use crate::utils::random::engine::RandomEngine;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let date = ExpiryRenewalFixtures::d(2026, 6, 10);
    let player = ExpiryRenewalFixtures::young_striker(1, date);
    let quote = |level| {
        RandomEngine::with_country_stream(42, || {
            let mut p = player.clone();
            p.player_attributes.current_ability = level;
            p.player_attributes.potential_ability = level + 10;
            let team =
                ExpiryRenewalFixtures::team(10, 100, vec![p, ExpiryRenewalFixtures::anchor(date)]);
            let p = team.players.find(1).unwrap();
            let (quote, _) = ContractRenewalManager::try_build_expiry_day_offer(
                &team,
                p,
                date,
                None,
                5000,
                &WageStructureSnapshot::from_team(&team),
            )
            .unwrap();
            (
                format!("{quote:?}"),
                p.extension_choice(date),
                RandomEngine::gen_f64(),
            )
        })
    };
    let expected = quote(109);
    for level in [50, 110, 150] {
        assert_eq!(expected, quote(level));
    }
}

#[test]
fn the_silent_roster_is_not_a_fresh_start_at_the_next_window_or_on_expiry() {
    use crate::club::player::mind::access::{Blockage, CareerAccess};
    use crate::club::player::mind::objective::{Action, Extension};
    use crate::transfers::TransferWindowManager;
    let first = ExpiryRenewalFixtures::d(2026, 8, 3);
    let expiry = ExpiryRenewalFixtures::d(2028, 6, 30);
    let mut p = TestPlayer::new(1)
        .age(24)
        .on(first)
        .position(PlayerPositionType::Goalkeeper)
        .drive(15.0, 7.0)
        .contract_until(30_000, expiry)
        .build();
    let access = CareerAccess {
        club: 100,
        team: 10,
        available: true,
        settled: true,
        cause: Some(Blockage::NoProgramme),
        fixtures: Some(0),
        senior_fixture: true,
        ..Default::default()
    };
    let mut sought = false;
    let mut leaving = false;
    for week in 0..100 {
        let day = first + Duration::weeks(week);
        if day >= expiry {
            break;
        }
        p.mind.career.history.observe(100, day, access);
        let mut s = p.mind_situation(day, 1, "gb");
        let calendar = TransferWindowManager::for_country(1, "gb", day);
        let close = calendar.next_main_window_close(1, day).unwrap();
        s.days_to_main_window_close = (close - day).num_days() as u16;
        p.review_objective(&s, day, 100);
        let aim = p.mind.career.objective.unwrap();
        assert!(aim.review > day);
        sought |= aim.action == Action::SeekPlacement;
        leaving |= aim.action == Action::Move;
        if week >= 14 {
            assert!(!p.extension_supported(day));
        }
        if week == 18 {
            p.begin_registration();
        }
    }
    let log = p.mind.career.history;
    assert_eq!(log.unresolved, Some(first));
    assert!(
        sought && leaving && log.failed_windows >= 1,
        "{sought} {leaving} {log:?}"
    );
    assert!(log.waiting_days >= 600);
    assert_eq!(p.statistics.total_games(), 0);
    assert_eq!(p.extension_choice(expiry), Extension::Decline);
    let mut country = ExpiryRenewalFixtures::country(vec![
        TestClub::new(100)
            .players(vec![p, ExpiryRenewalFixtures::anchor(expiry)])
            .build(),
    ]);
    assert!(ExpiryRenewalFixtures::run(&mut country, expiry).is_empty());
    let p = ExpiryRenewalFixtures::find_player(&country, 100, 1);
    assert!(p.contract.is_none());
    assert_eq!(
        ExpiryRenewalFixtures::history_count(p, RENEWAL_OFFERED_LABEL),
        0
    );
}

#[test]
fn rejected_expiry_offer_falls_through_to_release() {
    let date = ExpiryRenewalFixtures::d(2026, 6, 10);
    // The player is his own top earner, so the wage-structure cap
    // turns the final offer into a pay cut; loyalty 5 rejects every
    // pay-cut branch deterministically.
    let leaver = ExpiryRenewalFixtures::player(
        1,
        PlayerPositionType::Striker,
        ExpiryRenewalFixtures::attrs(8.0, 5.0),
        100_000,
        PlayerSquadStatus::FirstTeamRegular,
        date,
    );
    let main = ExpiryRenewalFixtures::team(10, 100, vec![leaver]);
    let club = ExpiryRenewalFixtures::club(100, main);
    let mut country = ExpiryRenewalFixtures::country(vec![club]);

    ExpiryRenewalFixtures::run(&mut country, date);

    let p = ExpiryRenewalFixtures::find_player(&country, 100, 1);
    assert!(
        p.contract.is_none(),
        "rejected expiry offer must still end in release"
    );
    assert_eq!(
        ExpiryRenewalFixtures::history_count(p, RENEWAL_OFFERED_LABEL),
        1,
        "the final offer must be on record even when it fails"
    );
    assert_eq!(
        ExpiryRenewalFixtures::history_count(p, RENEWAL_REJECTED_LABEL),
        1,
        "rejection must use the existing rejection label"
    );
}

#[test]
fn loaned_in_expired_parent_contract_is_not_renewed_by_borrower() {
    let date = ExpiryRenewalFixtures::d(2026, 6, 10);
    let mut loanee = ExpiryRenewalFixtures::player(
        1,
        PlayerPositionType::Striker,
        ExpiryRenewalFixtures::attrs(8.0, 12.0),
        50_000,
        PlayerSquadStatus::FirstTeamRegular,
        date,
    );
    // Parent club 99 owns the (expired) permanent contract; the
    // borrower (club 100) only holds the loan agreement.
    loanee.contract_loan = Some(PlayerClubContract::new_loan(
        20_000,
        ExpiryRenewalFixtures::d(2026, 12, 31),
        99,
        1,
        100,
    ));
    let main = ExpiryRenewalFixtures::team(10, 100, vec![loanee]);
    let club = ExpiryRenewalFixtures::club(100, main);
    let mut country = ExpiryRenewalFixtures::country(vec![club]);

    ExpiryRenewalFixtures::run(&mut country, date);

    let p = ExpiryRenewalFixtures::find_player(&country, 100, 1);
    assert_eq!(
        ExpiryRenewalFixtures::history_count(p, RENEWAL_OFFERED_LABEL),
        0,
        "the borrower must not make an expiry-day offer on a loanee"
    );
    let parent_contract = p
        .contract
        .as_ref()
        .expect("parent contract is not the borrower's to clear");
    assert_eq!(
        parent_contract.expiration, date,
        "parent contract must be left exactly as it was"
    );
}

#[test]
fn renewed_player_is_excluded_from_same_day_free_agent_flow() {
    let date = ExpiryRenewalFixtures::d(2026, 6, 10);
    let renewer = ExpiryRenewalFixtures::player(
        1,
        PlayerPositionType::Goalkeeper,
        ExpiryRenewalFixtures::attrs(8.0, 12.0),
        10_000,
        PlayerSquadStatus::FirstTeamRegular,
        date,
    );
    // High anchor for the same reason as the acceptance test above:
    // the capped offer must clear the keeper's walk-away floor.
    let anchor = ExpiryRenewalFixtures::player(
        2,
        PlayerPositionType::Striker,
        ExpiryRenewalFixtures::attrs(8.0, 12.0),
        700_000,
        PlayerSquadStatus::KeyPlayer,
        ExpiryRenewalFixtures::d(2028, 6, 30),
    );
    let club_a = ExpiryRenewalFixtures::club(
        100,
        ExpiryRenewalFixtures::team(10, 100, vec![renewer, anchor]),
    );
    // Club B has an empty main squad — the hungriest possible buyer:
    // the emergency pass would grab any available free-agent keeper.
    let club_b = ExpiryRenewalFixtures::club(200, ExpiryRenewalFixtures::team(20, 200, Vec::new()));
    let mut country = ExpiryRenewalFixtures::country(vec![club_a, club_b]);

    let global_signings = ExpiryRenewalFixtures::run(&mut country, date);

    assert!(global_signings.is_empty());
    let p = ExpiryRenewalFixtures::find_player(&country, 100, 1);
    assert!(
        p.contract.as_ref().is_some_and(|c| c.expiration > date),
        "player must have renewed at his own club"
    );
    let club_b_roster: usize = country
        .clubs
        .iter()
        .find(|c| c.id == 200)
        .unwrap()
        .teams
        .teams
        .iter()
        .map(|t| t.players.players.len())
        .sum();
    assert_eq!(
        club_b_roster, 0,
        "a renewed player must not be signable as a same-day free agent"
    );
    assert!(
        country.transfer_market.transfer_history.is_empty(),
        "no free transfer may be recorded for a renewed player"
    );
}

/// Spec test #3: a player who has already rejected a season's worth of
/// renewal offers and is still asking for a wage the club won't fund
/// must NOT receive yet another identical expiry-day proposal. The
/// final offer is suppressed (the club lets him walk) instead of
/// spamming the same losing deal — no new RENEWAL_OFFERED row appears.
#[test]
fn repeated_rejected_renewal_does_not_spam_expiry_day_offer() {
    use crate::club::player::contract::RENEWAL_OFFERED_LABEL;
    use crate::club::player::mailbox::{PlayerContractAsk, RejectionReason};

    let date = ExpiryRenewalFixtures::d(2026, 6, 10);
    let mut player = ExpiryRenewalFixtures::player(
        1,
        PlayerPositionType::MidfielderCenter,
        ExpiryRenewalFixtures::attrs(8.0, 8.0),
        100_000,
        PlayerSquadStatus::FirstTeamRegular,
        date,
    );
    // Three renewal offers already made (and turned down) this rolling
    // year — the season's worth of attempts is spent.
    for offer_date in [
        ExpiryRenewalFixtures::d(2026, 1, 10),
        ExpiryRenewalFixtures::d(2026, 3, 10),
        ExpiryRenewalFixtures::d(2026, 5, 10),
    ] {
        player.decision_history.add(
            offer_date,
            "3y · $110,000/y".to_string(),
            RENEWAL_OFFERED_LABEL.to_string(),
            "Coach".to_string(),
        );
    }
    // His standing ask is a wage well above anything the club's
    // valuation produces from the match record — the only sticking point
    // is money, with no clause / role / length demand to grant.
    player.pending_contract_ask = Some(PlayerContractAsk {
        desired_salary: 800_000,
        desired_years: 3,
        recorded_on: ExpiryRenewalFixtures::d(2026, 5, 10),
        demanded_status: None,
        demanded_release_clause: None,
        demanded_signing_bonus: None,
        rejection_reason: Some(RejectionReason::LowSalary),
    });

    let offers_before = ExpiryRenewalFixtures::history_count(&player, RENEWAL_OFFERED_LABEL);
    assert_eq!(
        offers_before, 3,
        "fixture must start with three prior offers"
    );

    let main = ExpiryRenewalFixtures::team(10, 100, vec![player]);
    let club = ExpiryRenewalFixtures::club(100, main);
    let mut country = ExpiryRenewalFixtures::country(vec![club]);

    ExpiryRenewalFixtures::run(&mut country, date);

    let p = ExpiryRenewalFixtures::find_player(&country, 100, 1);
    assert_eq!(
        ExpiryRenewalFixtures::history_count(p, RENEWAL_OFFERED_LABEL),
        3,
        "no fourth identical offer may be made — the expiry offer is suppressed"
    );
    assert!(
        p.contract.is_none(),
        "with no improved offer the player walks for free on expiry"
    );
}
