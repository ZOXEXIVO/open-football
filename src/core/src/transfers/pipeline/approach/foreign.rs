//! The cross-border half of opening a negotiation.
//!
//! Three passes, which the comments inside the old 894-line
//! `initiate_foreign_negotiations` already named: read every buying club's
//! shortlist for names that are not in this country, resolve each one against
//! the world and decide the offer, then write the listings and negotiations.
//!
//! The offer itself is **not** here. It is [`super::ApproachBuilder`], shared
//! with the domestic pass — this file used to carry a copy of it, with a dozen
//! comments saying "mirror the domestic path", which is exactly how the two
//! drifted apart. What is genuinely cross-border stays: resolving the player's
//! club across the world index, the foreigner-registration gate, and the
//! seller-side facts staged here because the buying country's resolver cannot
//! reach back over the border to recompute them.

use crate::club::process::SellerCover;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::gate::TransferMoveAssessment;
use crate::transfers::gate::build::Suitor;
use crate::transfers::loan::LoanAssetGuard;
use crate::transfers::pipeline::approach::ApproachPass;
use crate::transfers::squad::development::DevelopmentCapacity;
use crate::transfers::value::PlayerValuationCalculator;
use crate::transfers::value::asking::AskingPrice;
use crate::transfers::view::club::ClubView;
use crate::transfers::view::player::PlayerView;
use chrono::NaiveDate;
use log::debug;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::OnceCell;
use std::sync::Arc;

use crate::SimulatorData;
use crate::shared::CurrencyValue;
use crate::transfers::MarketMap;
use crate::{Club, Country, Player};

use super::*;

/// A name on some club's shortlist that is not in this country.
struct ForeignCandidate {
    buying_club_id: u32,
    player_id: u32,
    shortlist_request_id: u32,
}

/// A cross-border approach, decided and waiting to be written. Everything the
/// shared builder produced, plus the seller-side facts only this side of the
/// border can see.
struct ResolvedNeg {
    arrival: ArrivalCandidate,
    buying_club_id: u32,
    player_nationality: u32,
    selling_country_id: u32,
    selling_continent_id: u32,
    selling_country_code: String,
    selling_club_id: u32,
    player_id: u32,
    is_loan: bool,
    has_option_to_buy: bool,
    is_prospect_purchase: bool,
    offer: TransferOffer,
    reason: TransferReason,
    shortlist_request_id: u32,
    selling_rep: f32,
    buying_rep: f32,
    player_age: u8,
    player_ambition: f32,
    asking_price: CurrencyValue,
    player_name: String,
    selling_club_name: String,
    player_sold_from: Option<(u32, f64)>,
    offered_annual_wage: u32,
    buying_league_reputation: u16,
    /// The SELLER's league reputation — see the domestic action.
    selling_league_reputation: u16,
    /// The player's big-stage pull, staged for the resolver.
    player_stage_inclination: f32,
    /// Cold cross-border approach (target not seller-advertised).
    /// Stamped on the negotiation so the resolver applies the
    /// unsolicited base chance — the foreign path used to leave
    /// the flag unset and cold calls abroad engaged at the easier
    /// solicited baseline.
    is_unsolicited: bool,
    /// Seller-side player importance captured at creation (same 0..1
    /// scale as the domestic resolver computes). Rides into the
    /// foreign club-fee resolver so a foreign deal faces the same
    /// importance-driven seller reservation as a domestic one,
    /// instead of a flat mid-range constant.
    foreign_seller_importance: f32,
    /// The seller's cover for him, read with his club in scope.
    foreign_seller_cover: SellerCover,
    foreign_seller_floor: f64,
    /// The buyer's own ceiling for this deal and the tier of the
    /// request it answers — see the domestic action.
    buyer_ceiling_fee: Option<f64>,
    approved_fee: Option<f64>,
    mandate: Option<SigningMandate>,
    brief_tier: Option<BriefTier>,
    /// Selling club's `(annual income, wage bill, wage budget)` — see
    /// the staged field on the negotiation.
    foreign_seller_finances: (i64, i64, i64),
    /// The player's own side of the appraisal, captured here
    /// because this is the last moment his country is in scope.
    /// See [`crate::transfers::gate::appraisal::PlayerStance`].
    staged_stance: PlayerStance,
    /// Sporting distance of the move — needs both clubs, so it is
    /// read here rather than guessed at resolution.
    staged_sporting_drop: f32,
}

