use super::*;
use crate::club::tick::SellerCover;
use crate::country::result::transfers::TransferTick;
use crate::transfers::deal::negotiation::SellerAgreement;
use crate::transfers::loan::LoanValuation;
use crate::utils::random::engine::RandomEngine;
use crate::world::SimulatorData;
use chrono::Datelike;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

struct SellerReview {
    deal: NegotiationData,
    cover: Option<SellerCover>,
}

impl NegotiationPass {
    /// Fee agreements can commit a seller in more than one buyer country. Resolve
    /// these rounds in order while both clubs and the seller's calendar are visible.
    pub(crate) fn decide_seller_fees(world: &mut SimulatorData, date: NaiveDate) {
        Self::refresh_loan_fees(world, date);
        let mut committed: FxHashMap<u32, Vec<u32>> = FxHashMap::default();
        let rounds = Self::seller_fee_rounds(world, date, &mut committed);
        let reviews: Vec<_> = rounds
            .par_iter()
            .map(|&(buyer, id)| Self::seller_review(world, buyer, id, date, &committed))
            .collect();
        let mut changed = FxHashSet::default();
        let mut signals = Vec::new();
        for ((buyer, id), review) in rounds.into_iter().zip(reviews) {
            let Some(mut review) = review else {
                continue;
            };
            // Both clubs can have other business in earlier rounds. Re-read
            // affected deals, including any cancellation and reserved cover.
            if changed.contains(&review.deal.selling_club_id)
                || changed.contains(&review.deal.buying_club_id)
            {
                let Some(live) = Self::seller_review(world, buyer, id, date, &committed) else {
                    continue;
                };
                review = live;
            }
            let SellerReview { deal, cover } = review;
            let seller_id = deal.selling_club_id;
            changed.extend([seller_id, deal.buying_club_id]);
            let player = deal.player_id;
            let NegotiationPhase::ClubNegotiation { round, .. } = deal.phase else {
                continue;
            };
            let Some(country) = world.country_mut(buyer) else {
                continue;
            };
            let Some(cover) = cover else {
                if let Some(n) = country.transfer_market.negotiations.get_mut(&id) {
                    n.reject_with_reason(NegotiationRejectionReason::SellerRefusedToNegotiate);
                }
                ApproachPass::on_negotiation_resolved(country, deal.buying_club_id, player, false);
                continue;
            };
            let n = country.transfer_market.negotiations.get_mut(&id).unwrap();
            if n.must_accept_fee() {
                n.advance_to_personal_terms(date);
                n.seller_decided_on = Some(date);
                n.seller_agreement = Some(SellerAgreement::AppreciatedLoan);
                n.foreign_seller_cover = Some(cover);
                let reserved = committed.entry(seller_id).or_default();
                if !reserved.contains(&player) {
                    reserved.push(player);
                }
                continue;
            }
            if RecruitmentPitch::reopen_after_manager_change(country, id, date) {
                continue;
            }
            let mut outcomes = NegotiationOutcomes {
                deferred: Vec::new(),
                free_agent_signings: Vec::new(),
                free_agent_rejected_ids: Vec::new(),
                player_signals: Vec::new(),
            };
            let seed = (u64::from(buyer) << 32 | u64::from(id))
                ^ (date.num_days_from_ce() as u64).rotate_left(17);
            let mut decide =
                || Self::resolve_club_negotiation(country, id, &deal, round, date, &mut outcomes);
            if RandomEngine::pinned_stream(seed).is_some() {
                RandomEngine::with_country_stream(seed, decide);
            } else {
                decide();
            }
            let n = country.transfer_market.negotiations.get_mut(&id).unwrap();
            n.seller_decided_on = Some(date);
            n.foreign_seller_cover = Some(cover);
            n.foreign_seller_importance = deal.foreign_seller_importance;
            if matches!(n.phase, NegotiationPhase::PersonalTerms { .. }) {
                n.seller_agreement = Some(Self::agreement(&deal, cover));
                let reserved = committed.entry(seller_id).or_default();
                reserved.push(player);
                reserved.extend(cover.replacement);
            }
            signals.extend(outcomes.player_signals);
        }
        TransferTick::deliver_pending_player_signals(world, &signals);
    }

