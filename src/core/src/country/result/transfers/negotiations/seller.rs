use super::*;
use crate::club::tick::SellerCover;
use crate::country::result::transfers::TransferTick;
use crate::transfers::deal::negotiation::SellerAgreement;
use crate::transfers::loan::LoanValuation;
use crate::utils::random::engine::RandomEngine;
use crate::world::SimulatorData;
use chrono::Datelike;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

struct SellerReview {
    deal: NegotiationData,
    cover: Option<SellerCover>,
}

struct SellerBid {
    country: u32,
    id: u32,
    seller: u32,
    buyer: u32,
    player: u32,
    parent_stream: bool,
}

impl SellerBid {
    /// A later bid must see any cover reserved by an earlier agreement, and
    /// either club can cancel related talks. Independent countries can move
    /// ahead. Within each country, keep the original preference order.
    fn batches(bids: Vec<Self>) -> Vec<Vec<(usize, Self)>> {
        let mut batches: Vec<Vec<_>> = Vec::new();
        let mut clubs = FxHashMap::default();
        let mut players = FxHashMap::default();
        let mut countries = FxHashMap::default();
        let mut parent = 0;
        for (index, bid) in bids.into_iter().enumerate() {
            let mut level = *countries.get(&bid.country).unwrap_or(&0);
            for club in [bid.seller, bid.buyer] {
                level = level.max(*clubs.get(&club).unwrap_or(&0));
            }
            level = level.max(*players.get(&bid.player).unwrap_or(&0));
            if bid.parent_stream {
                level = level.max(parent);
                parent = level;
            }
            countries.insert(bid.country, level);
            clubs.insert(bid.seller, level + 1);
            clubs.insert(bid.buyer, level + 1);
            players.insert(bid.player, level + 1);
            if level == batches.len() {
                batches.push(Vec::new());
            }
            batches[level].push((index, bid));
        }
        batches
    }
}

#[derive(Default)]
struct SellerChanges {
    reserved: Vec<(u32, u32, Option<u32>)>,
    signals: Vec<(usize, PendingPlayerSignal)>,
}

impl NegotiationPass {
    pub(crate) fn decide_seller_fees(world: &mut SimulatorData, date: NaiveDate) {
        Self::refresh_loan_fees(world, date);
        let mut committed = FxHashMap::default();
        let rounds = Self::seller_fee_rounds(world, date, &mut committed);
        let mut signals = Vec::new();
        for batch in SellerBid::batches(rounds) {
            let reviews: Vec<_> = batch
                .into_par_iter()
                .filter_map(|(index, bid)| {
                    let review = Self::seller_review(world, bid.country, bid.id, date, &committed)?;
                    Some((index, bid, review))
                })
                .collect();
            for changes in Self::apply_seller_reviews(world, date, reviews) {
                for (seller, player, replacement) in changes.reserved {
                    let reserved = committed.entry(seller).or_default();
                    if replacement.is_some() || !reserved.contains(&player) {
                        reserved.push(player);
                        reserved.extend(replacement);
                    }
                }
                signals.extend(changes.signals);
            }
        }
        signals.sort_by_key(|(index, _)| *index);
        let signals: Vec<_> = signals.into_iter().map(|(_, signal)| signal).collect();
        TransferTick::deliver_pending_player_signals(world, &signals);
    }

    fn apply_seller_reviews(
        world: &mut SimulatorData,
        date: NaiveDate,
        reviews: Vec<(usize, SellerBid, SellerReview)>,
    ) -> Vec<SellerChanges> {
        let mut by_country = FxHashMap::default();
        for (index, bid, review) in reviews {
            by_country
                .entry(bid.country)
                .or_insert_with(Vec::new)
                .push((index, bid, review));
        }
        let jobs = world
            .continents
            .iter_mut()
            .flat_map(|area| &mut area.countries)
            .filter_map(|country| by_country.remove(&country.id).map(|work| (country, work)));
        // A mandatory acceptance or a reopened pitch can draw a reply
        // date outside the per-bid stream. Keep those countries on the
        // caller in world order. The other jobs own disjoint countries.
        let (ordered, independent): (Vec<_>, Vec<_>) =
            jobs.partition(|(_, work)| work.iter().any(|(_, bid, _)| bid.parent_stream));
        let apply = |(country, work): (&mut Country, Vec<(usize, SellerBid, SellerReview)>)| {
            let mut changes = SellerChanges::default();
            for (index, bid, review) in work {
                Self::apply_seller_review(country, date, index, bid.id, review, &mut changes);
            }
            changes
        };
        let mut changes: Vec<_> = independent.into_par_iter().map(apply).collect();
        changes.extend(ordered.into_iter().map(apply));
        changes
    }