/// The pass itself: read the shortlists, resolve each name, write the result.
pub(in crate::transfers::pipeline) struct ForeignApproachPass;
impl ForeignApproachPass {
    pub(in crate::transfers::pipeline) fn run(
        data: &mut SimulatorData,
        country_id: u32,
        date: NaiveDate,
    ) {
        let candidates = Self::candidates(data, country_id);
        if candidates.is_empty() {
            return;
        }

        let mut resolved: Vec<ResolvedNeg> = Vec::new();
        // Foreign candidates the final cross-border gate refuses — marked
        // on the shortlist so the cursor advances instead of stalling.
        let mut foreign_rejected: Vec<PlausibilityReject> = Vec::new();
        // The world map, taken once outside the loop: the geography gate
        // reads it per candidate.
        //
        // Cloned rather than borrowed because the resolve pass below needs
        // `data` for the country lookups.
        let market_map = Arc::clone(&data.market_map);
        // Foreigner-quota room per buying club, counted lazily and once.
        let mut foreign_registration = ForeignRegistrationGuard::default();

        for cand in candidates {
            match Self::resolve(
                data,
                &cand,
                &mut foreign_registration,
                &ForeignTick {
                    country_id,
                    date,
                    market_map: market_map.as_ref(),
                },
            ) {
                Resolution::Approach(neg) => resolved.push(*neg),
                Resolution::Refused(reject) => foreign_rejected.push(reject),
                Resolution::Skip => {}
            }
        }

        Self::commit(data, country_id, date, resolved);
        Self::apply_rejects(data, country_id, foreign_rejected);
    }

    /// Pass 1 — read: every shortlist candidate this country does not hold.
    fn candidates(data: &SimulatorData, country_id: u32) -> Vec<ForeignCandidate> {
        let mut candidates: Vec<ForeignCandidate> = Vec::new();

        if let Some(country) = data.country(country_id) {
            // The country's own players, gathered the first time a
            // shortlist entry the index cannot place asks whether he is
            // local. Nothing below writes, so the market is read once.
            let own_players: OnceCell<FxHashSet<u32>> = OnceCell::new();
            let active_counts: OnceCell<FxHashMap<u32, u32>> = OnceCell::new();
            let active_pairs: OnceCell<FxHashSet<(u32, u32)>> = OnceCell::new();
            for club in &country.clubs {
                let plan = &club.transfer_plan;
                if !plan.initialized || !plan.can_start_negotiation() {
                    continue;
                }

                // Same squad-cap gate as the domestic path: a club whose
                // Main roster is full keeps agreeing cross-border deals the
                // executor then refuses, holding slots and budget for the
                // whole multi-phase lifetime each time.
                if !ClubView::can_accept_player(club) {
                    continue;
                }

                let actual_active = active_counts
                    .get_or_init(|| country.transfer_market.active_negotiation_counts())
                    .get(&club.id)
                    .copied()
                    .unwrap_or(0);
                if actual_active >= plan.max_concurrent_negotiations {
                    continue;
                }

                // Per-tick slot budget, mirroring the domestic pass — the
                // one-shot cap check above let a club with N shortlists
                // open N foreign negotiations in a single tick, blowing
                // past `max_concurrent_negotiations`.
                let slots_available = plan
                    .max_concurrent_negotiations
                    .saturating_sub(actual_active) as usize;
                let mut negotiations_this_club = 0usize;

                for shortlist in &plan.shortlists {
                    if negotiations_this_club >= slots_available {
                        break;
                    }
                    if shortlist.has_pursuing_candidate() || shortlist.all_exhausted() {
                        continue;
                    }

                    // Mirror the domestic request-liveness gate: vetoed
                    // (board_approved == false / Abandoned) and Fulfilled
                    // requests must not be pursued abroad either.
                    let request_live = plan
                        .transfer_requests
                        .iter()
                        .find(|r| r.id == shortlist.transfer_request_id)
                        .map(|r| {
                            r.status != TransferRequestStatus::Abandoned
                                && r.status != TransferRequestStatus::Fulfilled
                                && r.board_approved != Some(false)
                        })
                        .unwrap_or(true);
                    if !request_live {
                        continue;
                    }

                    let candidate = match shortlist.current_candidate() {
                        Some(c) if c.status == ShortlistCandidateStatus::Available => c,
                        _ => continue,
                    };

                    // Only process if player is NOT in the local country
                    let is_local = match data.indexed_player_place(candidate.player_id) {
                        Some((found_in, ..)) => found_in == country_id,
                        None => own_players
                            .get_or_init(|| {
                                country
                                    .clubs
                                    .iter()
                                    .flat_map(|club| club.teams.teams.iter())
                                    .flat_map(|team| team.players.players.iter())
                                    .map(|player| player.id)
                                    .collect()
                            })
                            .contains(&candidate.player_id),
                    };
                    if is_local {
                        continue;
                    }

                    if active_pairs
                        .get_or_init(|| country.transfer_market.active_negotiation_pairs())
                        .contains(&(candidate.player_id, club.id))
                    {
                        continue;
                    }

                    candidates.push(ForeignCandidate {
                        buying_club_id: club.id,
                        player_id: candidate.player_id,
                        shortlist_request_id: shortlist.transfer_request_id,
                    });
                    negotiations_this_club += 1;
                }
            }
        }

        candidates
    }