    fn seller_review(
        world: &SimulatorData,
        buyer: u32,
        id: u32,
        date: NaiveDate,
        committed: &FxHashMap<u32, Vec<u32>>,
    ) -> Option<SellerReview> {
        let mut deal = Self::negotiation_data(world.country(buyer)?, id)?;
        let reserved = committed
            .get(&deal.selling_club_id)
            .map_or(&[][..], Vec::as_slice);
        let cover = Self::refresh_seller(world, buyer, &mut deal, id, date, reserved);
        Some(SellerReview { deal, cover })
    }

    fn agreement(deal: &NegotiationData, cover: SellerCover) -> SellerAgreement {
        if cover.release_clause {
            SellerAgreement::ReleaseClause
        } else if cover.board_mandated {
            SellerAgreement::BoardMandate
        } else if cover.forced {
            SellerAgreement::RequestedMove
        } else if cover.first_choice && !cover.viable_route {
            SellerAgreement::ExceptionalFee
        } else if cover.marketed
            || deal
                .listing_origin
                .is_some_and(|origin| origin.is_genuine_sale())
        {
            SellerAgreement::Marketed
        } else if cover.viable_route {
            SellerAgreement::Covered
        } else if cover.first_choice {
            SellerAgreement::ExceptionalFee
        } else {
            SellerAgreement::SquadDepth
        }
    }

    /// The player may be registered in a third country. Reassess before
    /// either seller phase, leaving personal terms and signed prices alone.
    fn refresh_loan_fees(world: &mut SimulatorData, date: NaiveDate) {
        let snapshot = &*world;
        let pending: Vec<_> = snapshot
            .continents
            .par_iter()
            .flat_map(|area| area.countries.par_iter())
            .flat_map_iter(|c| {
                c.transfer_market
                    .negotiations
                    .values()
                    .filter_map(move |n| {
                        let purchase = n.after_loan.as_deref()?;
                        if !n.is_phase_ready(date)
                            || !matches!(
                                n.phase,
                                NegotiationPhase::InitialApproach { .. }
                                    | NegotiationPhase::ClubNegotiation { .. }
                            )
                        {
                            return None;
                        }
                        let spell = purchase.id.spell;
                        let valuation =
                            snapshot
                                .player_with_team(n.player_id)
                                .and_then(|(p, team)| {
                                    if team.club_id != spell.borrower
                                        || spell.owner != Some(n.selling_club_id)
                                    {
                                        return None;
                                    }
                                    LoanValuation::read(p, spell, date)
                                });
                        Some((c.id, n.id, valuation))
                    })
            })
            .collect();
        for (country, id, value) in pending {
            if let Some(talk) = world
                .country_mut(country)
                .and_then(|c| c.transfer_market.negotiations.get_mut(&id))
            {
                talk.review_loan_fee(value, date);
            }
        }
    }

    fn seller_fee_rounds(
        world: &SimulatorData,
        date: NaiveDate,
        committed: &mut FxHashMap<u32, Vec<u32>>,
    ) -> Vec<(u32, u32)> {
        let orders: Vec<_> = world
            .continents
            .par_iter()
            .flat_map(|area| area.countries.par_iter())
            .map(|country| {
                let mut reservations = Vec::new();
                for n in country
                    .transfer_market
                    .negotiations
                    .values()
                    .filter(|n| n.reserves_arrival())
                {
                    if matches!(
                        n.phase,
                        NegotiationPhase::PersonalTerms { .. }
                            | NegotiationPhase::MedicalAndFinalization { .. }
                    ) {
                        let cover = n.foreign_seller_cover.filter(|_| !n.must_accept_fee());
                        reservations.push((
                            n.selling_club_id,
                            n.player_id,
                            cover.and_then(|c| c.replacement),
                        ));
                    }
                }
                let mut rounds = Vec::new();
                for id in SellerBidOrdering::order(country, date) {
                    let n = &country.transfer_market.negotiations[&id];
                    if !n.is_loan
                        && n.selling_club_id != 0
                        && matches!(n.phase, NegotiationPhase::ClubNegotiation { .. })
                    {
                        rounds.push((country.id, id));
                    }
                }
                (reservations, rounds)
            })
            .collect();
        let mut rounds = Vec::new();
        for (reservations, bids) in orders {
            for (seller, player, replacement) in reservations {
                let reserved = committed.entry(seller).or_default();
                if !reserved.contains(&player) {
                    reserved.push(player);
                    reserved.extend(replacement);
                }
            }
            rounds.extend(bids);
        }
        rounds
    }