    fn apply_seller_review(
        country: &mut Country,
        date: NaiveDate,
        index: usize,
        id: u32,
        review: SellerReview,
        changes: &mut SellerChanges,
    ) {
        let SellerReview { deal, cover } = review;
        let seller_id = deal.selling_club_id;
        let player = deal.player_id;
        let NegotiationPhase::ClubNegotiation { round, .. } = deal.phase else {
            return;
        };
        let buyer = country.id;
        let Some(cover) = cover else {
            if let Some(n) = country.transfer_market.negotiations.get_mut(&id) {
                n.reject_with_reason(NegotiationRejectionReason::SellerRefusedToNegotiate);
            }
            ApproachPass::on_negotiation_resolved(country, deal.buying_club_id, player, false);
            return;
        };
        let n = country.transfer_market.negotiations.get_mut(&id).unwrap();
        if n.must_accept_fee() {
            n.advance_to_personal_terms(date);
            n.seller_decided_on = Some(date);
            n.seller_agreement = Some(SellerAgreement::AppreciatedLoan);
            n.foreign_seller_cover = Some(cover);
            changes.reserved.push((seller_id, player, None));
            return;
        }
        if RecruitmentPitch::reopen_after_manager_change(country, id, date) {
            return;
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
            changes
                .reserved
                .push((seller_id, player, cover.replacement));
        }
        changes
            .signals
            .extend(outcomes.player_signals.into_iter().map(|s| (index, s)));
    }

    fn seller_review(
        world: &SimulatorData,
        buyer: u32,
        id: u32,
        date: NaiveDate,
        committed: &FxHashMap<u32, Vec<u32>>,
    ) -> Option<SellerReview> {
        let mut deal = Self::negotiation_terms(world.country(buyer)?, id)?;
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
    ) -> Vec<SellerBid> {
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
                for id in SellerBidOrdering::filtered(country, date, |n| {
                    !n.is_loan
                        && n.selling_club_id != 0
                        && matches!(n.phase, NegotiationPhase::ClubNegotiation { .. })
                }) {
                    let n = &country.transfer_market.negotiations[&id];
                    rounds.push(SellerBid {
                        country: country.id,
                        id,
                        seller: n.selling_club_id,
                        buyer: n.buying_club_id,
                        player: n.player_id,
                        parent_stream: n.must_accept_fee()
                            || n.current_offer
                                .personal_terms
                                .as_ref()
                                .is_some_and(|terms| terms.pitch.is_some()),
                    });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fee_batches_preserve_shared_cover_and_country_order() {
        let bid = |country, seller, buyer, player, parent_stream| SellerBid {
            country,
            id: player,
            seller,
            buyer,
            player,
            parent_stream,
        };
        let batches = SellerBid::batches(vec![
            bid(1, 10, 20, 1, false),
            bid(1, 10, 21, 2, true),  // same seller
            bid(1, 11, 22, 3, false), // follows the second bid at home
            bid(2, 20, 30, 4, false), // earlier buyer is now the seller
            bid(3, 12, 31, 5, false), // independent
            bid(4, 13, 32, 6, true),  // preserve the order of caller draws
            bid(5, 14, 33, 2, false), // same player as the second bid
        ]);
        let order: Vec<Vec<_>> = batches
            .into_iter()
            .map(|batch| batch.into_iter().map(|(index, _)| index).collect())
            .collect();
        assert_eq!(order, [vec![0, 4], vec![1, 2, 3, 5], vec![6]]);
    }
}