    /// Pass 2 — resolve one candidate: read both sides, gate the move, and
    /// stage the seller-side facts the buyer's own country cannot recompute.
    fn resolve(
        data: &SimulatorData,
        cand: &ForeignCandidate,
        foreign_registration: &mut ForeignRegistrationGuard,
        tick: &ForeignTick<'_>,
    ) -> Resolution {
        let Some(seller) = Self::seller(data, cand.player_id, tick) else {
            return Resolution::Skip;
        };
        let Some(buyer) = Self::buyer(data, cand, tick, &seller) else {
            return Resolution::Skip;
        };

        // ── Registration gate ────────────────────────────────────────
        // Counted per (club, group) and memoised for this pass: this is
        // the one buy path that reached `from_global` with no squad-fit
        // snapshot at all, so a club at its foreigner quota could open
        // talks for a foreigner it could never register. Its candidates
        // are normally gated upstream by the shortlist, but a
        // `KnownPlayerMemory` or staff-recommendation candidate arrives
        // without one.
        //
        // Read as a gate, not a preference: the registration rule is
        // TRUTH about the buyer, and truth is what gates read.
        if let Some(rejection) =
            Self::registration_rejection(cand, &seller, &buyer, foreign_registration)
        {
            return rejection;
        }

        // ── Final foreign plausibility gate ──────────────────────────
        // Mirror the domestic gate in `initiate_negotiations`: before
        // fabricating a SyntheticUnsolicited listing or opening talks,
        // assess the FULL cross-border move with both clubs/countries in
        // hand. A lower-league side abroad chasing an important
        // first-teamer at a much stronger club cannot credibly reach
        // negotiation — refuse it here so no synthetic listing is created
        // and the shortlist advances past the dud. This is the gate that
        // stops Sambenedettese opening talks for a Spartak first-teamer.
        let assessment = match Self::assess(cand, &seller, &buyer, tick) {
            Ok(assessment) => assessment,
            Err(resolution) => return resolution,
        };

        // A parent that will not lend him gives the same answer abroad as at
        // home, and a buyer abroad cannot be told it at the table.
        if buyer.is_loan
            && !LoanAssetGuard::willingness_for(seller.club, seller.player, tick.date).entertains()
        {
            return Resolution::Refused(Self::reject(cand));
        }

        let staged = Self::stage_seller_facts(&seller, &buyer, &assessment, tick.date);
        Self::offer(seller, buyer, staged, cand, tick)
    }

    /// Whether the buying club has a registration slot for this passport.
    fn registration_rejection(
        cand: &ForeignCandidate,
        seller: &ForeignSeller<'_>,
        buyer: &ForeignBuyer<'_>,
        foreign_registration: &mut ForeignRegistrationGuard,
    ) -> Option<Resolution> {
        let player = seller.player;
        if !foreign_registration.would_block(buyer.country, cand.buying_club_id, player.country_id)
        {
            return None;
        }
        debug!(
            "Foreign negotiation suppressed: club {} has no registration slot for {} ({})",
            cand.buying_club_id, cand.player_id, seller.player_name
        );
        Some(Resolution::Refused(Self::reject(cand)))
    }

    /// The full cross-border plausibility read, with both clubs and
    /// countries in hand. `Err` carries the resolution the caller returns.
    fn assess(
        cand: &ForeignCandidate,
        seller: &ForeignSeller<'_>,
        buyer: &ForeignBuyer<'_>,
        tick: &ForeignTick<'_>,
    ) -> Result<TransferMoveAssessment, Resolution> {
        let date = tick.date;
        let market_map = tick.market_map;
        let player = seller.player;
        let player_name = &seller.player_name;
        let selling_club_name = &seller.club_name;
        let asking_price = &seller.asking_price;
        let buy_club = buyer.club;
        let budget = buyer.budget;
        let is_loan = buyer.is_loan;

        let Some(summary) = PlayerSummaryBuilder::one(seller.country, seller.club, player, date)
        else {
            return Err(Resolution::Skip);
        };
        let assessment = TransferMovePlausibility::read(
            &buyer.suitor,
            &summary,
            MoveTerms::for_player(player, buy_club, date, is_loan, true, asking_price.amount),
            market_map,
        );
        if TransferTrace::is(cand.player_id) {
            TransferTrace::line(
                cand.player_id,
                "plaus",
                format!(
                    "buyer={} ({}) seller={} stage={:?} asking={:.0} budget={:.0} — {}",
                    buy_club.name,
                    buy_club.id,
                    selling_club_name,
                    assessment.stage,
                    asking_price.amount,
                    budget,
                    assessment.diagnostics.explain(),
                ),
            );
        }
        if !assessment.reaches(PursuitAction::Negotiate.needs()) {
            debug!(
                "Foreign negotiation suppressed: club {} won't pursue {} ({}) from {} — {}",
                cand.buying_club_id,
                cand.player_id,
                player_name,
                selling_club_name,
                assessment.diagnostics.explain()
            );
            return Err(Resolution::Refused(Self::reject(cand)));
        }

        Ok(assessment)
    }

