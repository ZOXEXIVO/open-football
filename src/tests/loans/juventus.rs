//! Reconstruct manual registrations without scripting the loans that follow.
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
const RETURNS: [u32; 12] = [
    2000383909, 2000456939, 2000515716, 2000372588, 2000556531, 2000378966, 2000425725, 2000386590,
    2000294239, 2000588349, 2000487699, 71088179,
];

pub(super) struct Juventus {
    players: &'static [u32],
    owners: Vec<(u32, u32)>,
}

impl Juventus {
    pub(super) fn prepare(w: &mut SimulatorData, returns: bool) -> Self {
        let players: &[u32] = if returns { &RETURNS } else { &SIX };
        let juventus = (776, 1139);
        let spartak = (791, 1529);
        let cherno = (760, 138156);
        let mut moves = vec![
            (spartak, juventus, 40000.),
            (spartak, juventus, 50000.),
            ((1649, 94), juventus, 100000.),
            (spartak, juventus, 150000.),
            ((1653, 421), juventus, 50000.),
        ];
        if returns {
            moves.extend([
                ((1651, 315), juventus, 1300000.),
                (juventus, cherno, 100000.),
                (juventus, spartak, 100000.),
                (juventus, spartak, 8000.),
                ((1652, 399), spartak, 100000.),
                (juventus, spartak, 80000.),
                ((800, 1885), cherno, 13000000.),
            ]);
        }
        LoanLook::track(players);
        let mut owners = vec![juventus; players.len()];
        for (i, (seller, buyer, fee)) in moves.into_iter().enumerate() {
            let id = players[i];
            assert_eq!(w.player_with_team(id).unwrap().1.club_id, seller.1);
            Self::transfer(w, id, seller, buyer, fee);
            owners[i] = buyer;
        }
        for (&id, &(_, owner)) in players.iter().zip(&owners) {
            assert_eq!(w.player_with_team(id).unwrap().1.club_id, owner);
        }
        Self { players, owners }
    }
    fn transfer(
        w: &mut SimulatorData,
        id: u32,
        (country, club): (u32, u32),
        (destination, buyer): (u32, u32),
        fee: f64,
    ) {
        let day = w.date.date();
        let team = w.club(buyer).unwrap().teams.main().unwrap();
        let reputation = w
            .country(destination)
            .unwrap()
            .leagues
            .leagues
            .iter()
            .find(|l| Some(l.id) == team.league_id)
            .unwrap()
            .reputation;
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
        if SIX[..5].contains(&id) {
            assert!(matches!(role, PlayerSquadStatus::NotYetSet));
        }
        let movement = DeferredTransfer::unnegotiated(
            id,
            country,
            club,
            destination,
            buyer,
            fee,
            reputation,
            PromisedSquadStatus::of_status(&role),
        );
        assert!(TransferExecutor::editor_transfer(w, &movement, day));
        let receipt = CompletedTransfer::new(
            id,
            name,
            club,
            sid,
            seller_name,
            buyer,
            buyer_name,
            day,
            CurrencyValue::new(fee, Currency::Usd),
            TransferType::Permanent,
        );
        w.country_mut(destination)
            .unwrap()
            .transfer_market
            .transfer_history
            .push(receipt.with_reason(TransferReason::key("signing_reason_manual")));
        w.reconcile_indexes();
        println!("bought {id} {club} {fee} {role:?}");
    }
    pub(super) fn observe(&self, w: &SimulatorData, day: NaiveDate, games: &[MatchResult]) {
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
                    if self.players.contains(id) {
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

        for (&id, &(country, owner)) in self.players.iter().zip(&self.owners) {
            let market = &w.country(country).unwrap().transfer_market;
            let Some((p, t)) = w.player_with_team(id) else {
                println!("missing {day} {id}");
                continue;
            };
            let h = &p.mind.career.history;
            let a = h.home;
            let list = market.public_listing(owner, id, TransferListingType::Loan);
            let fee = list.map_or(-1., |l| l.asking_price.amount);
            let plan = w
                .club(owner)
                .unwrap()
                .transfer_plan
                .loan_out_candidates
                .iter()
                .find(|c| c.player_id == id)
                .map(|c| c.reason);
            let interest = w.clubs_interested_in_player(id).len();
            if let Some(policy) = &p.plan {
                println!(
                    "pathway {day} {id} {owner} {:?} {:?} {:?} {} {:?} {:?} {:?} {:?} {} {:?}",
                    policy.owner,
                    policy.role,
                    policy.stage,
                    policy.review_on,
                    policy.intention.objective,
                    policy.intention.reason,
                    policy.loan_purpose,
                    policy.last_verdict,
                    policy.loans_used,
                    p.contract.as_ref().map(|c| &c.squad_status)
                );
            }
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
