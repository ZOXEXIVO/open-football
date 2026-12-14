use super::*;
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::transfers::deal::TransferType;
use crate::transfers::pipeline::TransferNeedReason;
use crate::transfers::pipeline::advice::AdviceWindow;
use crate::utils::random::engine::RandomEngine;
use chrono::Duration;

impl AdviceWindow {
    fn play(mut self) -> (usize, Vec<u32>) {
        let initial_tips = self.home.clubs[0].transfer_plan.staff_recommendations.len();
        self.intake();
        let date = Self::date();
        let map = MarketMap::default();
        ShortlistPass::evaluate_board_approvals(&mut self.home, date);
        self.home.transfer_market.transfer_window_open = true;
        let countries = if self.foreign {
            vec![self.home, self.seller]
        } else {
            vec![self.home]
        };
        let mut world = SimulatorData::new(
            date.and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), countries, vec![])],
            GlobalCompetitions::new(vec![]),
        );
        let mut activity = TransferActivitySummary::new();
        for offset in 0..48 {
            let day = date + Duration::days(offset);
            if offset < 28 {
                let country = world.country_mut(1).unwrap();
                ShortlistPass::evaluate_board_approvals(country, day);
                ApproachPass::initiate_negotiations(country, &map, day);
                ApproachPass::initiate_foreign_negotiations(&mut world, 1, day);
            }
            let outcomes = NegotiationPass::resolve_pending_negotiations(
                world.country_mut(1).unwrap(),
                day,
                &map,
                &[],
                &mut activity,
            );
            assert!(
                TransferExecutor::move_all(&mut world, &outcomes.deferred, day)
                    .failed
                    .is_empty()
            );
        }
        let country = world.country(1).unwrap();
        let market = &country.transfer_market;
        let plan = &country.clubs[0].transfer_plan;
        let purchases: Vec<_> = market
            .transfer_history
            .iter()
            .filter(|r| {
                r.to_club_id == 1
                    && r.fee.amount > 0.0
                    && matches!(r.transfer_type, TransferType::Permanent)
            })
            .map(|r| {
                assert!(country.clubs[0].teams.contains_player(r.player_id));
                let origin = r.reason.advice.as_ref().unwrap();
                assert_eq!((origin.staff, origin.filed), (501, date));
                let purpose = if self.foreign {
                    TransferNeedReason::QualityUpgrade
                } else {
                    TransferNeedReason::DepthCover
                };
                assert_eq!(r.reason.key, purpose.as_signing_reason_key());
                r.player_id
            })
            .collect();
        println!(
            "buyer=1 tips={} jobs={:?} talks={:?} purchases={purchases:?}",
            initial_tips,
            plan.transfer_requests
                .iter()
                .map(|r| (r.id, &r.reason, r.min_ability, r.board_approved))
                .collect::<Vec<_>>(),
            market
                .negotiations
                .values()
                .map(|n| (
                    n.player_id,
                    n.is_loan,
                    &n.phase,
                    &n.status,
                    &n.rejection_reason,
                    n.current_offer.base_fee.amount,
                    n.buyer_ceiling_fee
                ))
                .collect::<Vec<_>>()
        );
        (market.negotiations.len(), purchases)
    }
}

#[test]
fn opening_window_role_outcomes() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    for stream in [1707, 7, 17, 29, 43, 1] {
        println!("stream={stream}");
        for (stocked, foreign) in [(true, false), (false, false), (false, true)] {
            let result = RandomEngine::with_country_stream(stream, || {
                AdviceWindow::market(stocked, foreign).play()
            });
            let expected = if stocked {
                (0, vec![])
            } else if foreign && stream != 1 {
                (1, vec![])
            } else {
                (1, vec![81])
            };
            assert_eq!(
                result, expected,
                "stream {stream}, stocked {stocked}, foreign {foreign}"
            );
        }
    }
}