    /// The seller-side facts a foreign resolver cannot recompute later,
    /// captured while his country is still in scope.
    fn stage_seller_facts(
        seller: &ForeignSeller<'_>,
        buyer: &ForeignBuyer<'_>,
        assessment: &TransferMoveAssessment,
        date: NaiveDate,
    ) -> StagedSellerFacts {
        let sell_country = seller.country;
        let sell_club = seller.club;
        let player = seller.player;

        // Capture seller-side importance now (full cross-border context
        // in scope) so the foreign club-fee resolver applies the same
        // importance-driven reservation a domestic seller would, instead
        // of a flat constant that made foreign buys too easy. The
        // assessment already derived it from the seller's squad-status
        // and position rank.
        let seller_importance = assessment.diagnostics.importance;
        // How ready the seller is to replace him, read now for the same
        // reason: abroad, the resolver cannot see the selling club.
        let seller_days_left =
            TransferWindowManager::for_country(sell_country.id, &sell_country.code, date)
                .current_window_dates(sell_country.id, date)
                .map(|(_, closes)| (closes - date).num_days());
        // The fee is not known yet; what the seller's own books value him
        // at is what any name behind him is weighed against.
        let (seller_league_rep, seller_club_rep) =
            PlayerValuationCalculator::seller_context_from_club(sell_club);
        let his_value = player.value(date, seller_league_rep, seller_club_rep);
        let seller_cover = sell_club.seller_cover(player.id, his_value, seller_days_left);
        // The seller's books, staged now: at resolution time this club
        // sits inside another country's borrow, so the windfall model
        // could not otherwise ask what the fee is worth to him.
        // The player's own side of the decision, captured while his
        // country is still in scope. Personal terms are resolved by the
        // BUYING country's pass, where he is unreachable — so without
        // this the cross-border path could only fall back to a bare
        // prestige wall, which is precisely what refused every money
        // move before the money was looked at (L1).
        let sporting_drop = assessment.diagnostics.sporting_drop;
        // No listing is bound to a cross-border approach — the buyer
        // reads his badges, not a row in its own market.
        let availability = AvailabilityView::read(player, buyer.is_loan, None);
        let stance = PlayerStanceBuilder::build(&StanceInputs {
            player,
            seller_country: sell_country,
            seller_club: sell_club,
            buyer_club_id: buyer.club.id,
            rep_diff: buyer.rep - seller.rep,
            importance: seller_importance,
            // The ONE availability reading, type-matched to the deal
            // on the table ([`AvailabilityView`]): a loan-listed man
            // was collecting the seller's-advert push toward a
            // PERMANENT move abroad and not toward the same move at
            // home.
            listed_by_club: availability.listed_by_club,
            available: availability.available_soft,
            months_to_tournament: sell_country
                .months_to_tournament_for(player.nationality_continent_id),
            date,
        });

        let finances = (
            sell_club.finance.estimated_annual_income(date),
            sell_club
                .teams
                .iter()
                .map(|t| t.get_annual_salary() as i64)
                .sum::<i64>(),
            sell_club
                .board
                .season_targets
                .as_ref()
                .map(|t| t.wage_budget.max(0) as i64)
                .unwrap_or(0),
        );

        StagedSellerFacts {
            seller_importance,
            seller_cover,
            seller_finances: finances,
            stance,
            sporting_drop,
        }
    }

    /// The reject this candidate leaves on its shortlist.
    fn reject(cand: &ForeignCandidate) -> PlausibilityReject {
        PlausibilityReject {
            club_id: cand.buying_club_id,
            player_id: cand.player_id,
            shortlist_request_id: cand.shortlist_request_id,
        }
    }

