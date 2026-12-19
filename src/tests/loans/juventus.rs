//! Reconstruct the six registrations without changing the shipped database.
use chrono::NaiveDate;
use simulator_core::club::team::squad_life::SquadLadder;
use simulator_core::country::result::transfers::{DeferredTransfer, TransferExecutor};
use simulator_core::r#match::MatchResult;
use simulator_core::shared::{Currency, CurrencyValue};
use simulator_core::transfers::deal::offer::PromisedSquadStatus;
use simulator_core::transfers::loan::observation::LoanLook;
use simulator_core::transfers::{
    CompletedTransfer, TransferListingType, TransferReason, TransferType,
};
use simulator_core::world::SimulatorData;
use simulator_core::{Person, PlayerSquadStatus};

const SIX: [u32; 6] = [
    2000383909, 2000456939, 2000515716, 2000372588, 2000556531, 2000425725,
];
pub(super) struct Juventus;
impl Juventus {
    pub(super) fn prepare(w: &mut SimulatorData) {
        LoanLook::track(&SIX);
        for (i, (c, o, fee)) in [
            (791, 1529, 40000.),
            (791, 1529, 50000.),
            (1649, 94, 100000.),
            (791, 1529, 150000.),
            (1653, 421, 50000.),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(w.player_with_team(SIX[i]).unwrap().1.club_id, o);
            Self::transfer(w, SIX[i], c, o, fee);
        }
        for id in SIX {
            assert_eq!(w.player_with_team(id).unwrap().1.club_id, 1139);
        }
    }
    fn transfer(w: &mut SimulatorData, id: u32, country: u32, club: u32, fee: f64) {
        let day = w.date.date();
        let team = w.club(1139).unwrap().teams.main().unwrap();
        let p = w.player(id).unwrap();
        let name = p.full_name.to_string();
        let seller = w.club(club).unwrap().teams.main().unwrap();
        let sid = seller.id;
        let seller_name = seller.name.clone();
        let buyer_name = team.name.clone();
        let ladder = SquadLadder::on(team, day);
        let role = ladder.assess(p).map_or(PlayerSquadStatus::NotYetSet, |v| {
            ladder.arrival_status(v, p.age(day), p.position().position_group())
        });
        assert!(matches!(role, PlayerSquadStatus::NotYetSet));
        let movement = DeferredTransfer::unnegotiated(
            id,
            country,
            club,
            776,
            1139,
            fee,
            8750,
            PromisedSquadStatus::of_status(&role),
        );
        assert!(TransferExecutor::editor_transfer(w, &movement, day));
        let receipt = CompletedTransfer::new(
            id,
            name,
            club,
            sid,
            seller_name,
            1139,
            buyer_name,
            day,
            CurrencyValue::new(fee, Currency::Usd),
            TransferType::Permanent,
        );
        w.country_mut(776)
            .unwrap()
            .transfer_market
            .transfer_history
            .push(receipt.with_reason(TransferReason::key("signing_reason_manual")));
        w.reconcile_indexes();
        println!("bought {id} {club} {fee} {role:?}");
    }
    pub(super) fn observe(w: &SimulatorData, day: NaiveDate, games: &[MatchResult]) {
        for m in games {
            let Some(d) = m.details.as_ref() else {
                continue;
            };
            for sheet in [&d.left_team_players, &d.right_team_players] {
                if [1139, 98036631, 98036632].contains(&sheet.team_id) {
                    println!(
                        "fixture {day} {} {} {}",
                        sheet.team_id, m.league_id, m.friendly
                    );
                }
                for id in sheet.main.iter().chain(&sheet.substitutes_used) {
                    if SIX.contains(id) {
                        println!(
                            "played {day} {id} {} {} {} {} {:?}",
                            sheet.team_id,
                            m.league_id,
                            m.friendly,
                            sheet.main.contains(id),
                            d.player_stats.get(id).map(|r| r.minutes_played)
                        );
                    }
                }
            }
        }

        let market = &w.country(776).unwrap().transfer_market;
        for id in SIX {
            let Some((p, t)) = w.player_with_team(id) else {
                println!("missing {day} {id}");
                continue;
            };
            let h = &p.mind.career.history;
            let a = h.home;
            let list = market.public_listing(1139, id, TransferListingType::Loan);
            let fee = list.map_or(-1., |l| l.asking_price.amount);
            let plan = w
                .club(1139)
                .unwrap()
                .transfer_plan
                .loan_out_candidates
                .iter()
                .find(|c| c.player_id == id)
                .map(|c| c.reason);
            let interest = w.clubs_interested_in_player(id).len();
            println!(
                "snapshot {day} {id} {} {:?} {fee} {interest} {plan:?} {:?} {} {} {} {} {} {} {} {:?} {:?} {:?} {:?} {:?} {}",
                t.club_id,
                t.team_type,
                a.cause,
                a.available,
                a.settled,
                a.internal,
                a.cover,
                a.eligible,
                a.starts,
                a.minutes,
                a.fixtures,
                p.mind.career.objective.map(|o| o.action),
                a.trial.map(|f| f.until),
                h.preference.map(|v| v.alternative),
                h.campaign.and_then(|c| c.decision).map(|d| d.action),
                p.owner_wage()
            );
        }
    }
}