    fn refresh_seller(
        world: &SimulatorData,
        buyer: u32,
        deal: &mut NegotiationData,
        id: u32,
        date: NaiveDate,
        committed: &[u32],
    ) -> Option<SellerCover> {
        let country = world.country(deal.selling_country_id.unwrap_or(buyer))?;
        let club = country
            .clubs
            .iter()
            .find(|c| c.id == deal.selling_club_id)?;
        let (p, team) = club
            .teams
            .iter()
            .find_map(|team| team.players.find(deal.player_id).map(|p| (p, team)))
            .or_else(|| world.player_with_team(deal.player_id))?;
        let owner = p
            .contract_loan
            .as_ref()
            .and_then(|c| c.loan_from_club_id)
            .unwrap_or(team.club_id);
        if owner != club.id {
            return None;
        }
        let offer = &world
            .country(buyer)?
            .transfer_market
            .negotiations
            .get(&id)?
            .current_offer;
        let upfront = TransferClause::upfront_after_installments(
            deal.offer_amount,
            country.id != buyer,
            &offer.clauses,
        );
        let obligations = p
            .sell_on_obligations
            .iter()
            .filter(|o| world.club(o.beneficiary_club_id).is_some())
            .map(|o| f64::from(o.percentage) * deal.offer_amount)
            .sum::<f64>();
        let net = (upfront - obligations).max(0.0);
        let window = PlanningCadence::deadline_window(country, date);
        let foreign = deal.selling_country_id.is_some();
        let mut cover = club.seller_cover(
            deal.player_id,
            net,
            window.days_left,
            date,
            committed,
            foreign,
        );
        let league_rep = team
            .league_id
            .and_then(|id| world.league(id))
            .map_or(0, |l| l.reputation);
        let value = p.value_with_price_level(
            date,
            country.settings.pricing.price_level,
            league_rep,
            team.reputation.market_value_score(),
        );
        let anchor = value.max(deal.asking_price).max(1.0);
        let waiting_days = p.plan().map_or(0, |plan| {
            (plan.intention.horizon - date).num_days().clamp(0, 365)
        });
        let wages_saved = f64::from(p.roster_wage()) * waiting_days as f64 / 365.0;
        cover.net_cash = net;
        cover.fair_ratio =
            Some((net + wages_saved + 0.65 * (deal.offer_amount - upfront).max(0.0)) / anchor);
        cover.forced = p.statuses.has(PlayerStatusType::Req);
        cover.release_clause = p.contract.as_ref().is_some_and(|c| {
            c.release_clause_triggered(deal.offer_amount, foreign)
                .is_some()
        });
        deal.foreign_seller_cover = Some(cover);
        if foreign {
            deal.foreign_seller_importance = Some(Self::calculate_player_importance(
                country,
                deal.player_id,
                deal.selling_club_id,
            ));
        }
        if deal.asking_price <= 0.0 {
            deal.asking_price = p.value(date, league_rep, team.reputation.market_value_score());
        }
        deal.player_is_available =
            AvailabilityView::read(p, false, deal.listing_origin).available_soft;
        Some(cover)
    }
}