    /// The buying side: who is asking, what it can spend, and — from the
    /// director of football — whether this is a buy, a loan, or a loan with
    /// an option.
    fn buyer<'a>(
        data: &'a SimulatorData,
        cand: &ForeignCandidate,
        tick: &ForeignTick<'_>,
        seller: &ForeignSeller<'_>,
    ) -> Option<ForeignBuyer<'a>> {
        let country_id = tick.country_id;
        let date = tick.date;
        let player = seller.player;
        let player_age = seller.player_age;
        let selling_rep = seller.rep;
        let asking_price = &seller.asking_price;

        let buy_country = data.country(country_id)?;
        let buy_club = buy_country
            .clubs
            .iter()
            .find(|c| c.id == cand.buying_club_id)?;

        let suitor = Suitor::of(buy_country, buy_club, date);
        let buying_rep = suitor.standing;
        let rep_level = buy_club
            .teams
            .main()
            .or_else(|| buy_club.teams.teams.first())
            .map(|t| t.reputation.level())
            .unwrap_or(ReputationLevel::Amateur);
        let budget = suitor.spend();

        let request = buy_club
            .transfer_plan
            .transfer_requests
            .iter()
            .find(|r| r.id == cand.shortlist_request_id);

        // Scout-side context for the foreign target. Monitoring rows
        // live with the buying club's plan; believed ability/potential
        // feeds the buy/loan decision and the offer strategy — hidden
        // PA is never consulted.
        let scout = Self::scout_view(&buy_club.transfer_plan, cand.player_id);

        let buying_league_reputation = suitor.division;

        // Same "gettable" / wage-room signals as the domestic path.
        let target_available = Self::target_available(player);
        let wage_headroom = Self::wage_headroom(buy_club);
        let expected_wage = WageCalculator::expected_annual_wage(
            player,
            player_age,
            buying_rep,
            buying_league_reputation,
        );

        let prospect_ctx = ProspectSigningContext {
            scout_assessed: scout.assessed,
            scout_confidence: scout.confidence,
            project_supported: request
                .is_some_and(|r| r.reason == TransferNeedReason::DevelopmentSigning)
                && DevelopmentCapacity::in_country(buy_club, buy_country, Some(player.id), date)
                    .budget(
                        player.position().position_group(),
                        scout
                            .assessed
                            .map_or_else(|| AbilityEstimator::observable_level(player), |v| v.0),
                        scout.confidence.unwrap_or(0.0),
                        asking_price.amount.max(1.0),
                        f64::from(expected_wage),
                    )
                    >= asking_price.amount.max(1.0),
            seller_rep_score: selling_rep,
            buyer_rep_score: buying_rep,
            target_available,
            wage_headroom,
            expected_wage,
        };

        let approach = ApproachPass::determine_transfer_approach(
            &rep_level,
            budget,
            asking_price.amount,
            request,
            player_age,
            MarketCadence::is_mid_season_window_for(&buy_country.code, date),
            buy_club.finance.balance.balance,
            &buy_club.philosophy,
            &prospect_ctx,
        );

        let is_loan = !matches!(approach, TransferApproach::PermanentTransfer);
        let has_option_to_buy = matches!(approach, TransferApproach::LoanWithOption);
        let is_prospect_purchase = !is_loan
            && matches!(
                request.map(|r| &r.reason),
                Some(TransferNeedReason::DevelopmentSigning)
            );

        Some(ForeignBuyer {
            country: buy_country,
            club: buy_club,
            suitor,
            rep: buying_rep,
            league_reputation: buying_league_reputation,
            budget,
            request,
            monitoring: scout.monitoring,
            scouting_report: scout.scouting_report,
            approach,
            is_loan,
            has_option_to_buy,
            is_prospect_purchase,
        })
    }

    /// The monitoring row and latest report behind one name, with the
    /// believed numbers the buy/loan decision reads.
    fn scout_view(plan: &ClubTransferPlan, player_id: u32) -> ScoutView<'_> {
        let monitoring = plan
            .scout_monitoring
            .iter()
            .find(|m| m.player_id == player_id);
        let scouting_report = plan
            .scouting_reports
            .iter()
            .find(|r| r.player_id == player_id);
        let assessed = monitoring
            .map(|m| (m.current_assessed_ability, m.current_assessed_potential))
            .or_else(|| scouting_report.map(|r| (r.assessed_ability, r.assessed_potential)));
        let confidence = monitoring
            .map(|m| m.confidence)
            .or_else(|| scouting_report.map(|r| r.confidence));
        ScoutView {
            monitoring,
            scouting_report,
            assessed,
            confidence,
        }
    }

    /// A peer/bigger seller only parts with a prospect who is listed, wants
    /// out, or barely plays.
    fn target_available(player: &Player) -> bool {
        player.statuses.has(PlayerStatusType::Lst)
            || player.statuses.has(PlayerStatusType::Loa)
            || player.statuses.has(PlayerStatusType::Req)
            || player.statuses.has(PlayerStatusType::Unh)
            || (player.statistics.played + player.statistics.played_subs) < 10
    }

    /// The board's annual wage mandate minus what the club already pays.
    fn wage_headroom(club: &Club) -> Option<f64> {
        let committed_wages: f64 = club
            .teams
            .iter()
            .map(|t| t.get_annual_salary() as f64)
            .sum();
        club.board
            .season_targets
            .as_ref()
            .map(|t| (t.wage_budget.max(0) as f64 - committed_wages).max(0.0))
    }

    /// The offer, from the shared builder, plus the staging this reach adds.
    fn offer(
        seller: ForeignSeller<'_>,
        buyer: ForeignBuyer<'_>,
        staged: StagedSellerFacts,
        cand: &ForeignCandidate,
        tick: &ForeignTick<'_>,
    ) -> Resolution {
        let Some(action) = Self::build_action(&buyer, &seller, cand, tick) else {
            return Resolution::Skip;
        };

        // A seller-advertised player (transfer- or loan-listed) makes
        // this a solicited approach; anyone else is a cold call. The
        // domestic path derives the same flag from the listing table;
        // the player's own status flags are the cross-border proxy.
        let is_unsolicited = !seller.player.statuses.has(PlayerStatusType::Lst)
            && !seller.player.statuses.has(PlayerStatusType::Loa);

        let neg = ResolvedNeg {
            arrival: action.arrival,
            player_nationality: seller.player.country_id,
            buying_club_id: cand.buying_club_id,
            selling_country_id: seller.country_id,
            selling_continent_id: seller.continent_id,
            selling_country_code: seller.country_code,
            selling_club_id: seller.club_id,
            player_id: cand.player_id,
            is_loan: buyer.is_loan,
            has_option_to_buy: buyer.has_option_to_buy,
            is_prospect_purchase: buyer.is_prospect_purchase,
            offer: action.offer,
            reason: action.reason,
            shortlist_request_id: cand.shortlist_request_id,
            selling_rep: seller.rep,
            buying_rep: buyer.rep,
            player_age: seller.player_age,
            player_ambition: seller.player_ambition,
            asking_price: seller.asking_price,
            player_name: seller.player_name,
            selling_club_name: seller.club_name,
            player_sold_from: seller.player.sold_from,
            offered_annual_wage: action.offered_annual_wage,
            buying_league_reputation: buyer.league_reputation,
            selling_league_reputation: seller.league_reputation,
            player_stage_inclination: seller.player.big_stage_inclination,
            foreign_seller_floor: action.seller_book_floor,
            buyer_ceiling_fee: action.buyer_ceiling_fee,
            approved_fee: action.approved_fee,
            mandate: action.mandate,
            brief_tier: action.brief_tier,
            is_unsolicited,
            foreign_seller_importance: staged.seller_importance,
            foreign_seller_cover: staged.seller_cover,
            foreign_seller_finances: staged.seller_finances,
            staged_stance: staged.stance,
            staged_sporting_drop: staged.sporting_drop,
        };

        Resolution::Approach(Box::new(neg))
    }

    /// The shared builder, called with this reach's drift and staging.
    fn build_action(
        buyer: &ForeignBuyer<'_>,
        seller: &ForeignSeller<'_>,
        cand: &ForeignCandidate,
        tick: &ForeignTick<'_>,
    ) -> Option<NegotiationAction> {
        let buy_club = buyer.club;
        let avg_ability = Self::avg_ability(buy_club);
        let buyer_valuation_rep = Self::buyer_valuation_reputation(buy_club, avg_ability);

        // The offer itself. One implementation, shared with the domestic
        // pass: strategy, asking price, wage, deal valuation, the man he
        // would replace, the opening ratio, the clauses and the reason all
        // live in `ApproachBuilder::build` now. This pass used to carry a
        // copy of all of it, with a dozen comments saying "mirror the
        // domestic path" — which is exactly how the two drifted.
        //
        // What could not be shared is named in `ApproachDrift`. Those are
        // the places the two copies had already diverged; each is spelled
        // out here rather than quietly resolved by the merge, because each
        // one moves money and wants its own census run.
        let buy_team = buy_club.teams.teams.first()?;
        let outcome = ApproachBuilder::build(
            &ApproachBuyer {
                club: buy_club,
                suitor: &buyer.suitor,
                team: buy_team,
                plan: &buy_club.transfer_plan,
                rep_score: buyer.rep,
                league_reputation: buyer.league_reputation,
                avg_ability,
                budget: buyer.budget,
            },
            &ApproachTarget {
                player: seller.player,
                selling_club: seller.club,
                selling_club_id: seller.club_id,
                selling_rep_score: seller.rep,
                selling_league_reputation: seller.league_reputation,
                // Rivalry is a domestic idea in this model; the
                // cross-border pass has never read it.
                is_rival: false,
                monitoring: buyer.monitoring,
                scouting_report: buyer.scouting_report,
            },
            buyer.request,
            &ApproachContext {
                buy_country: buyer.country,
                sell_country: seller.country,
                market_map: tick.market_map,
                price_level: seller.price_level,
                date: tick.date,
                shortlist_request_id: cand.shortlist_request_id,
                approach: buyer.approach.clone(),
                is_loan: buyer.is_loan,
                has_option_to_buy: buyer.has_option_to_buy,
                is_prospect_purchase: buyer.is_prospect_purchase,
            },
            &ApproachDrift {
                allocated_budget: buyer.budget,
                valuation_reputation: buyer_valuation_rep,
                shortlist_rank: None,
                competition_count: None,
                loan_appearance_fee: false,
                generic_reason_fallback: true,
                // Already gated, harder, above — that assessment is where
                // the staged seller-side facts came from.
                final_gate_fee: None,
            },
        );
        match outcome {
            ApproachOutcome::Approach(action) => Some(*action),
            ApproachOutcome::Refused => None,
        }
    }

    /// The buying team's average current ability, floored at 50 for an empty
    /// roster.
    fn avg_ability(club: &Club) -> u8 {
        club.teams
            .teams
            .first()
            .map(|t| {
                let avg = t.players.current_ability_avg();
                if avg == 0 { 50 } else { avg }
            })
            .unwrap_or(50)
    }

    /// The standing the valuation model reads, falling back to ability when
    /// the club's market-value score has not been seeded.
    fn buyer_valuation_reputation(club: &Club, avg_ability: u8) -> u16 {
        club.teams
            .teams
            .first()
            .map(|t| t.reputation.market_value_score())
            .filter(|&s| s > 0)
            .unwrap_or_else(|| (avg_ability as u16).saturating_mul(100).min(10_000))
    }

    /// The selling side, read while his country is still in scope.
    fn seller<'a>(
        data: &'a SimulatorData,
        player_id: u32,
        tick: &ForeignTick<'_>,
    ) -> Option<ForeignSeller<'a>> {
        let country_id = tick.country_id;
        let date = tick.date;
        // Resolve the player's current foreign club via the O(1)
        // global index (verified, with a full-scan fallback for a
        // stale entry) instead of re-walking the whole world per
        // candidate.
        let found = ApproachPass::resolve_foreign_player_club(data, country_id, player_id);

        let (sell_country_id, sell_club_id, sell_price_level, sell_continent_id, sell_country_code) =
            found?;

        let sell_country = data.country(sell_country_id)?;
        let sell_club = sell_country.clubs.iter().find(|c| c.id == sell_club_id)?;
        let player = PlayerView::find_player_in_club(sell_club, player_id)?;
        if player.is_on_loan() {
            return None;
        }
        // Use the selling-side country reference (already in scope as
        // `sell_country`) so its country-specific calendar is honoured
        // — the buyer-side window doesn't apply when the player sits
        // in a different country's market.
        let sell_window =
            TransferWindowManager::for_country(sell_country.id, &sell_country.code, date)
                .current_window_dates(sell_country_id, date);
        if player.is_transfer_protected(date, sell_window) {
            return None;
        }

        let asking_price = AskingPrice::calculate_asking_price(
            player,
            sell_country,
            sell_club,
            date,
            sell_price_level,
        );
        let player_age = player.age(date);
        let player_ambition = player.skills.mental.determination;
        let player_name = player.full_name.to_string();
        let selling_club_name = sell_club.name.clone();

        let selling_rep = sell_club
            .teams
            .teams
            .first()
            .map(|t| t.reputation.world as f32 / 10000.0)
            .unwrap_or(0.3);
        let selling_league_reputation = sell_club
            .teams
            .teams
            .first()
            .and_then(|t| t.league_id)
            .and_then(|lid| sell_country.leagues.leagues.iter().find(|l| l.id == lid))
            .map(|l| l.reputation)
            .unwrap_or(0);

        Some(ForeignSeller {
            country: sell_country,
            club: sell_club,
            player,
            country_id: sell_country_id,
            club_id: sell_club_id,
            continent_id: sell_continent_id,
            country_code: sell_country_code,
            price_level: sell_price_level,
            asking_price,
            player_age,
            player_ambition,
            player_name,
            club_name: selling_club_name,
            rep: selling_rep,
            league_reputation: selling_league_reputation,
        })
    }

    /// Pass 3 — write: create the listings and open the negotiations.
    fn commit(
        data: &mut SimulatorData,
        country_id: u32,
        date: NaiveDate,
        resolved: Vec<ResolvedNeg>,
    ) {
        // Pass 3: Write — create listings and negotiations
        for mut action in resolved {
            let country = match data.country_mut(country_id) {
                Some(c) => c,
                None => continue,
            };

            if let Some(mandate) = action.mandate.filter(|m| m.prospect_objective.is_some())
                && !ArrivalProjection::supports_prospect(
                    country,
                    action.arrival,
                    &action.offer,
                    &mandate,
                    date,
                )
            {
                continue;
            }
            if !ArrivalProjection::prepare(
                country,
                action.arrival,
                &mut action.offer,
                action.is_loan,
                true,
                date,
            ) {
                continue;
            }

            let listing = TransferListing::new_with_origin(
                action.player_id,
                action.selling_club_id,
                0,
                action.asking_price,
                date,
                if action.is_loan {
                    TransferListingType::Loan
                } else {
                    TransferListingType::Transfer
                },
                TransferListingOrigin::SyntheticUnsolicited,
            );
            country.transfer_market.add_listing(listing);

            if let Some(neg_id) = country.transfer_market.start_negotiation(
                action.player_id,
                action.buying_club_id,
                action.offer,
                date,
                action.selling_rep,
                action.buying_rep,
                action.player_age,
                action.player_ambition,
            ) {
                if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
                    negotiation.is_loan = action.is_loan;
                    negotiation.has_option_to_buy = action.has_option_to_buy;
                    negotiation.is_unsolicited = action.is_unsolicited;
                    negotiation.reason = action.reason;
                    negotiation.selling_country_id = Some(action.selling_country_id);
                    negotiation.target_nationality = Some(action.player_nationality);
                    negotiation.selling_continent_id = Some(action.selling_continent_id);
                    negotiation.selling_country_code = action.selling_country_code;
                    negotiation.player_sold_from = action.player_sold_from;
                    negotiation.player_name = action.player_name;
                    negotiation.selling_club_name = action.selling_club_name;
                    negotiation.open_salary_at(action.offered_annual_wage);
                    // The player's resolution-time reservation for a
                    // cross-border move: his expected wage at the buyer
                    // plus a ~10% relocation premium. The opening offer
                    // sits below it on purpose — that gap is what the
                    // personal-terms wage rounds close when the deal
                    // stalls on money instead of dying outright.
                    negotiation.staged_reservation_wage =
                        Some(((action.offered_annual_wage as f64) * 1.10) as u32);
                    negotiation.buying_league_reputation = action.buying_league_reputation;
                    negotiation.selling_league_reputation = action.selling_league_reputation;
                    negotiation.player_stage_inclination = action.player_stage_inclination;
                    negotiation.foreign_seller_importance = Some(action.foreign_seller_importance);
                    negotiation.foreign_seller_cover = Some(action.foreign_seller_cover);
                    negotiation.foreign_seller_floor = Some(action.foreign_seller_floor);
                    negotiation.foreign_seller_finances = Some(action.foreign_seller_finances);
                    negotiation.staged_stance = Some(action.staged_stance);
                    negotiation.staged_sporting_drop = Some(action.staged_sporting_drop);
                    negotiation.buyer_ceiling_fee = action.buyer_ceiling_fee;
                    negotiation.approved_fee = action.approved_fee;
                    negotiation.mandate = action.mandate;
                    negotiation.brief_tier = action.brief_tier;
                }

                ApproachPass::record_pursuit(
                    country,
                    action.buying_club_id,
                    action.shortlist_request_id,
                    action.player_id,
                    action.is_prospect_purchase,
                );

                debug!(
                    "Foreign negotiation: Club {} started negotiation for player {} from country {}",
                    action.buying_club_id, action.player_id, action.selling_country_id
                );
            }
        }
    }

    /// Mark every refused candidate so its shortlist cursor advances.
    fn apply_rejects(
        data: &mut SimulatorData,
        country_id: u32,
        foreign_rejected: Vec<PlausibilityReject>,
    ) {
        // Apply the foreign plausibility rejects: mark each shortlist
        // candidate unavailable and advance the shortlist so the next
        // pursuit cycle skips the impossible move instead of retrying it.
        if !foreign_rejected.is_empty()
            && let Some(country) = data.country_mut(country_id)
        {
            for reject in foreign_rejected {
                if let Some(club) = country.clubs.iter_mut().find(|c| c.id == reject.club_id)
                    && let Some(shortlist) = club
                        .transfer_plan
                        .shortlists
                        .iter_mut()
                        .find(|s| s.transfer_request_id == reject.shortlist_request_id)
                {
                    if let Some(candidate) = shortlist
                        .candidates
                        .iter_mut()
                        .find(|c| c.player_id == reject.player_id)
                    {
                        candidate.status = ShortlistCandidateStatus::Unavailable;
                    }
                    shortlist.advance_to_next();
                }
                ApproachPass::on_negotiation_resolved(
                    country,
                    reject.club_id,
                    reject.player_id,
                    false,
                );
            }
        }
    }
}

/// The tick a cross-border approach is decided against.
struct ForeignTick<'a> {
    country_id: u32,
    date: NaiveDate,
    market_map: &'a MarketMap,
}

/// The buying side of a cross-border move.
struct ForeignBuyer<'a> {
    country: &'a Country,
    club: &'a Club,
    suitor: Suitor<'a>,
    rep: f32,
    league_reputation: u16,
    budget: f64,
    request: Option<&'a TransferRequest>,
    monitoring: Option<&'a ScoutPlayerMonitoring>,
    scouting_report: Option<&'a DetailedScoutingReport>,
    /// Buy, loan, or loan-with-option — the director of football's call.
    approach: TransferApproach,
    is_loan: bool,
    has_option_to_buy: bool,
    is_prospect_purchase: bool,
}

/// The recruitment department's read on one foreign target: the monitoring
/// row, the latest report, and the believed numbers they carry.
struct ScoutView<'a> {
    monitoring: Option<&'a ScoutPlayerMonitoring>,
    scouting_report: Option<&'a DetailedScoutingReport>,
    assessed: Option<(u8, u8)>,
    confidence: Option<f32>,
}

/// What only the seller's side of the border can see, captured while his
/// country is still in scope. The buying country's resolver runs the rest of
/// the negotiation with no way to reach back for any of it — which is why
/// these exist at all, and why retiring them is its own step.
struct StagedSellerFacts {
    seller_importance: f32,
    seller_cover: SellerCover,
    seller_finances: (i64, i64, i64),
    stance: PlayerStance,
    sporting_drop: f32,
}

/// The selling side of a cross-border move, read while his country is in scope.
struct ForeignSeller<'a> {
    country: &'a Country,
    club: &'a Club,
    player: &'a Player,
    country_id: u32,
    club_id: u32,
    continent_id: u32,
    country_code: String,
    price_level: f32,
    asking_price: CurrencyValue,
    player_age: u8,
    player_ambition: f32,
    player_name: String,
    club_name: String,
    rep: f32,
    league_reputation: u16,
}

/// What resolving one candidate produced.
enum Resolution {
    Approach(Box<ResolvedNeg>),
    /// The staged cross-border model refused: mark the shortlist candidate.
    Refused(PlausibilityReject),
    /// Nothing to mark — the player moved, is protected, or could not be read.
    Skip,
}
