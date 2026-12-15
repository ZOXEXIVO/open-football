use super::types::{SquadAnalysis, TransferActivitySummary};
use crate::club::player::behaviour_config::HappinessConfig;
use crate::club::player::calculators::FreeAgentReleaseReason;
use crate::club::player::contract::{AffordabilityInput, ContractStalemate};
use crate::club::player::model::player::TransferRequestReason;
use crate::club::player::transfer::processing::UNHAPPY_LISTING_MIN_DAYS;
use crate::club::staff::perception::PotentialEstimator;
use crate::club::team::squad::{SquadAssetClass, SquadAssetProtection, SquadEvidenceContext};
use crate::club::{StrandedEffect, StrandedListing, StrandedMarket};
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::TransferWindowManager;
use crate::transfers::loan::LoanPipeline;
use crate::transfers::loan::guard::LoanAssetGuard;
use crate::transfers::pipeline::approach::ApproachPass;
use crate::transfers::pipeline::{LoanOutReason, TransferTrace};
use crate::transfers::value::PlayerValuationCalculator;
use crate::transfers::value::asking::AskingPrice;
use crate::transfers::{
    TransferListing, TransferListingOrigin, TransferListingStatus, TransferListingType,
    TransferMarket,
};
use crate::{
    Club, ClubLevelAnchor, ContractType, Country, HappinessEventType, Person, Player,
    PlayerFieldPositionGroup, PlayerPositionType, PlayerSquadStatus, PlayerStatusType,
    ReputationLevel, Team,
};
use crate::{PathwayStage, PlayerPlan, TransferItem};
use chrono::NaiveDate;
use log::debug;
use rustc_hash::{FxHashMap, FxHashSet};

#[cfg_attr(test, derive(Debug))]
pub(crate) enum ListingDecision {
    Keep,
    Transfer {
        reason: String,
    },
    Loan {
        reason: String,
        /// What the loan is FOR. Carried to the pathway so the purpose
        /// survives to the borrower rather than collapsing into a
        /// listing row nobody can read a motive off.
        purpose: LoanOutReason,
    },
    FreeTransfer,
    /// The player's live loan listing becomes a permanent listing in
    /// place — same row, same `listed_date`, so the listing's age, which the
    /// seller's floor and the player's resignation read, keeps the time
    /// already served on the loan list.
    UpgradeLoanToTransfer,
}

/// A loan listing that has found no borrower for this long, on a player
/// the club has also decided to sell, upgrades in place to a permanent
/// listing. Shared by the main-squad decision and the reserve branch so
/// the two squads keep one clock.
pub(crate) const LOAN_UNSOLD_UPGRADE_DAYS: i64 = 180;

/// What the country market already holds for a player, read once per
/// player before the listing decision. The decision is made on rows, not
/// on `Lst` / `Loa` badges: a badge is a claim about the market, and the
/// listing pass is what makes it true.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MarketPresence {
    /// An Available / InNegotiation permanent listing exists.
    pub for_sale: bool,
    /// `listed_date` of the oldest Available / InNegotiation loan listing.
    pub loan_listed_since: Option<NaiveDate>,
}

impl MarketPresence {
    pub(crate) fn of(market: &TransferMarket, player_id: u32) -> Self {
        let mut presence = Self::default();
        for listing in market
            .listings
            .iter()
            .filter(|l| l.player_id == player_id && l.status.is_open())
        {
            match listing.listing_type {
                TransferListingType::Transfer => presence.for_sale = true,
                TransferListingType::Loan => {
                    presence.loan_listed_since = Some(
                        presence
                            .loan_listed_since
                            .map_or(listing.listed_date, |d| d.min(listing.listed_date)),
                    );
                }
                TransferListingType::EndOfContract => {}
            }
        }
        presence
    }
}

struct PendingListing {
    player_id: u32,
    club_id: u32,
    team_id: u32,
    asking_price: CurrencyValue,
    listing_type: TransferListingType,
    reason: String,
    decided_by: String,
    /// What a loan listing is FOR. `None` for every other listing type.
    loan_purpose: Option<LoanOutReason>,
}

/// What one club's listing pass reads for every player it looks at: the
/// pricing inputs that do not change between players, and the coach whose
/// name goes on each decision.
struct ClubListingScope<'c> {
    club: &'c Club,
    date: NaiveDate,
    price_level: f32,
    decided_by: String,
}

/// What the numeric listing gates measure a player against: his own
/// numbers, his squad's, his club's standing, and what the club can hold.
/// Read once, at the top of the evaluation, so every gate below asks the
/// same questions of the same reading.
#[derive(Clone, Copy)]
struct ListingReading {
    age: u8,
    ca_i: i16,
    avg: i16,
    is_promising_youth: bool,
    rep_level: ReputationLevel,
    parent_holds: bool,
    affordability: AffordabilityInput,
}

/// Who the club puts on the market, and the rows that says so.
pub struct ListingPass;

impl ListingPass {
    /// List players for transfer based on pipeline decisions and staff evaluations.
    pub(crate) fn list_players_from_pipeline(
        country: &mut Country,
        date: NaiveDate,
        summary: &mut TransferActivitySummary,
    ) {
        let mut listings_to_add: Vec<PendingListing> = Vec::new();
        // Loan listings that have been shopped for months with no borrower
        // while the club has separately flagged the player for sale
        // (`contract.is_transfer_listed`) — upgraded in place to permanent
        // listings so a buyer, and the board's review of a stranded
        // listing, can finally reach them.
        let mut listings_to_upgrade: Vec<(u32, CurrencyValue)> = Vec::new();
        // Loan intents the weekly rebalance withdrew because it promoted
        // the player instead. The club has already stripped the badge and
        // the candidate row; the live market row is this pass's to pull.
        Self::withdraw_cancelled_loan_listings(country, date);
        let price_level = country.settings.pricing.price_level;
        let window_mgr = TransferWindowManager::for_country(country.id, &country.code, date);
        let current_window = window_mgr.current_window_dates(country.id, date);

        for club in &country.clubs {
            let squad_analysis = Self::analyze_squad_needs(club, date);

            if club.teams.teams.is_empty() {
                continue;
            }

            let main_team = &club.teams.teams[0];
            let scope = ClubListingScope {
                club,
                date,
                price_level,
                decided_by: main_team.staffs.head_coach_name(),
            };

            Self::main_squad_listings(
                country,
                &scope,
                main_team,
                &squad_analysis,
                current_window,
                &mut listings_to_add,
                &mut listings_to_upgrade,
            );

            Self::reserve_squad_listings(
                country,
                &scope,
                &mut listings_to_add,
                &mut listings_to_upgrade,
            );
        }

        // Cap club-decided listings so no position group on a main team
        // drops below a minimum. Player-initiated (REQ/UNH) listings are
        // honoured even when this leaves the group short — the player
        // wants out and the club must replace him.
        let (listings_to_add, capped_out) =
            Self::enforce_position_group_minimums(country, listings_to_add);

        // A club-decided listing the depth cap refused is not a listing
        // that happens later — it is a decision the club could not act on.
        // Leaving `is_transfer_listed` set would strand the player: the
        // flag blocks contract renewal and coach-agreed termination while
        // no market row exists for anyone to buy him from, so he runs his
        // deal down with no offers and no exit. Releasing the intent puts
        // him back in the squad properly; the surplus sweeps re-raise it
        // the moment the group has the depth to sell him.
        Self::release_capped_listing_intent(country, &capped_out);

        if !listings_to_add.is_empty() {
            debug!(
                "Transfer market: listing {} players for transfer/loan",
                listings_to_add.len()
            );
        }

        Self::apply_listings(country, date, summary, listings_to_add);

        Self::upgrade_stale_loan_listings(country, date, summary, listings_to_upgrade);

        // Self-healing: clear any `Lst` / `Loa` badge no longer backed by a
        // live market listing or a pending listing intent, so the flag and
        // the status can never drift into a stale "Transfer Listed".
        Self::reconcile_stale_market_statuses(country);
    }

    /// Pull the live loan listings of players whose club withdrew the loan
    /// intent — the weekly rebalance promoted them into the first team
    /// instead ([`crate::Club::rebalance_squads`]).
    ///
    /// The club can strip the badge and drop the candidate row on its own,
    /// but the market row lives on the country and would otherwise keep
    /// advertising a player his club has just promoted — and a listing
    /// riding a live negotiation is a deal in flight, so those are left
    /// alone and the withdrawal simply lapses.
    fn withdraw_cancelled_loan_listings(country: &mut Country, date: NaiveDate) {
        let withdrawn: Vec<_> = country
            .clubs
            .iter_mut()
            .flat_map(|club| {
                let seller = club.id;
                club.transfer_plan
                    .loan_withdrawals
                    .drain(..)
                    .map(move |id| (seller, id))
            })
            .collect();
        if withdrawn.is_empty() {
            return;
        }
        // A negotiation's listing ID is its permanent offset in this market.
        for listing in &mut country.transfer_market.listings {
            if listing.listing_type == TransferListingType::Loan
                && listing.status == TransferListingStatus::Available
                && withdrawn.contains(&(listing.club_id, listing.player_id))
            {
                listing.withdraw();
            }
        }
        for (_, player_id) in withdrawn {
            if TransferTrace::is(player_id) {
                TransferTrace::line(
                    player_id,
                    "list",
                    format!("pass=loan_withdrawal reason=promoted_instead date={date}"),
                );
            }
        }
    }

    /// A listing that exists because he asked ends when he stops asking.
    ///
    /// Daily, whatever the window: what he wants does not wait for one, and
    /// a row left standing is a row a buyer can act on. A bid in flight holds
    /// it until the bid resolves. If the club has since decided to sell him
    /// itself the row becomes the club's, under the reason it already wrote.
    pub(crate) fn withdraw_what_he_stopped_asking_for(country: &mut Country, date: NaiveDate) {
        let asked: Vec<(u32, u32, bool)> = country
            .transfer_market
            .listings
            .iter()
            .filter(|l| {
                l.listing_type == TransferListingType::Transfer
                    && l.origin == TransferListingOrigin::PlayerAsked
                    && l.status.is_open()
            })
            .map(|l| {
                (
                    l.player_id,
                    l.club_id,
                    l.status == TransferListingStatus::InNegotiation,
                )
            })
            .collect();
        for (player_id, club_id, bid_in_flight) in asked {
            let Some(club) = country.clubs.iter_mut().find(|c| c.id == club_id) else {
                continue;
            };
            let Some(team) = club
                .teams
                .teams
                .iter_mut()
                .find(|t| t.players.players.iter().any(|p| p.id == player_id))
            else {
                continue;
            };
            let Some(player) = team.players.players.iter_mut().find(|p| p.id == player_id) else {
                continue;
            };
            if player
                .contract
                .as_ref()
                .is_some_and(|c| c.is_transfer_listed)
            {
                for listing in country.transfer_market.listings.iter_mut().filter(|l| {
                    l.player_id == player_id
                        && l.club_id == club_id
                        && l.origin == TransferListingOrigin::PlayerAsked
                        && l.status.is_open()
                }) {
                    listing.origin = TransferListingOrigin::SellerListed;
                }
                continue;
            }
            if bid_in_flight || player.is_asking_to_leave(date) {
                continue;
            }
            player.on_listing_withdrawn(date);
            team.transfer_list.remove(player_id);
            club.transfer_plan.transfer_broadcasts.remove(&player_id);
            for listing in &mut country.transfer_market.listings {
                if listing.player_id == player_id
                    && listing.club_id == club_id
                    && listing.origin == TransferListingOrigin::PlayerAsked
                    && listing.status == TransferListingStatus::Available
                {
                    listing.withdraw();
                }
            }
            if TransferTrace::is(player_id) {
                TransferTrace::line(
                    player_id,
                    "list",
                    format!("pass=request_ended_withdrawal date={date}"),
                );
            }
        }
    }

    /// Clear a player's `Lst` / `Loa` market badge when it no longer reflects
    /// any market state — the self-healing counterpart to the listing pass
    /// above. The genuine delist events already clear these (a sale via
    /// `reset_on_club_change`, a free release via the free-agent sweep), so
    /// this is a guard against drift: a badge left behind when a listing is
    /// resolved or an intent flag cleared. Conservative and double-gated — a
    /// badge is removed ONLY when there is no active market listing of its
    /// type AND no pending intent (`is_transfer_listed` for `Lst`, a live
    /// loan-out candidate for `Loa`) — so a genuinely-listed player is never
    /// stripped off the market by mistake.
    fn reconcile_stale_market_statuses(country: &mut Country) {
        let mut transfer_listed: FxHashSet<u32> = FxHashSet::default();
        let mut loan_listed: FxHashSet<u32> = FxHashSet::default();
        for listing in &country.transfer_market.listings {
            if listing.status != TransferListingStatus::Available {
                continue;
            }
            match listing.listing_type {
                TransferListingType::Loan => {
                    loan_listed.insert(listing.player_id);
                }
                TransferListingType::Transfer => {
                    transfer_listed.insert(listing.player_id);
                }
                TransferListingType::EndOfContract => {}
            }
        }

        for club in country.clubs.iter_mut() {
            // Owned snapshot so the immutable borrow of `transfer_plan` ends
            // before the mutable walk of `teams` (disjoint `club` fields, but
            // the set outlives the borrow this way).
            let loan_candidates: FxHashSet<u32> = club
                .transfer_plan
                .loan_out_candidates
                .iter()
                .map(|c| c.player_id)
                .collect();
            for team in club.teams.teams.iter_mut() {
                for player in team.players.players.iter_mut() {
                    if player.statuses.has(PlayerStatusType::Lst) {
                        let flagged = player
                            .contract
                            .as_ref()
                            .map(|c| c.is_transfer_listed)
                            .unwrap_or(false);
                        if !flagged && !transfer_listed.contains(&player.id) {
                            player.statuses.remove(PlayerStatusType::Lst);
                        }
                    }
                    if player.statuses.has(PlayerStatusType::Loa)
                        && !loan_listed.contains(&player.id)
                        && !loan_candidates.contains(&player.id)
                    {
                        player.statuses.remove(PlayerStatusType::Loa);
                    }
                }
            }
        }
    }

    /// The transfer window has just closed with these players still on
    /// the market — the moment the limbo becomes real: nothing can
    /// change until the next window. One mood note per genuinely
    /// listed, unsold player. The availability broadcast and the board's
    /// stranded-listing review stay the machinery that resolves the
    /// listing; this is the player feeling the door shut.
    pub(crate) fn emit_window_close_limbo(country: &mut Country, date: NaiveDate) {
        // Pass 1 (read): genuine, still-open seller listings. Synthetic
        // rows and expiring contracts aren't a player waiting on a move.
        let listed_ids: FxHashSet<u32> = country
            .transfer_market
            .listings
            .iter()
            .filter(|l| {
                l.listing_type == TransferListingType::Transfer
                    && l.origin.is_genuine_sale()
                    && l.status == TransferListingStatus::Available
            })
            .map(|l| l.player_id)
            .collect();
        if listed_ids.is_empty() {
            return;
        }
        // Pass 2 (mutate): tell every listed player still rostered in this
        // country.
        for club in country.clubs.iter_mut() {
            for team in club.teams.teams.iter_mut() {
                for player in team.players.players.iter_mut() {
                    if !listed_ids.contains(&player.id) || player.is_on_loan() {
                        continue;
                    }
                    player.on_window_closed_unsold(date);
                }
            }
        }
    }

    /// The window has closed with these players still for sale. Each club
    /// is told which of its listings the market refused, and what it saw of
    /// them; the club decides, and the market carries out its half — a new
    /// price the board will stand by, or a row retired with the player.
    /// A man with a bid still in the room is not stranded yet.
    pub(crate) fn review_stranded_listings(country: &mut Country, date: NaiveDate) {
        // Pass 1 (read): the refused listings, grouped by club, and the
        // market each club sells into.
        let in_negotiation: FxHashSet<u32> = country
            .transfer_market
            .negotiations
            .values()
            .filter(|n| n.status.is_active())
            .map(|n| n.player_id)
            .collect();
        let mut stranded: FxHashMap<u32, Vec<StrandedListing>> = FxHashMap::default();
        for listing in country
            .transfer_market
            .listings
            .iter()
            .filter(|l| l.is_live_sale() && !in_negotiation.contains(&l.player_id))
        {
            stranded
                .entry(listing.club_id)
                .or_default()
                .push(StrandedListing {
                    player_id: listing.player_id,
                    exposure_days: listing.exposure_days,
                    current_ask: listing.asking_price.amount,
                    best_rejected_bid: listing.best_rejected_bid,
                });
        }
        if stranded.is_empty() {
            return;
        }
        let markets: FxHashMap<u32, StrandedMarket> = country
            .clubs
            .iter()
            .filter(|c| stranded.contains_key(&c.id))
            .map(|c| {
                let (league_reputation, club_reputation) =
                    PlayerValuationCalculator::seller_context(country, c);
                (
                    c.id,
                    StrandedMarket {
                        league_reputation,
                        club_reputation,
                    },
                )
            })
            .collect();

        // Pass 2 (mut clubs): each club decides for its own.
        let mut effects: Vec<(u32, StrandedEffect)> = Vec::new();
        for club in country.clubs.iter_mut() {
            let (Some(listings), Some(market)) = (stranded.get(&club.id), markets.get(&club.id))
            else {
                continue;
            };
            effects.extend(
                club.on_listings_stranded(listings, market, date)
                    .into_iter()
                    .map(|effect| (club.id, effect)),
            );
        }

        // Pass 3 (mut market): the market's half of each verdict.
        for (club_id, effect) in effects {
            match effect {
                StrandedEffect::Reanchor {
                    player_id,
                    anchor,
                    board_floor,
                } => {
                    for listing in country.transfer_market.listings.iter_mut().filter(|l| {
                        l.is_live_sale() && l.player_id == player_id && l.club_id == club_id
                    }) {
                        listing.asking_price.amount = anchor;
                        listing.original_asking_price.amount = anchor;
                        listing.last_decay_date = date;
                        listing.board_floor = Some(board_floor);
                    }
                }
                StrandedEffect::Retire { player_id } => {
                    for listing in country
                        .transfer_market
                        .listings
                        .iter_mut()
                        .filter(|l| l.player_id == player_id)
                    {
                        listing.status = TransferListingStatus::Cancelled;
                    }
                    ApproachPass::clear_player_interest(country, player_id);
                }
            }
        }
    }

    /// Drop club-decided listings that would push a position group on the
    /// main team below a minimum. Player-initiated listings (REQ/UNH) and
    /// free-transfer releases for under-16s bypass the cap — those must
    /// be honoured regardless of depth.
    ///
    /// Without this, the pipeline's below-average / surplus / aging /
    /// contract-expiring paths can independently flag every goalkeeper
    /// in a club whose squad-wide CA average sits above the keepers', and
    /// the result is a team with zero recognised goalkeepers.
    /// Clear the sell intent for players whose listing the depth cap
    /// rejected. Returns them to normal squad handling: renewal offers,
    /// coach evaluation and the `Lst` badge reconciliation all key off
    /// `is_transfer_listed`, and all three are dead while it is stuck on
    /// with no listing behind it.
    fn release_capped_listing_intent(country: &mut Country, capped_out: &[PendingListing]) {
        if capped_out.is_empty() {
            return;
        }
        for dropped in capped_out {
            let Some(club) = country.clubs.iter_mut().find(|c| c.id == dropped.club_id) else {
                continue;
            };
            for team in club.teams.teams.iter_mut() {
                let Some(player) = team
                    .players
                    .players
                    .iter_mut()
                    .find(|p| p.id == dropped.player_id)
                else {
                    continue;
                };
                if let Some(contract) = player.contract.as_mut() {
                    contract.is_transfer_listed = false;
                }
                // The badge is the visible half of the same intent; a
                // player the club cannot sell is not "transfer listed", and
                // a player it cannot loan is not "loan listed" — the badge
                // would silence his own playing-time complaints and hide
                // him from the next audit for a listing that never comes.
                player.statuses.remove(PlayerStatusType::Lst);
                if dropped.listing_type == TransferListingType::Loan {
                    player.statuses.remove(PlayerStatusType::Loa);
                }
                break;
            }
        }
    }

    /// Returns `(kept, capped_out)` — the listings that survive the depth
    /// cap, and the club-decided ones it refused. Callers must resolve the
    /// refused intents rather than dropping them, or the player is left
    /// flagged-for-sale with no market row.
    fn enforce_position_group_minimums(
        country: &Country,
        listings: Vec<PendingListing>,
    ) -> (Vec<PendingListing>, Vec<PendingListing>) {
        use rustc_hash::FxHashMap;

        const EXEMPT_REASONS: &[&str] = &[
            "dec_reason_player_requested",
            "dec_reason_player_unhappy",
            "dec_reason_under16_release",
        ];

        let (exempt, capped): (Vec<PendingListing>, Vec<PendingListing>) = listings
            .into_iter()
            .partition(|l| EXEMPT_REASONS.contains(&l.reason.as_str()));

        let find_main = |club_id: u32| {
            country
                .clubs
                .iter()
                .find(|c| c.id == club_id)
                .and_then(|c| c.teams.main())
        };

        let player_group = |club_id: u32, player_id: u32| {
            find_main(club_id).and_then(|t| {
                t.players
                    .players
                    .iter()
                    .find(|p| p.id == player_id)
                    .map(|p| p.position().position_group())
            })
        };

        let player_ca = |club_id: u32, player_id: u32| {
            find_main(club_id)
                .and_then(|t| t.players.players.iter().find(|p| p.id == player_id))
                .map(|p| p.player_attributes.current_ability)
                .unwrap_or(0)
        };

        let mut groups: FxHashMap<(u32, PlayerFieldPositionGroup), Vec<PendingListing>> =
            FxHashMap::default();
        let mut off_main: Vec<PendingListing> = Vec::new();
        for listing in capped {
            if let Some(group) = player_group(listing.club_id, listing.player_id) {
                groups
                    .entry((listing.club_id, group))
                    .or_default()
                    .push(listing);
            } else {
                // Not on the main roster (reserve/youth club listing):
                // selling him can't thin the main team, so the depth cap
                // doesn't apply. These used to fall out of `groups` and
                // get silently dropped, stranding non-main listings.
                off_main.push(listing);
            }
        }

        let mut result = exempt;
        result.append(&mut off_main);
        let mut capped_out: Vec<PendingListing> = Vec::new();

        for ((club_id, group), mut group_listings) in groups {
            let current_count = find_main(club_id)
                .map(|t| {
                    t.players
                        .iter()
                        .filter(|p| !p.is_on_loan())
                        .filter(|p| p.position().position_group() == group)
                        .count()
                })
                .unwrap_or(0);

            let exempt_in_group = result
                .iter()
                .filter(|l| l.club_id == club_id)
                .filter(|l| player_group(l.club_id, l.player_id) == Some(group))
                .count();

            // State-derived throttle: count players in this group that are
            // ALREADY on a transfer / loan / free-transfer list from
            // earlier passes. Each one occupies a "selling slot" until it
            // moves on, so the cap emerges naturally from squad state
            // instead of a hard-coded per-pass maximum. A club that has
            // already put two backups on the market can't list a third
            // this month; once one clears (either sells or gets delisted),
            // a new slot opens next cycle. Exempt listings (REQ / UNH)
            // aren't subject to this throttle — when the player wants out,
            // he goes regardless of how full the selling queue is. This
            // pass's own candidates are not "already listed": the board
            // audit stamps the badge the day it decides, so a candidate
            // used to count against his own slot.
            let in_this_pass: FxHashSet<u32> = result
                .iter()
                .chain(group_listings.iter())
                .map(|l| l.player_id)
                .collect();
            let already_listed_in_group = find_main(club_id)
                .map(|t| {
                    t.players
                        .iter()
                        .filter(|p| p.position().position_group() == group)
                        .filter(|p| !in_this_pass.contains(&p.id))
                        .filter(|p| {
                            p.statuses.has(PlayerStatusType::Lst)
                                || p.statuses.has(PlayerStatusType::Loa)
                                || p.statuses.has(PlayerStatusType::Frt)
                        })
                        .count()
                })
                .unwrap_or(0);

            let min_to_keep = ListingBars::min_squad(group);
            let slots_after_min = current_count.saturating_sub(min_to_keep);
            let max_can_list = slots_after_min
                .saturating_sub(exempt_in_group)
                .saturating_sub(already_listed_in_group);

            // Worst-CA players get listed first
            group_listings.sort_by_key(|l| player_ca(l.club_id, l.player_id));

            let mut kept = group_listings;
            let refused = kept.split_off(max_can_list.min(kept.len()));
            result.extend(kept);
            capped_out.extend(refused);
        }

        (result, capped_out)
    }

    pub(crate) fn analyze_squad_needs(club: &Club, current_date: NaiveDate) -> SquadAnalysis {
        if club.teams.teams.is_empty() {
            return SquadAnalysis {
                surplus_positions: vec![],
                needed_positions: vec![],
                average_age: 25.0,
                quality_level: 50,
            };
        }

        let team = &club.teams.teams[0];
        let players = &team.players.players;

        if players.is_empty() {
            return SquadAnalysis {
                surplus_positions: vec![],
                needed_positions: vec![],
                average_age: 25.0,
                quality_level: 50,
            };
        }

        let mut group_counts: FxHashMap<PlayerFieldPositionGroup, u32> = FxHashMap::default();
        let mut total_ability: u32 = 0;
        let mut total_age: u32 = 0;
        for player in players {
            let group = player.position().position_group();
            *group_counts.entry(group).or_insert(0) += 1;
            total_ability += player.player_attributes.current_ability as u32;
            total_age += player.age(current_date) as u32;
        }

        let avg_ability = (total_ability / players.len() as u32) as u8;
        let avg_age = total_age as f32 / players.len() as f32;

        let mut surplus = Vec::new();
        let mut needed = Vec::new();

        // Over-/under-stocked is the same judgement the weekly squad
        // rebalance and the buy-side squad-fit gate already make, so ask the
        // position group itself rather than keep a private, stricter copy of
        // the table. The old local numbers (GK > 2, DEF > 7) called a
        // perfectly normal three-keeper squad surplus at goalkeeper, and —
        // because `DefensiveMidfielder` counts in the Defender group —
        // flagged practically every senior squad in the world as surplus at
        // the back, which is the trigger that then lists anyone sitting a
        // point below the squad average.
        for (group, representative) in [
            (
                PlayerFieldPositionGroup::Goalkeeper,
                PlayerPositionType::Goalkeeper,
            ),
            (
                PlayerFieldPositionGroup::Defender,
                PlayerPositionType::DefenderCenter,
            ),
            (
                PlayerFieldPositionGroup::Midfielder,
                PlayerPositionType::MidfielderCenter,
            ),
            (
                PlayerFieldPositionGroup::Forward,
                PlayerPositionType::Striker,
            ),
        ] {
            let count = *group_counts.get(&group).unwrap_or(&0) as usize;
            if group.is_over_stocked(count) {
                surplus.push(representative);
            }
            if group.is_under_stocked(count) {
                needed.push(representative);
            }
        }

        SquadAnalysis {
            surplus_positions: surplus,
            needed_positions: needed,
            average_age: avg_age,
            quality_level: avg_ability,
        }
    }

    pub(crate) fn evaluate_player_listing(
        player: &Player,
        analysis: &SquadAnalysis,
        club: &Club,
        date: NaiveDate,
        current_window: Option<(NaiveDate, NaiveDate)>,
        presence: MarketPresence,
    ) -> ListingDecision {
        if Self::retains_cover(player, date) {
            return ListingDecision::Keep;
        }
        if player.held_for_campaign(date) && player.pathway_stage() != PathwayStage::LoanOut {
            return ListingDecision::Keep;
        }
        if let Some(decision) = Self::already_settled(player, presence) {
            return decision;
        }
        let flagged_for_sale = player
            .contract
            .as_ref()
            .is_some_and(|c| c.is_transfer_listed);
        let labelled_not_needed = player
            .contract
            .as_ref()
            .is_some_and(|c| matches!(c.squad_status, PlayerSquadStatus::NotNeeded));
        if let Some(decision) = Self::loan_row_verdict(
            player,
            date,
            presence,
            flagged_for_sale,
            labelled_not_needed,
        ) {
            return decision;
        }
        // Would the club entertain a loan of this man at all? Read once
        // — every loan arm below consults it, and a sale never does: a
        // club may decide to SELL its starter, and lending him out is a
        // different question with its own price.
        let parent_holds = !LoanAssetGuard::willingness_for(club, player, date).entertains();

        if let Some(decision) =
            Self::decided_elsewhere(player, club, date, flagged_for_sale, parent_holds)
        {
            return decision;
        }
        // Everything below is this pass's own reading of him. A man who
        // arrived in this window, or a signing still inside the patience his
        // club committed to, is not its to list on that reading yet.
        if player.is_transfer_protected(date, current_window) {
            return ListingDecision::Keep;
        }
        // A loan candidacy weeks old, from before he played his way back in:
        // nothing a buyer can act on goes up for a man the club holds.
        if parent_holds
            && club
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == player.id)
        {
            return ListingDecision::Keep;
        }

        let (reading, pa) = Self::listing_reading(player, analysis, club, date, parent_holds);

        if let Some(decision) = Self::unhappiness_verdict(player, club, date, parent_holds) {
            return decision;
        }

        // The board took him off a listing nobody answered because it plays
        // him. That stands for as long as it does.
        if club.transfer_plan.keeps_in_the_side(player, date) {
            return ListingDecision::Keep;
        }

        if let Some(decision) =
            Self::club_decision_verdict(player, club, date, labelled_not_needed, reading)
        {
            return decision;
        }

        // Squad members the club wouldn't move on pure maths. Runs after
        // explicit decisions (NotNeeded / club-listed / REQ / UNH) so those
        // still dictate, but before numeric triggers so a club captain with
        // a few rating points below the squad mean isn't auto-sold.
        if Self::is_squad_protected(player, club, date) {
            return ListingDecision::Keep;
        }

        if let Some(decision) = Self::below_club_level(player, club, date, reading) {
            return decision;
        }

        if let Some(decision) = Self::contract_runout_verdict(player, date, reading, pa) {
            return decision;
        }

        if let Some(decision) =
            Self::numeric_listing_triggers(player, analysis, club, date, reading)
        {
            return decision;
        }

        ListingDecision::Keep
    }

    /// The listing read: age and observable ceilings against the squad, the
    /// club's tier, and what it can afford. Returns the reading plus the
    /// observable ceiling the contract-runout gate also needs.
    fn listing_reading(
        player: &Player,
        analysis: &SquadAnalysis,
        club: &Club,
        date: NaiveDate,
        parent_holds: bool,
    ) -> (ListingReading, u8) {
        let age = player.age(date);
        let ca = player.player_attributes.current_ability;
        // Clubs can't see biological PA — listing decisions read the
        // observable ceiling (visible ability + age/mentals projection).
        let pa = PotentialEstimator::observable_ceiling(player, date);
        let rep_level = club
            .first_team()
            .map(|t| t.reputation.level())
            .unwrap_or(ReputationLevel::Amateur);
        let reading = ListingReading {
            age,
            ca_i: ca as i16,
            avg: analysis.quality_level as i16,
            is_promising_youth: age <= 23 && pa > ca + 10,
            rep_level,
            parent_holds,
            affordability: Self::affordability_input(club, player),
        };
        (reading, pa)
    }

    /// Wage headroom against the board's budget, and the player's own salary:
    /// the evidence the contract-stalemate trigger reads.
    fn affordability_input(club: &Club, player: &Player) -> AffordabilityInput {
        AffordabilityInput {
            wage_budget_headroom: club
                .board
                .season_targets
                .as_ref()
                .map(|t| t.wage_budget as u32)
                .map(|budget| {
                    let total_wages: u32 = club.teams.iter().map(|t| t.get_annual_salary()).sum();
                    budget.saturating_sub(total_wages)
                }),
            current_salary: player.contract.as_ref().map(|c| c.salary).unwrap_or(0),
        }
    }

    /// Decide between Transfer and Loan based on player profile and club context.
    fn decide_listing_type(
        player: &Player,
        rep_level: &ReputationLevel,
        avg: i16,
        date: NaiveDate,
        parent_holds: bool,
        base_reason: String,
    ) -> ListingDecision {
        let age = player.age(date);
        let ca = player.player_attributes.current_ability;
        // Observable ceiling, not hidden PA — same rule as the listing
        // evaluation above.
        let pa = PotentialEstimator::observable_ceiling(player, date);

        // Under 16: free transfer
        if age < 16 {
            return ListingDecision::FreeTransfer;
        }

        // Young with development potential → loan for match practice.
        // Never the club's own first choice in that shirt: `parent_holds`
        // is the standing read, and a starter needs no match practice
        // elsewhere. Every loan arm below answers to it — the transfer
        // arms do not, because a sale is a decision the club is entitled
        // to make about anybody.
        if age <= 23 && pa > ca + 10 && !parent_holds {
            return ListingDecision::Loan {
                reason: "dec_reason_young_needs_practice".to_string(),
                purpose: LoanOutReason::NeedsGameTime,
            };
        }

        // At wealthy club, young enough and decent quality → loan to preserve asset
        if age <= 25
            && !parent_holds
            && matches!(
                rep_level,
                ReputationLevel::Elite | ReputationLevel::Continental
            )
            && (ca as i16) >= avg - 20
        {
            return ListingDecision::Loan {
                reason: "dec_reason_blocked_top_club".to_string(),
                purpose: LoanOutReason::BlockedByDepth,
            };
        }

        // Aging AND peaked → transfer. "Aging" scales with position group
        // so a 30-year-old GK isn't treated the same as a 30-year-old
        // winger. Requires both conditions — the previous OR labelled any
        // 27-year-old who'd reached his potential as "peaked or declining",
        // which is simply a mature player, not a selling point.
        let peaked_age = ListingBars::aging(player.position().position_group()).saturating_sub(2);
        if age >= peaked_age && pa <= ca {
            return ListingDecision::Transfer {
                reason: "dec_reason_peaked_declining".to_string(),
            };
        }

        // Mid-career at wealthy club → loan to preserve value
        if age <= 27
            && !parent_holds
            && matches!(
                rep_level,
                ReputationLevel::Elite | ReputationLevel::Continental
            )
        {
            return ListingDecision::Loan {
                reason: "dec_reason_loan_playing_time".to_string(),
                purpose: LoanOutReason::LackOfPlayingTime,
            };
        }

        // Default: transfer
        ListingDecision::Transfer {
            reason: base_reason,
        }
    }

    /// Is this a player the club would keep on non-numeric grounds?
    ///
    /// Real-world squad management keeps players whose value isn't
    /// captured by a CA/PA spreadsheet: formal squad-core designation,
    /// dressing-room leadership, and long-serving pros still contributing
    /// on the pitch. Player-initiated departures (REQ/UNH) and explicit
    /// club decisions (NotNeeded, club-listed) are evaluated earlier and
    /// bypass this — the club can still sell, the player can still ask
    /// out, but routine below-average/surplus/aging sweeps don't touch
    /// this tier.
    /// Official appearances at or below which a fit player has been frozen
    /// out rather than merely rotated.
    /// Ability band over which the club's belief in a player swings from
    /// "he will never make it here" to "he certainly will". Parity with the
    /// level the first team already plays at reads as an even bet.
    const CONVICTION_SPAN: f32 = 20.0;
    /// Contract months over which the runout pressure ramps. Two years is
    /// where a selling club still has leverage; inside it every month of
    /// waiting costs fee.
    const RUNOUT_HORIZON_MONTHS: f32 = 24.0;
    /// Pressure at which the club stops waiting and puts him up for sale.
    const RUNOUT_SELL_PRESSURE: f32 = 0.45;
    const FROZEN_OUT_APPEARANCE_BAR: u16 = 3;
    /// Share of the club's official matches (per cent) below which a
    /// player the club has outgrown counts as no longer being picked —
    /// the rotation bar the label's own honesty cap reads. Only ever
    /// consulted together with the club-level test, in
    /// [`Self::outgrown_and_barely_playing`].
    const STANDING_SHARE_PCT: u32 = 15;

    /// Whether a protection resting on STANDING rather than numbers — long
    /// service, dressing-room authority, a veteran keeper's mentoring role
    /// — is still earned.
    ///
    /// Each of those is a real reason clubs keep players a spreadsheet
    /// would move on, but every one of them assumes the player is still
    /// part of the team. Applied unconditionally they were permanent: a
    /// six-year servant or a 30-year-old keeper stayed protected through
    /// season after season of not playing, which blocked the routine
    /// sweeps while the renewal and release paths were closed to him too.
    /// Once a season has produced a readable sample and a fit player still
    /// has essentially no minutes, the club is paying for someone it does
    /// not use, and the sweeps should be free to move him on. Injury and
    /// suspension are excused — being unavailable is not being unwanted.
    fn standing_protection_still_earned(player: &Player, club: &Club, date: NaiveDate) -> bool {
        let sample = SquadEvidenceContext::current_season_sample(date, club);
        if sample.is_early_season() {
            return true;
        }
        if player.player_attributes.is_injured
            || player.player_attributes.is_banned
            || player.player_attributes.is_in_recovery()
        {
            return true;
        }
        let appearances = player.statistics.played
            + player.statistics.played_subs
            + player.cup_statistics.played
            + player.cup_statistics.played_subs;
        appearances > Self::FROZEN_OUT_APPEARANCE_BAR
    }

    /// A player the club has outgrown who is also barely being picked.
    ///
    /// Long service, dressing-room authority and a veteran keeper's
    /// mentoring role are real reasons to keep a man a spreadsheet would
    /// move on — but they are reasons to keep a SQUAD player, not one the
    /// club has outgrown and stopped selecting. This pairs the two tests
    /// so the shields lapse for exactly that man.
    ///
    /// The share test is deliberately confined to this pair. Applied on
    /// its own inside [`Self::standing_protection_still_earned`] it was
    /// measured over a season, twice, and rejected: it stripped
    /// protection from ordinary fringe players at every club in the world
    /// and took transfer listings up 38 % and standing unhappiness up
    /// 72 %, which is a different change from the one this fixes.
    fn outgrown_and_barely_playing(player: &Player, club: &Club, date: NaiveDate) -> bool {
        let Some(level) = Self::club_level(club) else {
            return false;
        };
        let group = player.position().position_group();
        if !level.is_below_rotation_band(player.player_attributes.current_ability, group) {
            return false;
        }
        let sample = SquadEvidenceContext::current_season_sample(date, club);
        if sample.is_early_season() {
            return false;
        }
        if player.player_attributes.is_injured
            || player.player_attributes.is_banned
            || player.player_attributes.is_in_recovery()
        {
            return false;
        }
        let appearances = player.statistics.played
            + player.statistics.played_subs
            + player.cup_statistics.played
            + player.cup_statistics.played_subs;
        u32::from(appearances) * 100
            < u32::from(sample.club_matches_proxy()) * Self::STANDING_SHARE_PCT
    }

    /// The club's belief that this player will make its OWN first team,
    /// 0..1, from what the staff can see: the ceiling they credit him with
    /// against the level the first team already plays at.
    ///
    /// Age is deliberately not a term of its own —
    /// [`PotentialEstimator::observable_ceiling`] already projects it, and
    /// reading it twice made every teenager a future starter.
    fn first_team_conviction(observable_ceiling: u8, squad_level: i16) -> f32 {
        ((observable_ceiling as i16 - squad_level) as f32 / Self::CONVICTION_SPAN + 0.5)
            .clamp(0.0, 1.0)
    }

    /// A deal running down on a player the club does not see making its
    /// first team.
    ///
    /// The expiry guard refuses to list on proximity alone, and for a
    /// first-teamer that is right: a short contract on a man you want is a
    /// renewal, not a sale. It is wrong for the other one — nobody intends
    /// to renew him, so nobody ever offers, so no rejection history exists
    /// for the stalemate path to read, and he runs to zero and leaves for
    /// nothing. That is the one outcome a selling club can never bank.
    ///
    /// Pressure is the product of two continuous facts: how little the club
    /// believes in him, and how little of his deal is left. A player it
    /// believes in generates none of it at any contract length, so the
    /// guard the protected players rely on is untouched.
    fn contract_runout_verdict(
        player: &Player,
        date: NaiveDate,
        reading: ListingReading,
        observable_ceiling: u8,
    ) -> Option<ListingDecision> {
        let expiration = player.contract.as_ref().map(|c| c.expiration)?;
        let months_left = ((expiration - date).num_days() as f32 / 30.0).max(0.0);
        let decay = (1.0 - months_left / Self::RUNOUT_HORIZON_MONTHS).clamp(0.0, 1.0);
        let conviction = Self::first_team_conviction(observable_ceiling, reading.avg);
        if (1.0 - conviction) * decay < Self::RUNOUT_SELL_PRESSURE {
            return None;
        }
        Some(ListingDecision::Transfer {
            reason: "dec_reason_contract_expiring".to_string(),
        })
    }

    fn is_squad_protected(player: &Player, club: &Club, date: NaiveDate) -> bool {
        // Central squad-asset policy: a core / first-team-useful player —
        // formally designated OR inferred from CA rank, squad-relative
        // reputation, and prior-season minutes even while his monthly squad
        // status is still `NotYetSet` — is kept by the routine numeric
        // sweeps. Explicit player-driven departures (REQ / UNH) and club
        // decisions (NotNeeded, club-listed) are evaluated BEFORE this in
        // `evaluate_player_listing`, so they still override and the club can
        // always sell when it (or the player) actually wants to.
        if SquadAssetProtection::classify(player, club, date).is_first_team_protected() {
            return true;
        }

        // Club has formally labelled the player as core to the project.
        if let Some(ref c) = player.contract
            && matches!(
                c.squad_status,
                PlayerSquadStatus::KeyPlayer
                    | PlayerSquadStatus::FirstTeamRegular
                    | PlayerSquadStatus::HotProspectForTheFuture
            )
        {
            return true;
        }

        // Highest-CA player in his position group on the main team — i.e.
        // the de facto starter. squad_status is updated monthly, so at
        // simulation start (or before the first-of-month tick on a fresh
        // save) every player still has `NotYetSet` and can't be protected
        // via the formal-designation branch above. Without this fallback,
        // the starting goalkeeper at every club was fair game for the
        // numeric listing paths on day one.
        if let Some(main_team) = club.first_team() {
            let group = player.position().position_group();
            let player_ca = player.player_attributes.current_ability;
            let group_top_ca = main_team
                .players
                .iter()
                .filter(|p| p.position().position_group() == group)
                .filter(|p| !p.is_on_loan())
                .map(|p| p.player_attributes.current_ability)
                .max()
                .unwrap_or(0);
            if player_ca == group_top_ca && group_top_ca > 0 {
                return true;
            }
        }

        let age = player.age(date);

        // Dressing-room leader — strong leadership attribute + seasoned.
        // Skills are on the 1-20 scale; >=15 is genuine locker-room
        // authority, not just any veteran.
        let standing_earned = Self::standing_protection_still_earned(player, club, date)
            && !Self::outgrown_and_barely_playing(player, club, date);

        if age >= 26 && player.skills.mental.leadership >= 15.0 && standing_earned {
            return true;
        }

        // Long-serving pro still delivering: tenure AND last-season form.
        let tenure_years = player
            .contract
            .as_ref()
            .and_then(|c| c.started)
            .map(|start| (date - start).num_days() / 365)
            .unwrap_or(0);

        // Sample-size-regressed: "still delivering" is a season-long
        // judgement; a 5-app farewell season at raw 7.0 shouldn't earn
        // long-tenure protection that a regressed 6.7 wouldn't.
        let pos = player.position().position_group();
        let last_rating = player
            .statistics_history
            .items
            .last()
            .map(|h| h.statistics.average_rating_realistic(pos))
            .unwrap_or(0.0);

        // …and still part of the team: a rating from a handful of games
        // is not "still delivering", it is a farewell season being read
        // as a form line.
        if tenure_years >= 4 && last_rating >= 6.9 && standing_earned {
            return true;
        }

        // Club stalwart — 6+ years regardless of recent form. Deep-backup
        // roles naturally produce thin playing records (and thus no form
        // data or low ratings from few appearances); the tenure+form
        // branch above punishes them unfairly. Six-year loyalty earned
        // patience from the dressing room and, typically, the boardroom.
        if tenure_years >= 6 && standing_earned {
            return true;
        }

        // Experienced goalkeeper — keepers have the longest careers of
        // any position and #2/#3 veterans are kept on specifically to
        // mentor the starter, cover injuries, and anchor the dressing
        // room. Pure CA-vs-squad-average maths lists them every season;
        // real clubs do the opposite. Antonio Chimenti spent eight years
        // as Juventus backup without being listed. Equivalent carve-outs
        // for outfield positions aren't warranted — those roles turn
        // over much faster.
        //
        // Bounded by the same standing test as the branches above, and by
        // the asset classifier's own veteran-keeper rescue, which already
        // checks that he fits inside the club's normal keeper complement
        // and has made peace with deputising. Unconditional, this shield
        // protected the fourth keeper of a glut as firmly as Juventus's
        // long-serving number two.
        let group = player.position().position_group();
        group == PlayerFieldPositionGroup::Goalkeeper && age >= 30 && standing_earned
    }

    /// What this club expects of a starter, read off its main team's
    /// reputation — the same anchor the recruitment brief shops against.
    fn club_level(club: &Club) -> Option<ClubLevelAnchor> {
        club.first_team()
            .map(|team| ClubLevelAnchor::for_reputation(team.reputation.overall_score()))
    }

    /// True when somebody in this group on the main team clears the club's
    /// key-player floor — the club has a starter at its own level, so a
    /// squad-mate far below it is depth it can cycle out, not the best it
    /// has.
    fn group_has_starter_at_level(
        club: &Club,
        group: PlayerFieldPositionGroup,
        level: &ClubLevelAnchor,
    ) -> bool {
        club.first_team().is_some_and(|team| {
            team.players
                .iter()
                .filter(|p| !p.is_on_loan())
                .filter(|p| p.position().position_group() == group)
                .any(|p| level.meets_key_level(p.player_attributes.current_ability, group))
        })
    }

    /// Returns true if the player's position group already has enough players.
    fn position_group_has_depth(club: &Club, player: &Player, _date: NaiveDate) -> bool {
        let team = match club.first_team() {
            Some(t) => t,
            None => return false,
        };

        let group = player.position().position_group();
        let group_count = team
            .players
            .iter()
            .filter(|p| p.position().position_group() == group)
            .count();

        let min_to_keep = match group {
            PlayerFieldPositionGroup::Goalkeeper => 2,
            PlayerFieldPositionGroup::Defender => 4,
            PlayerFieldPositionGroup::Midfielder => 4,
            PlayerFieldPositionGroup::Forward => 2,
        };

        group_count > min_to_keep
    }

    /// The main roster's own numeric evaluation — the one pass allowed to
    /// decide, on the club's behalf, that a player it never flagged is for
    /// sale, on loan, or released.
    fn main_squad_listings(
        country: &Country,
        scope: &ClubListingScope<'_>,
        main_team: &Team,
        squad_analysis: &SquadAnalysis,
        current_window: Option<(NaiveDate, NaiveDate)>,
        listings_to_add: &mut Vec<PendingListing>,
        listings_to_upgrade: &mut Vec<(u32, CurrencyValue)>,
    ) {
        let club = scope.club;
        let date = scope.date;
        let price_level = scope.price_level;
        let decided_by = &scope.decided_by;

        for player in &main_team.players.players {
            let presence = MarketPresence::of(&country.transfer_market, player.id);
            match ListingPass::evaluate_player_listing(
                player,
                squad_analysis,
                club,
                date,
                current_window,
                presence,
            ) {
                ListingDecision::Keep => {}
                ListingDecision::UpgradeLoanToTransfer => {
                    let asking_price = AskingPrice::calculate_asking_price(
                        player,
                        country,
                        club,
                        date,
                        price_level,
                    );
                    listings_to_upgrade.push((player.id, asking_price));
                }
                ListingDecision::FreeTransfer => {
                    let free_price = CurrencyValue {
                        amount: 0.0,
                        currency: Currency::Usd,
                    };
                    listings_to_add.push(PendingListing {
                        player_id: player.id,
                        club_id: club.id,
                        team_id: main_team.id,
                        asking_price: free_price,
                        listing_type: TransferListingType::EndOfContract,
                        reason: "dec_reason_under16_release".to_string(),
                        decided_by: decided_by.clone(),
                        loan_purpose: None,
                    });
                }
                ListingDecision::Transfer { reason } => {
                    let asking_price = AskingPrice::calculate_asking_price(
                        player,
                        country,
                        club,
                        date,
                        price_level,
                    );
                    listings_to_add.push(PendingListing {
                        player_id: player.id,
                        club_id: club.id,
                        team_id: main_team.id,
                        asking_price,
                        listing_type: TransferListingType::Transfer,
                        reason,
                        decided_by: decided_by.clone(),
                        loan_purpose: None,
                    });
                }
                ListingDecision::Loan { reason, purpose } => {
                    listings_to_add.push(PendingListing {
                        player_id: player.id,
                        club_id: club.id,
                        team_id: main_team.id,
                        asking_price: CurrencyValue {
                            amount: 0.0,
                            currency: Currency::Usd,
                        },
                        listing_type: TransferListingType::Loan,
                        reason,
                        decided_by: decided_by.clone(),
                        loan_purpose: Some(purpose),
                    });
                }
            }
        }
    }

    /// Explicit club listings outside the main squad. The numeric evaluation
    /// deliberately reads only the main roster — its triggers measure players
    /// against main-squad analysis and must not auto-list reserve or youth
    /// players — but a badge another system stamped, and a formal request a
    /// senior reserve made, must still become a market row, or the player is
    /// stranded flagged-but-invisible to every buyer.
    fn reserve_squad_listings(
        country: &Country,
        scope: &ClubListingScope<'_>,
        listings_to_add: &mut Vec<PendingListing>,
        listings_to_upgrade: &mut Vec<(u32, CurrencyValue)>,
    ) {
        for team in scope.club.teams.teams.iter().skip(1) {
            for player in &team.players.players {
                if player.is_on_loan() || Self::retains_cover(player, scope.date) {
                    continue;
                }
                if player.statuses.has(PlayerStatusType::Loa)
                    && player.contract.is_some()
                    && (!Self::requests_football(player)
                        || MarketPresence::of(&country.transfer_market, player.id)
                            .loan_listed_since
                            .is_some())
                {
                    Self::reserve_loan_listing(
                        country,
                        scope,
                        team,
                        player,
                        listings_to_add,
                        listings_to_upgrade,
                    );
                    continue;
                }
                if Self::reserve_requested_listing(country, scope, team, player, listings_to_add) {
                    continue;
                }
                Self::reserve_flagged_listing(country, scope, team, player, listings_to_add);
            }
        }
    }

    fn reserve_loan_listing(
        country: &Country,
        scope: &ClubListingScope<'_>,
        team: &Team,
        player: &Player,
        listings_to_add: &mut Vec<PendingListing>,
        listings_to_upgrade: &mut Vec<(u32, CurrencyValue)>,
    ) {
        let club = scope.club;
        let date = scope.date;
        match country.transfer_market.get_listing_by_player(player.id) {
            None if !LoanAssetGuard::willingness_for(club, player, date).entertains() => {}
            None => {
                listings_to_add.push(PendingListing {
                    player_id: player.id,
                    club_id: club.id,
                    team_id: team.id,
                    asking_price: CurrencyValue {
                        amount: 0.0,
                        currency: Currency::Usd,
                    },
                    listing_type: TransferListingType::Loan,
                    reason: "dec_reason_club_listed".to_string(),
                    decided_by: scope.decided_by.clone(),
                    loan_purpose: Some(
                        player
                            .loan_purpose()
                            .unwrap_or(LoanOutReason::LackOfPlayingTime),
                    ),
                });
            }
            Some(existing) => {
                let flagged_for_sale = player
                    .contract
                    .as_ref()
                    .map(|contract| contract.is_transfer_listed)
                    .unwrap_or(false);
                if existing.listing_type == TransferListingType::Loan
                    && (Self::requests_football(player)
                        || flagged_for_sale
                            && (date - existing.listed_date).num_days() >= LOAN_UNSOLD_UPGRADE_DAYS)
                {
                    let asking_price = AskingPrice::calculate_asking_price(
                        player,
                        country,
                        club,
                        date,
                        scope.price_level,
                    );
                    listings_to_upgrade.push((player.id, asking_price));
                }
            }
        }
    }

    fn requests_football(p: &Player) -> bool {
        p.statuses.has(PlayerStatusType::Req)
            && p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball)
            && p.contract
                .as_ref()
                .is_some_and(|c| c.contract_type != ContractType::Youth)
    }

    fn retains_cover(p: &Player, date: NaiveDate) -> bool {
        Self::requests_football(p)
            && (p.move_is_agreed()
                || p.pending_pre_contract().is_some()
                || p.mind.career.history.home.cover
                    && p.mind
                        .career
                        .history
                        .answer
                        .is_some_and(|(_, _, review)| review > date))
    }

    fn reserve_requested_listing(
        country: &Country,
        scope: &ClubListingScope<'_>,
        team: &Team,
        player: &Player,
        listings_to_add: &mut Vec<PendingListing>,
    ) -> bool {
        if !team.team_type.is_senior_reserve() && !Self::requests_football(player) {
            return false;
        }
        let is_youth_contract = player
            .contract
            .as_ref()
            .map(|contract| contract.contract_type == ContractType::Youth)
            .unwrap_or(false);
        if is_youth_contract || player.contract.is_none() {
            return false;
        }
        let requested = player.statuses.has(PlayerStatusType::Req);
        let asking = player.is_asking_to_leave(scope.date);
        let already_on_market = MarketPresence::of(&country.transfer_market, player.id).for_sale
            || player.statuses.has(PlayerStatusType::Frt);
        if !asking || already_on_market {
            return false;
        }

        let asking_price = AskingPrice::calculate_asking_price(
            player,
            country,
            scope.club,
            scope.date,
            scope.price_level,
        );
        listings_to_add.push(PendingListing {
            player_id: player.id,
            club_id: scope.club.id,
            team_id: team.id,
            asking_price,
            listing_type: TransferListingType::Transfer,
            reason: if requested {
                "dec_reason_player_requested".to_string()
            } else {
                "dec_reason_player_unhappy".to_string()
            },
            decided_by: scope.decided_by.clone(),
            loan_purpose: None,
        });
        true
    }

    fn reserve_flagged_listing(
        country: &Country,
        scope: &ClubListingScope<'_>,
        team: &Team,
        player: &Player,
        listings_to_add: &mut Vec<PendingListing>,
    ) {
        let flagged = player
            .contract
            .as_ref()
            .map(|contract| contract.is_transfer_listed)
            .unwrap_or(false);
        if !flagged {
            return;
        }
        if MarketPresence::of(&country.transfer_market, player.id).for_sale
            || player.statuses.has(PlayerStatusType::Loa)
            || player.statuses.has(PlayerStatusType::Frt)
        {
            return;
        }
        let asking_price = AskingPrice::calculate_asking_price(
            player,
            country,
            scope.club,
            scope.date,
            scope.price_level,
        );
        listings_to_add.push(PendingListing {
            player_id: player.id,
            club_id: scope.club.id,
            team_id: team.id,
            asking_price,
            listing_type: TransferListingType::Transfer,
            reason: "dec_reason_club_listed".to_string(),
            decided_by: scope.decided_by.clone(),
            loan_purpose: None,
        });
    }

    /// Put the collected decisions on the market: a row, a badge, the
    /// decision-history line the flag-setter did not already write, and — for
    /// a club-decided sale nobody asked for — the conversation it deserves.
    fn apply_listings(
        country: &mut Country,
        date: NaiveDate,
        summary: &mut TransferActivitySummary,
        listings_to_add: Vec<PendingListing>,
    ) {
        // Apply listings
        for listing_data in listings_to_add {
            let status_type = match listing_data.listing_type {
                TransferListingType::Loan => PlayerStatusType::Loa,
                TransferListingType::EndOfContract => PlayerStatusType::Frt,
                _ => PlayerStatusType::Lst,
            };

            let movement = match listing_data.listing_type {
                TransferListingType::Loan => "dec_loan_listed",
                TransferListingType::EndOfContract => "dec_free_transfer_listed",
                _ => "dec_transfer_listed",
            };

            // Captured before `listing_data.listing_type` is moved into the
            // listing below — an end-of-contract listing is the under-16
            // free release and is the only producer of this listing type.
            let is_under16_release = matches!(
                listing_data.listing_type,
                TransferListingType::EndOfContract
            );

            // Mirror it onto the team's own list, which is what the web
            // team-transfers page reads. One producer writes both, so a
            // listed player can never show on one surface and not the
            // other.
            let mirrored =
                TransferItem::new(listing_data.player_id, listing_data.asking_price.clone());
            let player_initiated = listing_data.reason == "dec_reason_player_requested"
                || listing_data.reason == "dec_reason_player_unhappy";
            let mut listing = TransferListing::new(
                listing_data.player_id,
                listing_data.club_id,
                listing_data.team_id,
                listing_data.asking_price,
                date,
                listing_data.listing_type,
            );
            if player_initiated && listing.listing_type == TransferListingType::Transfer {
                listing.origin = TransferListingOrigin::PlayerAsked;
            }

            country.transfer_market.add_listing(listing);
            summary.total_listings += 1;
            if status_type == PlayerStatusType::Lst
                && let Some(club) = country.club_mut(listing_data.club_id)
            {
                Self::end_loan_search(club, listing_data.player_id);
            }

            // The loan row and the pathway stage are the same decision,
            // so the one producer writes both and the purpose survives to
            // the borrower.
            if let Some(purpose) = listing_data.loan_purpose
                && let Some(club) = country
                    .clubs
                    .iter_mut()
                    .find(|c| c.id == listing_data.club_id)
            {
                let id = listing_data.player_id;
                // Publication acknowledges the coach's decision. A badge can
                // also arrive without any prior decision from the pathway.
                if !club
                    .transfer_plan
                    .loan_out_candidates
                    .iter()
                    .any(|c| c.player_id == id && c.from_pathway)
                {
                    club.on_pathway_loan_staged(id, purpose, date);
                }
                LoanPipeline::list_loan_out_candidate(country, listing_data.club_id, id, date);
            }

            for club in &mut country.clubs {
                for team in &mut club.teams.teams {
                    if team.id == listing_data.team_id {
                        team.transfer_list.add(mirrored.clone());
                    }
                    if let Some(player) = team
                        .players
                        .players
                        .iter_mut()
                        .find(|p| p.id == listing_data.player_id)
                    {
                        if !player.statuses.has(status_type) {
                            player.statuses.add(date, status_type);
                        }
                        // An end-of-contract listing is the under-16 free
                        // release. Record the explicit origin so when the
                        // deal lapses the free-agent sweep labels the
                        // departure as an under-16 release rather than
                        // falling back to a generic mutual agreement.
                        if is_under16_release {
                            player.set_release_reason(FreeAgentReleaseReason::Under16Release);
                        }
                        // `dec_reason_club_listed` materializes a flag another
                        // system set (`contract.is_transfer_listed`) — that
                        // system already wrote the decision-history entry with
                        // the real reason (surplus trim, salary fallback) when
                        // it flagged the player. Adding a second, vaguer entry
                        // here duplicated the decision on the player page; the
                        // flag-setter owns the history.
                        if listing_data.reason != "dec_reason_club_listed" {
                            player.decision_history.add(
                                date,
                                movement.to_string(),
                                listing_data.reason.clone(),
                                listing_data.decided_by.clone(),
                            );
                        }
                        // A CLUB-decision transfer listing for a player who
                        // never asked out is the "you're not in my plans"
                        // conversation — say it to his face instead of
                        // letting him find out from the transfer page.
                        // Player-initiated listings (his own request, his
                        // own hardened unhappiness) need no telling.
                        if status_type == PlayerStatusType::Lst
                            && !player_initiated
                            && !is_under16_release
                        {
                            let magnitude = HappinessConfig::default().catalog.told_not_in_plans;
                            player.happiness.add_event_with_cooldown(
                                HappinessEventType::ToldNotInPlans,
                                magnitude,
                                180,
                            );
                        }
                    }
                }
            }
        }
    }

    /// Upgrade stale loan listings to permanent listings. In-place: same row,
    /// same `listed_date` — only the type, origin and asking price change, so
    /// the listing's age keeps the time already served on the loan list.
    fn end_loan_search(club: &mut Club, player_id: u32) {
        let plan = &mut club.transfer_plan;
        plan.loan_out_candidates
            .retain(|c| c.player_id != player_id);
        plan.placement_searches.remove(&player_id);
        plan.loan_broadcasts.remove(&player_id);
        if let Some(p) = club
            .teams
            .teams
            .iter_mut()
            .find_map(|t| t.players.find_mut(player_id))
        {
            p.statuses.remove(PlayerStatusType::Loa);
            p.mind.career.history.pending_window = None;
        }
    }

    fn upgrade_stale_loan_listings(
        country: &mut Country,
        date: NaiveDate,
        summary: &mut TransferActivitySummary,
        listings_to_upgrade: Vec<(u32, CurrencyValue)>,
    ) {
        // Upgrade stale loan listings to permanent listings (see the
        // collection above). In-place: same row, same `listed_date` — only
        // the type, origin and asking price change, so the listing's age
        // keeps the time already served on the loan list.
        for (player_id, asking_price) in listings_to_upgrade {
            let Some(listing) = country.transfer_market.listings.iter_mut().find(|l| {
                l.player_id == player_id
                    && l.listing_type == TransferListingType::Loan
                    && l.status == TransferListingStatus::Available
            }) else {
                continue;
            };
            let player_asked = country
                .clubs
                .iter()
                .flat_map(|c| &c.teams.teams)
                .flat_map(|t| &t.players.players)
                .find(|p| p.id == player_id)
                .is_some_and(|p| {
                    p.is_asking_to_leave(date)
                        && !p.contract.as_ref().is_some_and(|c| {
                            c.is_transfer_listed
                                || matches!(c.squad_status, PlayerSquadStatus::NotNeeded)
                        })
                });
            listing.listing_type = TransferListingType::Transfer;
            listing.origin = if player_asked {
                TransferListingOrigin::PlayerAsked
            } else {
                TransferListingOrigin::SellerListed
            };
            listing.asking_price = asking_price.clone();
            listing.original_asking_price = asking_price;
            summary.total_listings += 1;
            for club in &mut country.clubs {
                let club_id = club.id;
                let mut converted = false;
                for team in &mut club.teams.teams {
                    if let Some(player) =
                        team.players.players.iter_mut().find(|p| p.id == player_id)
                    {
                        if !player.statuses.has(PlayerStatusType::Lst) {
                            player.statuses.add(date, PlayerStatusType::Lst);
                        }
                        // No decision-history entry: the flag-setter (surplus
                        // trim / salary fallback) already recorded the listing
                        // decision when it stamped `is_transfer_listed`.
                        //
                        // The pathway does move: half a year on the loan
                        // market with no borrower, converted to a sale, is
                        // the club finished with him.
                        player.on_pathway_advanced(
                            club_id,
                            PathwayStage::MoveOn,
                            PlayerPlan::SHORT_REVIEW_DAYS,
                            date,
                        );
                        converted = true;
                    }
                }
                if converted {
                    Self::end_loan_search(club, player_id);
                }
            }
        }
    }

    /// An incoming loan or an existing listing settles the market decision.
    fn already_settled(player: &Player, presence: MarketPresence) -> Option<ListingDecision> {
        // Loan players belong to another club — cannot be listed by the loan club
        if player.is_on_loan() {
            return Some(ListingDecision::Keep);
        }

        // Already on the market — read the market rows, not the badges.
        // `Lst` / `Loa` are claims about the market and this pass is what
        // makes them true: the board audit stamps the badge the day it
        // decides. Treating the badge as proof of a row stranded every
        // board-listed main-squad player — badge, no row, nothing for a
        // buyer, the seller push or the board's stranded review to read — while
        // the reconcile stripped the badge again and the renewal manager
        // saw a clean player. A free-transfer release is a decision
        // already made.
        if presence.for_sale || player.statuses.has(PlayerStatusType::Frt) {
            return Some(ListingDecision::Keep);
        }

        None
    }

    /// He is on the loan market already: the row upgrades in place, or the
    /// loan market keeps him.
    fn loan_row_verdict(
        player: &Player,
        date: NaiveDate,
        presence: MarketPresence,
        flagged_for_sale: bool,
        labelled_not_needed: bool,
    ) -> Option<ListingDecision> {
        if let Some(loan_listed_since) = presence.loan_listed_since {
            // On the loan market. The row upgrades in place to a permanent
            // listing — the reserve branch's rule, on the same clock —
            // when the player himself wants out, or when the club has also
            // decided to sell and half a year has found no borrower.
            // Otherwise the loan market keeps him.
            let player_wants_out = player.is_asking_to_leave(date);
            let club_wants_sale = flagged_for_sale
                || player.statuses.has(PlayerStatusType::Lst)
                || labelled_not_needed;
            let unsold_for_months =
                (date - loan_listed_since).num_days() >= LOAN_UNSOLD_UPGRADE_DAYS;
            if player_wants_out || (club_wants_sale && unsold_for_months) {
                return Some(ListingDecision::UpgradeLoanToTransfer);
            }
            return Some(ListingDecision::Keep);
        }

        None
    }

    /// What has already been decided about him goes on the market as it
    /// stands: his own request, a grievance that has hardened, a loan his
    /// club still means, and a listing his club made. The checks after this
    /// guard the pass's own reading of him and are no second say on any of
    /// these. A just-appointed head coach still reviews the old regime's
    /// listings before they go up.
    fn decided_elsewhere(
        player: &Player,
        club: &Club,
        date: NaiveDate,
        flagged_for_sale: bool,
        parent_holds: bool,
    ) -> Option<ListingDecision> {
        // His own exit outranks the club's: the request is listed under his
        // reason and exempted from the position-group minimums.
        if player.statuses.has(PlayerStatusType::Req) {
            return Some(ListingDecision::Transfer {
                reason: "dec_reason_player_requested".to_string(),
            });
        }
        // A grievance the club has had a full half-season to fix — the same
        // threshold that gates his own request.
        if player
            .statuses
            .held_for_days(PlayerStatusType::Unh, date)
            .is_some_and(|days| days >= UNHAPPY_LISTING_MIN_DAYS)
        {
            return Some(ListingDecision::Transfer {
                reason: "dec_reason_player_unhappy".to_string(),
            });
        }
        if !parent_holds && let Some(loan) = Self::loan_candidacy_verdict(player, club) {
            return Some(loan);
        }
        let reviewing = club
            .transfer_plan
            .manager_review_until
            .is_some_and(|until| date < until);
        // The contract flag or the badge another club decision stamped.
        // `dec_reason_club_listed` writes no history: the decider already did.
        if !reviewing && (flagged_for_sale || player.statuses.has(PlayerStatusType::Lst)) {
            return Some(ListingDecision::Transfer {
                reason: "dec_reason_club_listed".to_string(),
            });
        }
        None
    }

    /// A standing loan-out candidacy the evaluation pipeline already raised,
    /// as the loan listing it asks for.
    fn loan_candidacy_verdict(player: &Player, club: &Club) -> Option<ListingDecision> {
        // Check if evaluation pipeline already identified as loan candidate
        let loan_candidate = club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .find(|c| c.player_id == player.id);

        if let Some(candidate) = loan_candidate {
            // The board audit stamps `Loa` and writes the decision-history
            // row when it adds the candidate; materialising that badge here
            // must not add a second, vaguer entry.
            if player.statuses.has(PlayerStatusType::Loa) {
                return Some(ListingDecision::Loan {
                    reason: "dec_reason_club_listed".to_string(),
                    purpose: candidate.reason,
                });
            }
            let reason = match &candidate.reason {
                LoanOutReason::NeedsGameTime => "dec_reason_needs_game_time",
                LoanOutReason::BlockedByBetterPlayer => "dec_reason_blocked_by_better",
                LoanOutReason::Surplus => "dec_reason_surplus_tactical",
                LoanOutReason::FinancialRelief => "dec_reason_financial_relief",
                LoanOutReason::LackOfPlayingTime => "dec_reason_lack_playing_time",
                LoanOutReason::PostInjuryFitness => "dec_reason_post_injury_fitness",
                LoanOutReason::DevelopmentPathway => "dec_reason_development_pathway",
                // Stalled-prospect pathway reasons carry their own keys so
                // UI diagnostics can tell "blocked by depth" from "needs
                // first-team minutes" from "protecting resale value".
                LoanOutReason::BlockedByDepth => "dec_reason_blocked_by_depth",
                LoanOutReason::NeedsFirstTeamMinutes => "dec_reason_needs_first_team_minutes",
                LoanOutReason::AssetValueProtection => "dec_reason_asset_value_protection",
                LoanOutReason::UnsettledAbroad => "dec_reason_unsettled_abroad",
            };
            return Some(ListingDecision::Loan {
                reason: reason.to_string(),
                purpose: candidate.reason,
            });
        }

        None
    }

    /// Unhappiness is not, on its own, a reason to sell - the formal `Unh`
    /// status is also reached by playing-time frustration, and shipping such
    /// a player out is the wrong response. A grievance the club has had a
    /// full half-season to fix is listed before this, as his own; until then
    /// it routes by squad value.
    fn unhappiness_verdict(
        player: &Player,
        club: &Club,
        date: NaiveDate,
        parent_holds: bool,
    ) -> Option<ListingDecision> {
        // Unhappiness is not, on its own, a reason to sell. The formal
        // `Unh` status is also reached by playing-time frustration — a
        // benched but still-useful squad member — and shipping such a
        // player out is the wrong response: the manager-talk and loan
        // paths own him. A playing-time complaint routes by squad value:
        // useful seniors / rotation and not-yet-evaluated players are kept,
        // a development-profile youngster is loaned for minutes, and only a
        // genuinely surplus unhappy player is actually transfer-listed.
        if player.statuses.has(PlayerStatusType::Unh) {
            return Some(match SquadAssetProtection::classify(player, club, date) {
                SquadAssetClass::CorePlayer
                | SquadAssetClass::FirstTeamUseful
                | SquadAssetClass::RotationUseful
                | SquadAssetClass::UnknownNeedsEvaluation => ListingDecision::Keep,
                // A grumbling prospect goes out for minutes — but the
                // club's own first choice in that shirt is not a prospect
                // whatever his birth year says, and unhappiness is not the
                // club's cue to lend him away.
                SquadAssetClass::ProspectDevelopment => {
                    if parent_holds {
                        ListingDecision::Keep
                    } else {
                        ListingDecision::Loan {
                            reason: "dec_reason_young_needs_practice".to_string(),
                            purpose: LoanOutReason::NeedsGameTime,
                        }
                    }
                }
                // He has not asked to go, and the grievance has not hardened:
                // selling a man it has no use for is the club's own decision,
                // and is listed as one.
                SquadAssetClass::TrueSurplus => ListingDecision::Transfer {
                    reason: "dec_reason_surplus_squad".to_string(),
                },
            });
        }

        None
    }

    /// The club's loan badge and its `NotNeeded` label, which this pass turns
    /// into a market row - held back while a just-appointed head coach
    /// reviews the squad, because the new manager gets to disown the old
    /// regime's exits.
    fn club_decision_verdict(
        player: &Player,
        club: &Club,
        date: NaiveDate,
        labelled_not_needed: bool,
        reading: ListingReading,
    ) -> Option<ListingDecision> {
        let avg = reading.avg;
        let rep_level = reading.rep_level;
        let parent_holds = reading.parent_holds;

        // A just-appointed head coach reviews the squad before honouring
        // the old regime's exit decisions — no NEW club-driven listings
        // during the review window. The player-initiated paths above
        // (formal request, long unhappiness) keep their course: the new
        // manager can't make a player un-ask to leave.
        if club
            .transfer_plan
            .manager_review_until
            .map(|until| date < until)
            .unwrap_or(false)
        {
            return Some(ListingDecision::Keep);
        }

        if player.statuses.has(PlayerStatusType::Loa) {
            return Some(if parent_holds {
                ListingDecision::Keep
            } else {
                ListingDecision::Loan {
                    reason: "dec_reason_club_listed".to_string(),
                    purpose: LoanOutReason::LackOfPlayingTime,
                }
            });
        }
        if labelled_not_needed {
            return Some(ListingPass::decide_listing_type(
                player,
                &rep_level,
                avg,
                date,
                parent_holds,
                "dec_reason_surplus_squad".to_string(),
            ));
        }

        None
    }

    /// Every gate but this one measures a player against his squad-mates, and
    /// none of them asks what the club expects of a starter. The buy side
    /// asks exactly that when it briefs a shirt, so a giant could decide its
    /// striker was below the standard it recruits at, buy better, and then
    /// keep the man for years because he was never twenty-five points under
    /// the squad mean.
    fn below_club_level(
        player: &Player,
        club: &Club,
        date: NaiveDate,
        reading: ListingReading,
    ) -> Option<ListingDecision> {
        let ca = reading.ca_i as u8;
        let avg = reading.avg;
        let is_promising_youth = reading.is_promising_youth;
        let rep_level = reading.rep_level;
        let parent_holds = reading.parent_holds;

        // Below the CLUB's level. Every gate from here down measures a
        // player against his squad-mates — the squad average, a surplus
        // position, his age — and none of them asked what this club
        // expects of a starter. The buy side asks exactly that when it
        // briefs a shirt, so a giant could decide its striker was below
        // the standard it recruits at, buy better, and then keep the man
        // for years because he was never twenty-five points under the
        // squad mean. Same anchor the brief shops against; listable only
        // once the club has somebody in the group who does clear its
        // level (a squad that is weak everywhere has nothing to cycle
        // him out for), once the season has produced a sample, and never
        // below the group's depth floor.
        if let Some(level) = ListingPass::club_level(club) {
            let group = player.position().position_group();
            if !is_promising_youth
                && level.is_below_rotation_band(ca, group)
                && !SquadEvidenceContext::current_season_sample(date, club).is_early_season()
                && ListingPass::group_has_starter_at_level(club, group, &level)
                && ListingPass::position_group_has_depth(club, player, date)
            {
                return Some(ListingPass::decide_listing_type(
                    player,
                    &rep_level,
                    avg,
                    date,
                    parent_holds,
                    "dec_reason_below_club_level".to_string(),
                ));
            }
        }

        None
    }

    /// The measurements that can list a player nobody decided anything about:
    /// too far below the squad, surplus in his group, aging past the point
    /// his club cycles, one of too many bodies, or a renewal that has failed.
    fn numeric_listing_triggers(
        player: &Player,
        analysis: &SquadAnalysis,
        club: &Club,
        date: NaiveDate,
        reading: ListingReading,
    ) -> Option<ListingDecision> {
        let age = reading.age;
        let ca_i = reading.ca_i;
        let avg = reading.avg;
        let is_promising_youth = reading.is_promising_youth;
        let rep_level = reading.rep_level;
        let parent_holds = reading.parent_holds;
        let affordability = reading.affordability;

        // Wealth-aware quality gap threshold — shared with the buy-side
        // squad-fit gate so selling and buying agree on what "too far
        // below the squad" means.
        let quality_gap_threshold: i16 = rep_level.surplus_quality_gap();

        // Well below squad average
        if analysis.quality_level > 15 && ca_i < avg - quality_gap_threshold && !is_promising_youth
        {
            if !ListingPass::position_group_has_depth(club, player, date) {
                return Some(ListingDecision::Keep);
            }
            return Some(ListingPass::decide_listing_type(
                player,
                &rep_level,
                avg,
                date,
                parent_holds,
                "dec_reason_well_below_avg".to_string(),
            ));
        }

        // Surplus position and below average
        let player_group = player.position().position_group();
        for surplus_pos in &analysis.surplus_positions {
            if surplus_pos.position_group() == player_group && ca_i < avg && !is_promising_youth {
                return Some(ListingPass::decide_listing_type(
                    player,
                    &rep_level,
                    avg,
                    date,
                    parent_holds,
                    "dec_reason_below_avg_surplus".to_string(),
                ));
            }
        }

        // Aging players past their prime — only top clubs cycle aging
        // squad-average players out. Smaller clubs keep them to the end of
        // their careers: loyalty, shorter shopping lists, a 35-year-old
        // stalwart at a regional club is a feature, not a problem.
        if rep_level.cycles_aging_squad() {
            let aging_threshold = ListingBars::aging(player.position().position_group());
            if age >= aging_threshold && ca_i < avg + 5 {
                return Some(ListingDecision::Transfer {
                    reason: "dec_reason_aging_declining".to_string(),
                });
            }
        }

        // Below-average players in large squads — wealth-aware threshold
        let squad_size = club
            .first_team()
            .map(|t| t.players.players.len())
            .unwrap_or(0);
        let max_comfortable_squad = match rep_level {
            ReputationLevel::Elite => 45,
            ReputationLevel::Continental => 40,
            ReputationLevel::National => 32,
            ReputationLevel::Regional => 26,
            _ => 22,
        };

        if squad_size > max_comfortable_squad && ca_i < avg - 10 && !is_promising_youth {
            return Some(ListingPass::decide_listing_type(
                player,
                &rep_level,
                avg,
                date,
                parent_holds,
                "dec_reason_squad_oversized".to_string(),
            ));
        }

        // Contract stalemate. The renewal manager has already had its
        // window to lock this player down; if it has tried and failed
        // (rejections in the last 365 days) we treat that — not the
        // bare expiry date — as the listing trigger. Pure expiry
        // without failed renewal evidence is intentionally NOT a
        // listing reason: that would conflict with the AI transfer-list
        // prompt and pre-empt the renewal flow on players the club
        // actually wants to keep.
        let stalemate = ContractStalemate::assess(player, date, affordability);
        if stalemate.rejections_12m > 0 && stalemate.permits_listing() {
            return Some(ListingDecision::Transfer {
                reason: "dec_reason_contract_stalemate".to_string(),
            });
        }

        None
    }
}

/// The two per-group bars the listing pass is written against: when a
/// player is old enough to be let go, and how thin a group may get before
/// the club stops letting anyone go at all.
struct ListingBars;

impl ListingBars {
    /// Age at which a mid-tier player at or below squad average is
    /// considered "past his prime" for transfer-listing purposes. Mirrors
    /// real-world career lengths: keepers last longest, forwards
    /// (speed-dependent) decline first, defenders and holding midfielders
    /// sit in between.
    fn aging(group: PlayerFieldPositionGroup) -> u8 {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => 37,
            PlayerFieldPositionGroup::Defender => 34,
            PlayerFieldPositionGroup::Midfielder => 33,
            PlayerFieldPositionGroup::Forward => 32,
        }
    }

    /// Minimum number of main-team players a club must retain per position
    /// group after any club-decided transfer/loan listings in a single
    /// pass. Player-initiated listings (REQ/UNH) bypass this cap.
    fn min_squad(group: PlayerFieldPositionGroup) -> usize {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => 2,
            PlayerFieldPositionGroup::Defender => 6,
            PlayerFieldPositionGroup::Midfielder => 6,
            PlayerFieldPositionGroup::Forward => 3,
        }
    }
}

#[cfg(test)]
mod outreach;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings, Season};
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::transfers::deal::offer::TransferOffer;
    use crate::transfers::gate::stance::AvailabilityView;
    use crate::transfers::pipeline::{
        AvailabilityBroadcast, LoanDestinationPreference, LoanOutCandidate, LoanOutStatus,
    };
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, PlayerAttributes,
        PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills, PlayerStatistics, PlayerStatisticsHistoryItem, StaffCollection, Team,
        TeamBuilder, TeamCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use chrono::{Duration, NaiveDate, NaiveTime};

    #[test]
    fn withdrawing_an_unrelated_listing_keeps_an_agreed_purchase_registerable() {
        use crate::country::result::transfers::negotiations::NegotiationPass;
        use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

        let date = TestDate::today();
        let seller = TestClub::new(1)
            .players(vec![
                TestPlayer::new(11).build(),
                TestPlayer::new(12).build(),
                TestPlayer::new(13).build(),
            ])
            .build();
        let mut buyer = TestClub::new(2).build();
        buyer.finance.transfer_budget = Some(CurrencyValue::new(1_000.0, Currency::Usd));
        let mut country = TestCountry::new(1).clubs(vec![seller, buyer]).build();
        let price = CurrencyValue::new(100.0, Currency::Usd);
        for (id, kind) in [
            (11, TransferListingType::Loan),
            (12, TransferListingType::Transfer),
        ] {
            country.transfer_market.add_listing(TransferListing::new(
                id,
                1,
                10,
                price.clone(),
                date,
                kind,
            ));
        }
        let offer = TransferOffer::new(price.clone(), 2, date);
        let id = country
            .transfer_market
            .start_negotiation(12, 2, offer, date, 0.4, 0.4, 25, 0.5)
            .unwrap();
        let listing_id = country.transfer_market.negotiations[&id].listing_id;
        country.clubs[0].transfer_plan.loan_withdrawals.push(11);
        ListingPass::withdraw_cancelled_loan_listings(&mut country, date);
        country.transfer_market.add_listing(TransferListing::new(
            11,
            1,
            10,
            price,
            date,
            TransferListingType::Loan,
        ));
        assert_eq!(country.transfer_market.listings.len(), 3);
        assert_eq!(
            country.transfer_market.listings[0].status,
            TransferListingStatus::Cancelled
        );
        assert_eq!(
            country.transfer_market.listings[listing_id as usize].player_id,
            12
        );
        country
            .transfer_market
            .negotiations
            .get_mut(&id)
            .unwrap()
            .accept();
        assert!(NegotiationPass::reserve_registration(
            &mut country,
            id,
            date
        ));
        assert_eq!(
            country.transfer_market.negotiations[&id].registration_fee,
            Some(100.0)
        );
        country.transfer_market.complete_listings_for_player(11);
        assert_eq!(
            country.transfer_market.listings[0].status,
            TransferListingStatus::Cancelled
        );
        assert_eq!(
            country.transfer_market.listings[2].status,
            TransferListingStatus::Completed
        );
        country.transfer_market.reopen_after_failed_execution(11, 1);
        assert_eq!(
            country.transfer_market.listings[0].status,
            TransferListingStatus::Cancelled
        );
        assert_eq!(
            country.transfer_market.listings[2].status,
            TransferListingStatus::Available
        );
    }

    /// Fixtures for the listing pass: one club (id 100) in one league
    /// (id 1); teams and rosters vary per scenario.
    struct Fixture;

    impl Fixture {
        fn date(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        fn training_schedule() -> TrainingSchedule {
            TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            )
        }

        fn team(id: u32, slug: &str, team_type: TeamType, players: Vec<Player>) -> Team {
            TeamBuilder::new()
                .id(id)
                .league_id(Some(1))
                .club_id(100)
                .name(slug.to_string())
                .slug(slug.to_string())
                .team_type(team_type)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 500))
                .training_schedule(Self::training_schedule())
                .build()
                .unwrap()
        }

        fn club(teams: Vec<Team>) -> Club {
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(teams),
                ClubFacilities::default(),
            )
        }

        fn country(club: Club) -> Country {
            let league = League::new(
                1,
                "L".to_string(),
                "l".to_string(),
                1,
                500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            Country::builder()
                .id(1)
                .code("EN".to_string())
                .slug("en".to_string())
                .name("England".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![club])
                .build()
                .unwrap()
        }

        /// The pass's verdict on the first man of the first team.
        fn decide(
            club: &Club,
            today: NaiveDate,
            window: Option<(NaiveDate, NaiveDate)>,
        ) -> ListingDecision {
            let analysis = ListingPass::analyze_squad_needs(club, today);
            ListingPass::evaluate_player_listing(
                &club.teams.teams[0].players.players[0],
                &analysis,
                club,
                today,
                window,
                MarketPresence::default(),
            )
        }

        fn player(id: u32) -> Player {
            let attrs = PlayerAttributes {
                current_ability: 130,
                potential_ability: 140,
                ..Default::default()
            };
            let mut contract = PlayerClubContract::new(50_000, Self::date(2026, 9, 1));
            contract.squad_status = PlayerSquadStatus::FirstTeamRegular;
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".into(), format!("Player{}", id)))
                .birth_date(Self::date(1995, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(contract))
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, Self::date(2026, 1, 1), 130);
            player
        }
    }

    /// A regular who has asked to go, and the row the pass makes for him.
    fn listed_at_his_own_request(today: NaiveDate) -> Country {
        let mut player = Fixture::player(101);
        player.statuses.add(today, PlayerStatusType::Req);
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();
        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);
        country
    }

    fn the_player(country: &mut Country) -> &mut Player {
        &mut country.clubs[0].teams.teams[0].players.players[0]
    }

    #[test]
    fn a_listing_records_that_he_asked() {
        let today = Fixture::date(2026, 6, 12);
        let mut country = listed_at_his_own_request(today);
        let listing = &country.transfer_market.listings[0];
        assert_eq!(listing.origin, TransferListingOrigin::PlayerAsked);
        assert!(
            listing.is_live_sale(),
            "the stranded review can still read it"
        );
        assert!(
            !the_player(&mut country)
                .contract
                .as_ref()
                .unwrap()
                .is_transfer_listed,
            "his asking does not set the club's own decision to sell"
        );
    }

    #[test]
    fn he_stopped_asking() {
        let today = Fixture::date(2026, 6, 12);
        let mut country = listed_at_his_own_request(today);
        country.clubs[0].transfer_plan.transfer_broadcasts.insert(
            101,
            AvailabilityBroadcast {
                tier: ReputationLevel::Amateur,
                since: today,
                posted_since: today,
            },
        );

        // Still asking: the row stands, whatever the day.
        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);
        assert_eq!(country.transfer_market.listings.len(), 1);

        the_player(&mut country)
            .statuses
            .remove(PlayerStatusType::Req);
        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);

        assert_eq!(
            country.transfer_market.listings[0].status,
            TransferListingStatus::Cancelled
        );
        assert!(country.transfer_market.get_listing_by_player(101).is_none());
        assert!(
            !country.clubs[0]
                .transfer_plan
                .transfer_broadcasts
                .contains_key(&101),
            "no buyer can pick him up from a broadcast afterwards"
        );
        assert!(!country.clubs[0].teams.teams[0].transfer_list.contains(101));
        let record = the_player(&mut country)
            .decision_history
            .items
            .last()
            .unwrap();
        assert_eq!(record.movement, "dec_listing_withdrawn");
        assert_eq!(record.date, today);
    }

    /// A man the club has no use for, grumbling a month: neither a request
    /// nor a grievance that has hardened, so the listing is the club's and
    /// nothing he stops asking for takes it down.
    #[test]
    fn a_grumbling_surplus_man_is_listed_by_the_club() {
        let today = Fixture::date(2026, 6, 12);
        let mut surplus = Fixture::player(106);
        surplus.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        surplus
            .statuses
            .add(today - Duration::days(30), PlayerStatusType::Unh);
        let mut squad: Vec<Player> = (201..208).map(Fixture::player).collect();
        squad.push(surplus);
        let club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, squad)]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();
        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let origin = |country: &Country| {
            country
                .transfer_market
                .get_listing_by_player(106)
                .map(|l| l.origin)
        };
        assert_eq!(origin(&country), Some(TransferListingOrigin::SellerListed));
        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today + Duration::days(1));
        assert_eq!(origin(&country), Some(TransferListingOrigin::SellerListed));
    }

    #[test]
    fn a_man_the_board_kept_stays_off_the_list_while_it_picks_him() {
        let today = Fixture::date(2026, 6, 12);
        let mut kept = Fixture::player(107);
        kept.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        kept.happiness.appearances_tracked = 40;
        kept.happiness.starter_ratio = 0.9;
        let mut club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, vec![kept])]);
        club.transfer_plan.kept_in_the_side.insert(107);
        let decide = |club: &Club| {
            let analysis = ListingPass::analyze_squad_needs(club, today);
            ListingPass::evaluate_player_listing(
                &club.teams.teams[0].players.players[0],
                &analysis,
                club,
                today,
                None,
                MarketPresence::default(),
            )
        };
        assert!(matches!(decide(&club), ListingDecision::Keep));

        club.teams.teams[0].players.players[0]
            .happiness
            .starter_ratio = 0.1;
        assert!(
            !matches!(decide(&club), ListingDecision::Keep),
            "out of the side, the board's reason has gone"
        );
    }

    /// A club listing made since the board kept him is a newer decision. It
    /// goes on the market, for the board's next review to read, rather than
    /// standing on him with no row a buyer could bid on.
    #[test]
    fn a_club_listing_made_since_the_keep_reaches_the_market() {
        let today = Fixture::date(2026, 6, 12);
        let mut kept = Fixture::player(108);
        kept.happiness.appearances_tracked = 40;
        kept.happiness.starter_ratio = 0.9;
        kept.on_listed_by_club("dec_reason_wage_relief", today);
        let mut club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, vec![kept])]);
        club.transfer_plan.kept_in_the_side.insert(108);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let decision = ListingPass::evaluate_player_listing(
            &club.teams.teams[0].players.players[0],
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Transfer { .. }),
            "{decision:?}"
        );
    }

    /// A man back in the side keeps an old loan candidacy the parent no
    /// longer entertains. That holds the loan back, not his club's decision
    /// to sell him, nor his own request to go.
    #[test]
    fn a_held_loan_candidacy_holds_back_neither_a_sale_nor_a_request() {
        let today = Fixture::date(2026, 6, 12);
        let mut starter = Fixture::player(109);
        starter.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::KeyPlayer;
        starter.happiness.appearances_tracked = 40;
        starter.happiness.starter_ratio = 0.9;
        let mut club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![starter],
        )]);
        club.transfer_plan
            .loan_out_candidates
            .push(LoanOutCandidate {
                placement: None,
                player_id: 109,
                reason: LoanOutReason::LackOfPlayingTime,
                status: LoanOutStatus::Listed,
                loan_fee: 0.0,
                preferred_destination: LoanDestinationPreference::Any,
                from_pathway: true,
                band_target: None,
            });
        assert!(
            !LoanAssetGuard::willingness_for(&club, &club.teams.teams[0].players.players[0], today)
                .entertains(),
            "precondition: the parent holds him"
        );
        assert!(matches!(
            Fixture::decide(&club, today, None),
            ListingDecision::Keep
        ));

        club.teams.teams[0].players.players[0].on_listed_by_club("dec_reason_dead_wage", today);
        let decision = Fixture::decide(&club, today, None);
        assert!(
            matches!(decision, ListingDecision::Transfer { ref reason } if reason == "dec_reason_club_listed"),
            "{decision:?}"
        );

        let asking = &mut club.teams.teams[0].players.players[0];
        asking.contract.as_mut().unwrap().is_transfer_listed = false;
        asking.statuses.remove(PlayerStatusType::Lst);
        asking.statuses.add(today, PlayerStatusType::Req);
        let decision = Fixture::decide(&club, today, None);
        assert!(
            matches!(decision, ListingDecision::Transfer { ref reason } if reason == "dec_reason_player_requested"),
            "{decision:?}"
        );
    }

    /// A loan the club still means is its decision as much as a sale, and it
    /// goes first, as it always did: the sale stands behind it.
    #[test]
    fn a_loan_the_club_still_means_goes_before_its_sale() {
        let today = Fixture::date(2026, 6, 12);
        let mut backup = Fixture::player(113);
        TestDisplay::at_level(&mut backup, Fixture::date(2026, 1, 1), 78);
        backup.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::MainBackupPlayer;
        backup.happiness.appearances_tracked = 30;
        backup.happiness.starter_ratio = 0.05;
        backup.on_listed_by_club("dec_reason_wage_relief", today);
        let mut squad = vec![backup];
        squad.extend((201..208).map(Fixture::player));
        let mut club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, squad)]);
        club.transfer_plan
            .loan_out_candidates
            .push(LoanOutCandidate {
                placement: None,
                player_id: 113,
                reason: LoanOutReason::LackOfPlayingTime,
                status: LoanOutStatus::Identified,
                loan_fee: 0.0,
                preferred_destination: LoanDestinationPreference::Any,
                from_pathway: false,
                band_target: None,
            });
        assert!(
            LoanAssetGuard::willingness_for(&club, &club.teams.teams[0].players.players[0], today)
                .entertains(),
            "precondition: the parent would lend him"
        );
        let decision = Fixture::decide(&club, today, None);
        assert!(
            matches!(decision, ListingDecision::Loan { .. }),
            "{decision:?}"
        );
    }

    /// A signing still inside the patience his club committed to is not this
    /// pass's to list on its own reading, but a club that has decided to sell
    /// him puts him on the market.
    #[test]
    fn a_protected_signing_his_club_has_listed_reaches_the_market() {
        let today = Fixture::date(2026, 6, 12);
        let signed_on = today - Duration::days(40);
        let mut signing = Fixture::player(110);
        signing.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        signing.plan = Some(PlayerPlan::from_mandate(
            SigningMandate::new(
                MandatePurpose::Cover,
                PlayerFieldPositionGroup::Midfielder,
                31,
                signed_on,
                MandateAuthor::Board,
            )
            .with_money(5_000_000.0, 500_000.0),
            signed_on,
        ));
        let mut club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![signing],
        )]);
        assert!(
            club.teams.teams[0].players.players[0].signing_protection_active(today),
            "precondition"
        );
        assert!(
            matches!(Fixture::decide(&club, today, None), ListingDecision::Keep),
            "the label alone waits out his protection"
        );

        club.teams.teams[0].players.players[0].on_listed_by_club("dec_reason_wage_relief", today);
        let decision = Fixture::decide(&club, today, None);
        assert!(
            matches!(decision, ListingDecision::Transfer { .. }),
            "{decision:?}"
        );
    }

    /// A loan return re-stamps his last move, so a man home in this window
    /// reads as just arrived. That keeps him off the pass's own listings, not
    /// off the market his club put him on when he came back.
    #[test]
    fn a_returnee_listed_on_his_return_reaches_the_market() {
        let today = Fixture::date(2026, 7, 20);
        let window = Some((Fixture::date(2026, 6, 1), Fixture::date(2026, 8, 31)));
        let home_on = Fixture::date(2026, 6, 30);
        let mut returnee = Fixture::player(111);
        returnee.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        returnee.last_transfer_date = Some(home_on);
        let mut club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![returnee],
        )]);
        assert!(
            matches!(Fixture::decide(&club, today, window), ListingDecision::Keep),
            "the label alone waits out the window he came home in"
        );

        club.teams.teams[0].players.players[0]
            .on_listed_by_club("dec_reason_pathway_exhausted", home_on);
        let decision = Fixture::decide(&club, today, window);
        assert!(
            matches!(decision, ListingDecision::Transfer { .. }),
            "{decision:?}"
        );
    }

    /// A useful man unhappy for a few weeks is kept by the pass's own
    /// reading, and listed once his club has decided to sell him.
    #[test]
    fn a_grumbling_regular_his_club_has_listed_reaches_the_market() {
        let today = Fixture::date(2026, 6, 12);
        let mut regular = Fixture::player(112);
        regular
            .statuses
            .add(today - Duration::days(30), PlayerStatusType::Unh);
        let mut squad = vec![regular];
        squad.extend((201..208).map(Fixture::player));
        let mut club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, squad)]);
        assert!(
            matches!(Fixture::decide(&club, today, None), ListingDecision::Keep),
            "precondition: a useful man's grumble keeps him"
        );

        club.teams.teams[0].players.players[0].on_listed_by_club("dec_reason_wage_relief", today);
        let decision = Fixture::decide(&club, today, None);
        assert!(
            matches!(decision, ListingDecision::Transfer { ref reason } if reason == "dec_reason_club_listed"),
            "{decision:?}"
        );
    }

    #[test]
    fn a_long_unhappiness_counts_as_asking_until_it_lifts() {
        let today = Fixture::date(2026, 6, 12);
        let mut player = Fixture::player(101);
        player
            .statuses
            .add(today - Duration::days(200), PlayerStatusType::Unh);
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();
        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);
        assert_eq!(
            country.transfer_market.listings[0].origin,
            TransferListingOrigin::PlayerAsked
        );

        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);
        assert_eq!(country.transfer_market.listings.len(), 1);

        the_player(&mut country)
            .statuses
            .remove(PlayerStatusType::Unh);
        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);
        assert_eq!(
            country.transfer_market.listings[0].status,
            TransferListingStatus::Cancelled
        );
    }

    #[test]
    fn a_bid_is_on_the_table() {
        let today = Fixture::date(2026, 6, 12);
        let mut country = listed_at_his_own_request(today);
        country.transfer_market.listings[0].status = TransferListingStatus::InNegotiation;
        the_player(&mut country)
            .statuses
            .remove(PlayerStatusType::Req);

        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);
        assert_eq!(
            country.transfer_market.listings.len(),
            1,
            "the bid in flight holds the listing"
        );
        assert!(the_player(&mut country).statuses.has(PlayerStatusType::Lst));

        // The bid failed, and no move happened.
        country.transfer_market.listings[0].status = TransferListingStatus::Available;
        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);
        assert_eq!(
            country.transfer_market.listings[0].status,
            TransferListingStatus::Cancelled
        );
    }

    #[test]
    fn the_club_wants_him_gone_for_its_own_reasons() {
        let today = Fixture::date(2026, 6, 12);
        let mut country = listed_at_his_own_request(today);
        let player = the_player(&mut country);
        player.statuses.remove(PlayerStatusType::Req);
        player.contract.as_mut().unwrap().is_transfer_listed = true;

        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);

        let listing = &country.transfer_market.listings[0];
        assert_eq!(
            listing.origin,
            TransferListingOrigin::SellerListed,
            "he stays listed, under the club's reason"
        );
        assert!(the_player(&mut country).statuses.has(PlayerStatusType::Lst));
    }

    #[test]
    fn the_club_deciding_to_sell_him_takes_the_listing_over_while_he_still_asks() {
        let today = Fixture::date(2026, 6, 12);
        let mut country = listed_at_his_own_request(today);
        the_player(&mut country)
            .contract
            .as_mut()
            .unwrap()
            .is_transfer_listed = true;
        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);
        assert_eq!(
            country.transfer_market.listings[0].origin,
            TransferListingOrigin::SellerListed
        );
    }

    #[test]
    fn no_badge_is_left_behind() {
        let today = Fixture::date(2026, 6, 12);
        let mut country = listed_at_his_own_request(today);
        let player = the_player(&mut country);
        player.statuses.remove(PlayerStatusType::Req);
        player.ensure_availability_state(today);

        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, today);

        let player = the_player(&mut country);
        assert!(!player.statuses.has(PlayerStatusType::Lst));
        assert!(!player.contract.as_ref().unwrap().is_transfer_listed);
        assert!(player.availability_market_state().is_none());
        assert!(
            !AvailabilityView::read(player, false, None).listed_by_club,
            "no push on his appraisal for having been listed"
        );
        let mut presence_pass = TransferActivitySummary::new();
        ListingPass::reconcile_stale_market_statuses(&mut country);
        assert!(country.transfer_market.get_listing_by_player(101).is_none());
        ListingPass::list_players_from_pipeline(&mut country, today, &mut presence_pass);
        assert!(
            !the_player(&mut country).statuses.has(PlayerStatusType::Lst),
            "nothing relists a regular nobody is selling"
        );
    }

    /// A `Lst` badge no longer backed by a listing or the
    /// `is_transfer_listed` flag is cleared, so a delisted player never shows
    /// a stale "Transfer Listed" — the guard behind the "11× Transfer Listed"
    /// report. Genuinely-listed players (flagged, or with a live listing) keep
    /// their badge.
    #[test]
    fn reconcile_clears_stale_transfer_badge_but_keeps_backed_ones() {
        let today = Fixture::date(2026, 5, 1);
        let mut stale = Fixture::player(101);
        stale.statuses.add(today, PlayerStatusType::Lst);
        let mut flagged = Fixture::player(102);
        flagged.statuses.add(today, PlayerStatusType::Lst);
        flagged.contract.as_mut().unwrap().is_transfer_listed = true;
        let mut listed = Fixture::player(103);
        listed.statuses.add(today, PlayerStatusType::Lst);

        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![stale, flagged, listed],
        )]);
        let mut country = Fixture::country(club);
        country.transfer_market.add_listing(TransferListing::new(
            103,
            100,
            10,
            CurrencyValue::new(1_000_000.0, Currency::Usd),
            today,
            TransferListingType::Transfer,
        ));

        ListingPass::reconcile_stale_market_statuses(&mut country);

        let has = |id: u32, s: PlayerStatusType| {
            country.clubs[0].teams.teams[0]
                .players
                .players
                .iter()
                .find(|p| p.id == id)
                .unwrap()
                .statuses
                .has(s)
        };
        assert!(
            !has(101, PlayerStatusType::Lst),
            "an unbacked badge must be cleared"
        );
        assert!(
            has(102, PlayerStatusType::Lst),
            "a flagged player keeps his badge"
        );
        assert!(
            has(103, PlayerStatusType::Lst),
            "an actively-listed player keeps his badge"
        );
    }

    /// `Loa` mirrors `Lst`: a badge with no loan listing and no live loan-out
    /// candidate is stale and cleared; a candidate or an active loan listing
    /// keeps it.
    #[test]
    fn reconcile_clears_stale_loan_badge_but_keeps_candidates_and_listings() {
        let today = Fixture::date(2026, 5, 1);
        let mut stale = Fixture::player(201);
        stale.statuses.add(today, PlayerStatusType::Loa);
        let mut candidate = Fixture::player(202);
        candidate.statuses.add(today, PlayerStatusType::Loa);
        let mut listed = Fixture::player(203);
        listed.statuses.add(today, PlayerStatusType::Loa);

        let mut club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![stale, candidate, listed],
        )]);
        club.transfer_plan
            .loan_out_candidates
            .push(LoanOutCandidate {
                placement: None,
                player_id: 202,
                reason: LoanOutReason::LackOfPlayingTime,
                status: LoanOutStatus::Listed,
                loan_fee: 0.0,
                preferred_destination: LoanDestinationPreference::Any,
                from_pathway: false,
                band_target: None,
            });
        let mut country = Fixture::country(club);
        country.transfer_market.add_listing(TransferListing::new(
            203,
            100,
            10,
            CurrencyValue::new(0.0, Currency::Usd),
            today,
            TransferListingType::Loan,
        ));

        ListingPass::reconcile_stale_market_statuses(&mut country);

        let has = |id: u32, s: PlayerStatusType| {
            country.clubs[0].teams.teams[0]
                .players
                .players
                .iter()
                .find(|p| p.id == id)
                .unwrap()
                .statuses
                .has(s)
        };
        assert!(
            !has(201, PlayerStatusType::Loa),
            "an unbacked loan badge must be cleared"
        );
        assert!(
            has(202, PlayerStatusType::Loa),
            "a loan-out candidate keeps his badge"
        );
        assert!(
            has(203, PlayerStatusType::Loa),
            "an actively loan-listed player keeps his badge"
        );
    }

    /// The other half of the expiry rule. A club that does not see a
    /// player making its first team sells him while his deal still carries
    /// a fee, rather than letting it run to zero and losing him for
    /// nothing. Continuous in both terms, so belief alone or a short deal
    /// alone is not enough — a player the club rates generates no pressure
    /// at any contract length.
    #[test]
    fn a_player_the_club_does_not_rate_is_sold_before_his_deal_runs_out() {
        let today = Fixture::date(2026, 5, 1);
        let reading = |avg: i16| ListingReading {
            age: 24,
            ca_i: 100,
            avg,
            is_promising_youth: false,
            rep_level: ReputationLevel::National,
            parent_holds: false,
            affordability: AffordabilityInput {
                wage_budget_headroom: None,
                current_salary: 50_000,
            },
        };

        // Six months left on a man whose credited ceiling is a full band
        // below the side he is at: sell now or lose him.
        let mut doomed = Fixture::player(201);
        doomed.contract.as_mut().unwrap().expiration = Fixture::date(2026, 11, 1);
        assert!(
            matches!(
                ListingPass::contract_runout_verdict(&doomed, today, reading(130), 100),
                Some(ListingDecision::Transfer { .. })
            ),
            "a player the club does not rate must reach the market before expiry"
        );

        // Same contract, same club, a ceiling the first team can use.
        assert!(
            ListingPass::contract_runout_verdict(&doomed, today, reading(100), 130).is_none(),
            "a player the club rates is a renewal, not a sale"
        );

        // Same player, a deal with years left: no pressure yet.
        let mut early = Fixture::player(202);
        early.contract.as_mut().unwrap().expiration = Fixture::date(2029, 5, 1);
        assert!(
            ListingPass::contract_runout_verdict(&early, today, reading(130), 100).is_none(),
            "a long deal leaves the club time to decide"
        );
    }

    /// Regression guard: a contract that's about to expire is NOT, on its
    /// own, a reason to transfer-list the player. The contract-stalemate
    /// path requires actual renewal-rejection history (recorded in
    /// `decision_history`), and bare proximity to expiry does not satisfy
    /// that condition.
    #[test]
    fn pure_expiry_without_rejection_history_does_not_list() {
        let today = Fixture::date(2026, 5, 1);
        let player = Fixture::player(101);
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Keep),
            "pure expiry must not list — saw {:?}",
            decision
        );
    }

    #[test]
    fn new_manager_review_pauses_club_driven_listings() {
        let today = Fixture::date(2026, 6, 12);
        let mut player = Fixture::player(101);
        player.contract.as_mut().unwrap().is_transfer_listed = true;
        let mut club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        club.transfer_plan.manager_review_until = Some(Fixture::date(2026, 7, 15));
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Keep),
            "the old regime's listing flag waits for the new manager's review — saw {:?}",
            decision
        );
    }

    #[test]
    fn review_window_does_not_silence_player_requests() {
        // A formal transfer request stays on course even mid-review —
        // the new manager can't make a player un-ask to leave.
        let today = Fixture::date(2026, 6, 12);
        let mut player = Fixture::player(101);
        player.statuses.add(today, PlayerStatusType::Req);
        let mut club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        club.transfer_plan.manager_review_until = Some(Fixture::date(2026, 7, 15));
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Transfer { .. }),
            "a formal request is listed even during the review window — saw {:?}",
            decision
        );
    }

    #[test]
    fn club_decision_listing_tells_the_player_to_his_face() {
        let today = Fixture::date(2026, 6, 12);
        let mut player = Fixture::player(101);
        player.contract.as_mut().unwrap().is_transfer_listed = true;
        // Enough same-group depth that the position floor doesn't veto
        // the club's listing decision.
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![
                player,
                Fixture::player(102),
                Fixture::player(103),
                Fixture::player(104),
                Fixture::player(105),
                Fixture::player(106),
                Fixture::player(107),
            ],
        )]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();
        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);
        assert_eq!(
            country
                .transfer_market
                .listings
                .iter()
                .filter(|l| l.player_id == 101)
                .count(),
            1,
            "the club-listed flag must materialize as a market listing"
        );
        let p = country.clubs[0].teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 101)
            .unwrap();
        let told = p
            .happiness
            .recent_events
            .iter()
            .filter(|e| e.event_type == HappinessEventType::ToldNotInPlans)
            .count();
        assert_eq!(
            told, 1,
            "a club-decision listing must come with the conversation"
        );
    }

    #[test]
    fn player_requested_listing_needs_no_telling() {
        let today = Fixture::date(2026, 6, 12);
        let mut player = Fixture::player(101);
        player.statuses.add(today, PlayerStatusType::Req);
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();
        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);
        let p = &country.clubs[0].teams.teams[0].players.players[0];
        let told = p
            .happiness
            .recent_events
            .iter()
            .filter(|e| e.event_type == HappinessEventType::ToldNotInPlans)
            .count();
        assert_eq!(
            told, 0,
            "he asked to leave — there is nothing to break to him"
        );
    }

    /// Well above any floor at this club's level and on nobody's depth
    /// chart: the team sheet is the one thing that says he is needed.
    fn starter_with_a_stale_loan_intent(today: NaiveDate) -> Country {
        let squad: Vec<Player> = (101..=107)
            .map(|id| {
                let mut p = Fixture::player(id);
                p.skills = PlayerSkills::flat_for_ability(150);
                p.contract.as_mut().unwrap().expiration = Fixture::date(2029, 6, 30);
                p
            })
            .map(|mut p| {
                if p.id == 101 {
                    p.happiness.starter_ratio = 0.95;
                    p.happiness.appearances_tracked = 30;
                    p.statuses.add(today, PlayerStatusType::Loa);
                }
                p
            })
            .collect();
        let mut club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, squad)]);
        club.transfer_plan
            .loan_out_candidates
            .push(LoanOutCandidate {
                placement: None,
                player_id: 101,
                reason: LoanOutReason::Surplus,
                status: LoanOutStatus::Identified,
                loan_fee: 0.0,
                preferred_destination: LoanDestinationPreference::Any,
                from_pathway: false,
                band_target: None,
            });
        Fixture::country(club)
    }

    #[test]
    fn a_stale_loan_intent_does_not_put_a_man_the_club_holds_on_the_market() {
        let today = Fixture::date(2026, 6, 12);
        let mut country = starter_with_a_stale_loan_intent(today);
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        assert!(
            MarketPresence::of(&country.transfer_market, 101)
                .loan_listed_since
                .is_none(),
            "he starts every match"
        );
    }

    #[test]
    fn a_reserve_the_club_listed_with_a_badge_reaches_the_market() {
        let today = Fixture::date(2026, 6, 12);
        let mut reserve_player = Fixture::player(201);
        reserve_player.on_listed_by_club("dec_reason_pathway_exhausted", today);
        let club = Fixture::club(vec![
            Fixture::team(10, "main", TeamType::Main, vec![Fixture::player(101)]),
            Fixture::team(11, "reserve", TeamType::Reserve, vec![reserve_player]),
        ]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        assert!(
            MarketPresence::of(&country.transfer_market, 201).for_sale,
            "flag and badge with no row is invisible to every buyer"
        );
    }

    #[test]
    fn flagged_reserve_player_reaches_market_with_own_team_id() {
        // A player flagged `is_transfer_listed` on a non-main squad must
        // still reach the country market — historically the listing pass
        // only read the main roster and stranded him flagged-but-
        // invisible. The listing must carry his real team id.
        let today = Fixture::date(2026, 6, 12);
        let main_player = Fixture::player(101);
        let mut reserve_player = Fixture::player(201);
        {
            let contract = reserve_player.contract.as_mut().unwrap();
            contract.is_transfer_listed = true;
            contract.squad_status = PlayerSquadStatus::MainBackupPlayer;
        }
        let club = Fixture::club(vec![
            Fixture::team(10, "main", TeamType::Main, vec![main_player]),
            Fixture::team(11, "reserve", TeamType::Reserve, vec![reserve_player]),
        ]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let listing = country
            .transfer_market
            .listings
            .iter()
            .find(|l| l.player_id == 201)
            .expect("flagged reserve player must reach the country market");
        assert_eq!(
            listing.team_id, 11,
            "the listing must carry the player's real (reserve) team"
        );
        let player = country.clubs[0].teams.teams[1]
            .players
            .players
            .iter()
            .find(|p| p.id == 201)
            .unwrap();
        assert!(player.statuses.has(PlayerStatusType::Lst));
        assert_eq!(
            player
                .decision_history
                .items
                .iter()
                .filter(|d| d.movement == "dec_transfer_listed")
                .count(),
            0,
            "the listing pass must not write history for pre-flagged players — \
             the flag-setter owns the entry"
        );
    }

    #[test]
    fn pre_flagged_main_player_listing_does_not_duplicate_history() {
        // The surplus trim (or salary fallback) flags the contract AND
        // writes the decision-history entry; when the listing pass later
        // materializes the flag into a market listing it must not add a
        // second, vaguer "club listed" entry.
        let today = Fixture::date(2026, 5, 1);
        // Seven midfielders so the position-group minimum (6) leaves one
        // listing slot for the flagged player.
        let mut players: Vec<Player> = (101..=107).map(Fixture::player).collect();
        {
            let flagged = &mut players[0];
            let contract = flagged.contract.as_mut().unwrap();
            contract.is_transfer_listed = true;
            contract.squad_status = PlayerSquadStatus::MainBackupPlayer;
            flagged.decision_history.add(
                Fixture::date(2026, 4, 30),
                "dec_transfer_listed".to_string(),
                "dec_reason_surplus_squad".to_string(),
                "dec_decided_board".to_string(),
            );
        }
        let club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, players)]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let listing = country
            .transfer_market
            .listings
            .iter()
            .find(|l| l.player_id == 101)
            .expect("pre-flagged main-team player must reach the market");
        assert_eq!(listing.team_id, 10);
        let player = country.clubs[0].teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 101)
            .unwrap();
        assert!(player.statuses.has(PlayerStatusType::Lst));
        assert_eq!(
            player
                .decision_history
                .items
                .iter()
                .filter(|d| d.movement == "dec_transfer_listed")
                .count(),
            1,
            "exactly one listing decision — written when the player was flagged"
        );
    }

    // ── Badges are claims; the pass makes the rows ──────────────

    /// The Sokolic case. The board audit stamps `Lst` the day it decides,
    /// and the pass used to treat that badge as proof of a market row —
    /// so the row was never made, nothing could buy him, his board never
    /// reviewed him, and the reconcile stripped the badge again so
    /// the renewal manager re-signed him. The badge is now materialised
    /// into a permanent listing with no duplicate history (the board wrote
    /// its own), and a candidate's own badge does not occupy the selling
    /// slot the depth cap is counting.
    #[test]
    fn a_board_badge_without_a_market_row_reaches_the_market() {
        let today = Fixture::date(2026, 5, 1);
        // Seven midfielders: the position-group minimum (6) leaves exactly
        // one listing slot, which the candidate's own badge used to fill.
        let mut players: Vec<Player> = (101..=107).map(Fixture::player).collect();
        {
            let listed = &mut players[0];
            listed
                .statuses
                .add(Fixture::date(2026, 4, 1), PlayerStatusType::Lst);
            listed.decision_history.add(
                Fixture::date(2026, 4, 1),
                "dec_board_transfer_listed".to_string(),
                "dec_reason_underutilized".to_string(),
                "dec_decided_board".to_string(),
            );
        }
        let club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, players)]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let listing = country
            .transfer_market
            .listings
            .iter()
            .find(|l| l.player_id == 101)
            .expect("a board-listed main-squad player must reach the market");
        assert_eq!(listing.listing_type, TransferListingType::Transfer);
        assert_eq!(listing.status, TransferListingStatus::Available);
        let player = country.clubs[0].teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 101)
            .unwrap();
        assert!(
            player.statuses.has(PlayerStatusType::Lst),
            "the badge is backed by a row now and survives the reconcile"
        );
        assert_eq!(
            player
                .decision_history
                .items
                .iter()
                .filter(|d| d.movement == "dec_transfer_listed")
                .count(),
            0,
            "the board wrote the decision; the pass must not add a second"
        );
    }

    /// A main-squad player on a loan row nobody has taken for half a year,
    /// whom the club has also decided to sell, is upgraded in place — the
    /// row keeps its date so the listing's age keeps the time already
    /// served. The reserve branch had this rule; the main squad
    /// did not, which is how a keeper sat on a five-year-old loan row.
    #[test]
    fn a_stale_loan_row_on_a_main_squad_player_the_club_wants_sold_upgrades_in_place() {
        let today = Fixture::date(2026, 5, 1);
        let listed_on = Fixture::date(2025, 10, 1);
        let mut players: Vec<Player> = (101..=107).map(Fixture::player).collect();
        {
            let warehoused = &mut players[0];
            warehoused.statuses.add(listed_on, PlayerStatusType::Loa);
            warehoused.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        }
        let club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, players)]);
        let mut country = Fixture::country(club);
        country.transfer_market.add_listing(TransferListing::new(
            101,
            100,
            10,
            CurrencyValue {
                amount: 0.0,
                currency: Currency::Usd,
            },
            listed_on,
            TransferListingType::Loan,
        ));
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let rows: Vec<&TransferListing> = country
            .transfer_market
            .listings
            .iter()
            .filter(|l| l.player_id == 101)
            .collect();
        assert_eq!(rows.len(), 1, "upgraded in place, not duplicated");
        assert_eq!(rows[0].listing_type, TransferListingType::Transfer);
        assert_eq!(
            rows[0].listed_date, listed_on,
            "the listing's age keeps the time served on the loan list"
        );
        let player = country.clubs[0].teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 101)
            .unwrap();
        assert!(player.statuses.has(PlayerStatusType::Lst));
    }

    /// A loan row the market has only just seen is left to the loan
    /// market, sale intent or not.
    #[test]
    fn a_fresh_loan_row_is_left_to_the_loan_market() {
        let today = Fixture::date(2026, 5, 1);
        let listed_on = Fixture::date(2026, 4, 1);
        let mut players: Vec<Player> = (101..=107).map(Fixture::player).collect();
        {
            let loaned = &mut players[0];
            loaned.statuses.add(listed_on, PlayerStatusType::Loa);
            loaned.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        }
        let club = Fixture::club(vec![Fixture::team(10, "main", TeamType::Main, players)]);
        let mut country = Fixture::country(club);
        country.transfer_market.add_listing(TransferListing::new(
            101,
            100,
            10,
            CurrencyValue {
                amount: 0.0,
                currency: Currency::Usd,
            },
            listed_on,
            TransferListingType::Loan,
        ));
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let rows: Vec<&TransferListing> = country
            .transfer_market
            .listings
            .iter()
            .filter(|l| l.player_id == 101)
            .collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].listing_type,
            TransferListingType::Loan,
            "a month on the loan list is not a stalemate"
        );
    }

    // ── Stranded-listing review ─────────────────────────────────

    /// One listed player (id 101) on the main team, his listing seen by the
    /// market for `exposure_days` of open window.
    struct StrandedFx;

    impl StrandedFx {
        /// A day a window closes on.
        fn close() -> NaiveDate {
            Fixture::date(2026, 8, 31)
        }

        fn listed_country(exposure_days: u16, salary: u32) -> Country {
            let mut player = Fixture::player(101);
            {
                let contract = player.contract.as_mut().unwrap();
                contract.salary = salary;
                contract.expiration = Fixture::date(2029, 6, 30);
                contract.is_transfer_listed = true;
            }
            let club = Fixture::club(vec![Fixture::team(
                10,
                "main",
                TeamType::Main,
                vec![player],
            )]);
            let mut country = Fixture::country(club);
            let mut listing = TransferListing::new(
                101,
                100,
                10,
                CurrencyValue {
                    amount: 500_000.0,
                    currency: Currency::Usd,
                },
                Fixture::date(2025, 6, 1),
                TransferListingType::Transfer,
            );
            listing.exposure_days = exposure_days;
            country.transfer_market.add_listing(listing);
            country
        }

        /// A season on the bench with a transfer request in, on a wage the
        /// market would beat.
        fn wanting_out(exposure_days: u16) -> Country {
            let mut country = Self::listed_country(exposure_days, 50_000);
            let player = Self::player_mut(&mut country);
            player.happiness.starter_ratio = 0.0;
            player.happiness.appearances_tracked = 40;
            player
                .statuses
                .add(Self::close() - Duration::days(300), PlayerStatusType::Req);
            country
        }

        fn player(country: &Country) -> &Player {
            &country.clubs[0].teams.teams[0].players.players[0]
        }

        fn player_mut(country: &mut Country) -> &mut Player {
            &mut country.clubs[0].teams.teams[0].players.players[0]
        }

        fn limbo_moods(country: &Country) -> usize {
            Self::player(country)
                .happiness
                .recent_events
                .iter()
                .filter(|e| e.event_type == HappinessEventType::UnsoldWindowClosed)
                .count()
        }
    }

    #[test]
    fn a_synthetic_listing_is_not_reviewed() {
        let mut country = StrandedFx::listed_country(440, 1_000_000);
        country.transfer_market.listings[0].origin = TransferListingOrigin::SyntheticUnsolicited;
        ListingPass::review_stranded_listings(&mut country, StrandedFx::close());
        let listing = &country.transfer_market.listings[0];
        assert_eq!(listing.board_floor, None);
        assert_eq!(listing.asking_price.amount, 500_000.0);
    }

    #[test]
    fn a_live_bid_defers_the_review() {
        let mut country = StrandedFx::wanting_out(440);
        let offer = TransferOffer::new(
            CurrencyValue {
                amount: 300_000.0,
                currency: Currency::Usd,
            },
            2,
            StrandedFx::close(),
        );
        country
            .transfer_market
            .start_negotiation(101, 2, offer, StrandedFx::close(), 0.5, 0.5, 31, 0.5)
            .unwrap();
        ListingPass::review_stranded_listings(&mut country, StrandedFx::close());
        assert!(StrandedFx::player(&country).contract.is_some());
        assert_eq!(country.transfer_market.listings[0].board_floor, None);
    }

    #[test]
    fn a_man_the_club_goes_on_picking_comes_off_the_market_at_the_window_close() {
        let mut country = StrandedFx::listed_country(110, 1_000_000);
        {
            let player = StrandedFx::player_mut(&mut country);
            player.happiness.starter_ratio = 0.95;
            player.happiness.appearances_tracked = 30;
        }

        ListingPass::review_stranded_listings(&mut country, StrandedFx::close());

        assert!(
            country
                .transfer_market
                .listings
                .iter()
                .all(|l| l.status == TransferListingStatus::Cancelled)
        );
        let player = StrandedFx::player(&country);
        assert!(player.contract.is_some());
        assert!(!player.contract.as_ref().unwrap().is_transfer_listed);
        assert!(!player.statuses.has(PlayerStatusType::Lst));
    }

    #[test]
    fn a_man_in_the_side_who_gave_up_his_request_leaves_the_market_the_next_day() {
        let mut country = StrandedFx::listed_country(110, 50_000);
        {
            let player = StrandedFx::player_mut(&mut country);
            player.contract.as_mut().unwrap().is_transfer_listed = false;
            player.happiness.starter_ratio = 0.95;
            player.happiness.appearances_tracked = 30;
            player.statuses.add(
                StrandedFx::close() - Duration::days(300),
                PlayerStatusType::Req,
            );
        }
        country.transfer_market.listings[0].origin = TransferListingOrigin::PlayerAsked;

        for days in [0, 180] {
            let date = StrandedFx::close() + Duration::days(days);
            ListingPass::review_stranded_listings(&mut country, date);
            ListingPass::emit_window_close_limbo(&mut country, date);
        }
        let next_day = StrandedFx::close() + Duration::days(181);
        ListingPass::withdraw_what_he_stopped_asking_for(&mut country, next_day);

        assert!(
            !StrandedFx::player(&country)
                .statuses
                .has(PlayerStatusType::Req)
        );
        assert!(
            country
                .transfer_market
                .listings
                .iter()
                .all(|l| !l.is_live_sale()),
            "a renewal can reach him now"
        );
    }

    #[test]
    fn a_reviewed_listing_restarts_from_the_boards_price() {
        let mut country = StrandedFx::listed_country(440, 1_000_000);
        country.transfer_market.listings[0].best_rejected_bid = Some(200_000.0);
        ListingPass::review_stranded_listings(&mut country, StrandedFx::close());

        assert!(StrandedFx::player(&country).contract.is_some());
        let listing = &country.transfer_market.listings[0];
        assert!(listing.is_live_sale());
        assert!(listing.asking_price.amount < 500_000.0);
        assert_eq!(
            listing.asking_price.amount,
            listing.original_asking_price.amount
        );
        assert_eq!(listing.last_decay_date, StrandedFx::close());
        assert!(
            listing
                .board_floor
                .is_some_and(|floor| floor <= listing.asking_price.amount)
        );
    }

    #[test]
    fn a_settled_player_leaves_before_the_window_mood_lands() {
        let mut country = StrandedFx::wanting_out(440);
        ListingPass::review_stranded_listings(&mut country, StrandedFx::close());
        ListingPass::emit_window_close_limbo(&mut country, StrandedFx::close());

        let player = StrandedFx::player(&country);
        assert!(player.contract.is_none(), "the deal must be settled");
        assert_eq!(
            player.release_reason(),
            Some(FreeAgentReleaseReason::MutualTermination)
        );
        assert!(
            country
                .transfer_market
                .listings
                .iter()
                .all(|l| l.status == TransferListingStatus::Cancelled)
        );
        assert_eq!(StrandedFx::limbo_moods(&country), 0);
    }

    #[test]
    fn a_man_nobody_will_pay_off_stays_through_four_windows() {
        let mut country = StrandedFx::listed_country(0, 2_000_000);
        StrandedFx::player_mut(&mut country).birth_date = Fixture::date(1992, 1, 1);
        let mut close = StrandedFx::close();
        for _ in 0..4 {
            country.transfer_market.listings[0].exposure_days += 90;
            ListingPass::review_stranded_listings(&mut country, close);
            assert!(StrandedFx::player(&country).contract.is_some());
            assert!(country.transfer_market.listings[0].is_live_sale());
            close += Duration::days(182);
        }
    }

    #[test]
    fn window_close_lands_limbo_on_listed_players() {
        let mut country = StrandedFx::listed_country(0, 1_000_000);
        ListingPass::emit_window_close_limbo(&mut country, StrandedFx::close());
        assert_eq!(
            StrandedFx::limbo_moods(&country),
            1,
            "a listed, unsold player must feel the window shut"
        );
    }

    #[test]
    fn window_close_ignores_synthetic_listings() {
        let mut country = StrandedFx::listed_country(0, 1_000_000);
        country.transfer_market.listings[0].origin = TransferListingOrigin::SyntheticUnsolicited;
        ListingPass::emit_window_close_limbo(&mut country, StrandedFx::close());
        assert_eq!(
            StrandedFx::limbo_moods(&country),
            0,
            "a synthetic anchor row is not a player waiting on a move"
        );
    }

    #[test]
    fn loa_flagged_reserve_player_reaches_loan_market_with_own_team_id() {
        // A reserve/youth player carrying the board loan badge (`Loa`) —
        // stamped by the squad-utilization audit — must become a real loan
        // listing on the country market, or the badge is cosmetic and no
        // club can ever bid. The listing must carry his real team id and be
        // a loan (not transfer) listing.
        let today = Fixture::date(2026, 6, 12);
        let main_player = Fixture::player(101);
        let mut reserve_player = Fixture::player(202);
        TestDisplay::at_level(&mut reserve_player, Fixture::date(2026, 1, 1), 65);
        reserve_player.statuses.add(today, PlayerStatusType::Loa);
        {
            let contract = reserve_player.contract.as_mut().unwrap();
            contract.squad_status = PlayerSquadStatus::MainBackupPlayer;
        }
        let club = Fixture::club(vec![
            Fixture::team(10, "main", TeamType::Main, vec![main_player]),
            Fixture::team(11, "reserve", TeamType::Reserve, vec![reserve_player]),
        ]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let listing = country
            .transfer_market
            .listings
            .iter()
            .find(|l| l.player_id == 202)
            .expect("a Loa-flagged reserve player must reach the loan market");
        assert_eq!(
            listing.listing_type,
            TransferListingType::Loan,
            "the board loan badge must produce a loan listing, not a transfer listing"
        );
        assert_eq!(
            listing.team_id, 11,
            "the loan listing must carry the player's real (reserve) team"
        );
    }

    #[test]
    fn loa_flagged_reserve_player_is_loan_listed_once_across_passes() {
        // The listing pass runs every day a window is open; a Loa-flagged
        // reserve player must be listed exactly once, not re-listed daily.
        let today = Fixture::date(2026, 6, 12);
        let main_player = Fixture::player(101);
        let mut reserve_player = Fixture::player(203);
        TestDisplay::at_level(&mut reserve_player, Fixture::date(2026, 1, 1), 65);
        reserve_player.statuses.add(today, PlayerStatusType::Loa);
        let club = Fixture::club(vec![
            Fixture::team(10, "main", TeamType::Main, vec![main_player]),
            Fixture::team(11, "reserve", TeamType::Reserve, vec![reserve_player]),
        ]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();

        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);
        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let loan_listings = country
            .transfer_market
            .listings
            .iter()
            .filter(|l| l.player_id == 203 && l.listing_type == TransferListingType::Loan)
            .count();
        assert_eq!(
            loan_listings, 1,
            "a Loa-flagged player must be loan-listed exactly once, not re-listed each pass"
        );
    }

    /// A useful first-team regular flagged `Unh` purely from a lack of
    /// minutes must NOT be auto-transfer-listed — the manager-talk / loan
    /// paths own him.
    #[test]
    fn unhappy_regular_playing_time_only_is_kept() {
        let today = Fixture::date(2026, 5, 1);
        let mut player = Fixture::player(101); // FirstTeamRegular, CA 130
        player.statuses.add(today, PlayerStatusType::Unh);
        player.happiness.factors.playing_time = -15.0;
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Keep),
            "unhappy-but-useful regular frustrated only by minutes must be kept — saw {:?}",
            decision
        );
    }

    /// A first-team regular with zero current-season appearances early in
    /// the season is kept.
    #[test]
    fn first_team_regular_zero_apps_is_kept() {
        let today = Fixture::date(2026, 5, 1);
        let player = Fixture::player(106); // FirstTeamRegular, no apps
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Keep),
            "a first-team regular with no minutes early-season must be kept — saw {:?}",
            decision
        );
    }

    /// A credible rotation player flagged `Unh` over minutes is kept,
    /// not sold — `RotationUseful` is routed to keep.
    #[test]
    fn unhappy_rotation_player_is_kept() {
        let today = Fixture::date(2026, 5, 1);
        let mut player = Fixture::player(102);
        player.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::FirstTeamSquadRotation;
        player.statuses.add(today, PlayerStatusType::Unh);
        player.happiness.factors.playing_time = -12.0;
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Keep),
            "an unhappy rotation player must be kept, not listed — saw {:?}",
            decision
        );
    }

    /// An `Unh` player who has carried the status for 6+ months is put up
    /// for sale — sustained, unresolved unhappiness is a durable sell
    /// signal even for an otherwise-useful squad member.
    #[test]
    fn unhappy_for_six_months_is_listed() {
        let today = Fixture::date(2026, 5, 1);
        let mut player = Fixture::player(103);
        // Unhappy since well over six months ago.
        player
            .statuses
            .add(today - chrono::Duration::days(200), PlayerStatusType::Unh);
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Transfer { ref reason } if reason == "dec_reason_player_unhappy"),
            "an unhappy player past six months must be listed — saw {:?}",
            decision
        );
    }

    /// A player who only recently became `Unh` is NOT listed on
    /// unhappiness alone — even with a deep ambition mismatch on the books,
    /// the manager-talk / loan paths own him until the mood has held for
    /// six months. A useful rotation player is kept.
    #[test]
    fn recently_unhappy_player_is_kept_until_six_months() {
        let today = Fixture::date(2026, 5, 1);
        let mut player = Fixture::player(106);
        player.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::FirstTeamSquadRotation;
        // Unhappy for two months — well short of the six-month listing gate.
        player
            .statuses
            .add(today - chrono::Duration::days(60), PlayerStatusType::Unh);
        player.happiness.factors.ambition_fit = -10.0;
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Keep),
            "a recently-unhappy useful player must be kept until six months — saw {:?}",
            decision
        );
    }

    /// Regression: an explicit `NotNeeded` surplus player is still actioned.
    #[test]
    fn not_needed_surplus_is_still_listed() {
        let today = Fixture::date(2026, 5, 1);
        let mut player = Fixture::player(104);
        player.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            !matches!(decision, ListingDecision::Keep),
            "an explicit NotNeeded surplus player must still be actioned — saw {:?}",
            decision
        );
    }

    /// Regression: a formal transfer request still lists.
    #[test]
    fn requested_player_is_still_listed() {
        let today = Fixture::date(2026, 5, 1);
        let mut player = Fixture::player(105);
        player.statuses.add(today, PlayerStatusType::Req);
        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![player],
        )]);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        let player_ref = &club.teams.teams[0].players.players[0];
        let decision = ListingPass::evaluate_player_listing(
            player_ref,
            &analysis,
            &club,
            today,
            None,
            MarketPresence::default(),
        );
        assert!(
            matches!(decision, ListingDecision::Transfer { ref reason } if reason == "dec_reason_player_requested"),
            "a formal transfer request must still list — saw {:?}",
            decision
        );
    }

    /// Fixtures reproducing the squad shape that sent a top-flight regular
    /// out on loan: a deep, top-heavy senior squad where the "Defender" group
    /// also holds the club's holding midfielders.
    struct TopFlightSquad;

    impl TopFlightSquad {
        /// A senior with the given ability, age and position. Skills carry the
        /// ability so the observable-level classifiers read him correctly;
        /// `current_ability` is stamped to match for the CA-based sweeps.
        fn player(id: u32, ca: u8, age: u8, position: PlayerPositionType) -> Player {
            let attrs = PlayerAttributes {
                current_ability: ca,
                potential_ability: ca,
                current_reputation: 3000,
                home_reputation: 3000,
                ..Default::default()
            };
            let mut contract = PlayerClubContract::new(500_000, Fixture::date(2029, 6, 30));
            contract.squad_status = PlayerSquadStatus::NotYetSet;
            contract.started = Some(Fixture::date(2025, 7, 1));
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("P".into(), format!("{id}")))
                .birth_date(Fixture::date(2026 - age as i32, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ca))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position,
                        level: 20,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(contract))
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, Fixture::date(2026, 1, 1), ca);
            player
        }

        /// The roster, mirroring a real top-flight senior squad: five of the
        /// "defenders" are actually holding midfielders, which is what buries
        /// a genuine centre-back down the position group's ability ranking.
        fn roster() -> Vec<Player> {
            use PlayerPositionType as P;
            [
                (1u32, 136u8, 27u8, P::MidfielderCenter),
                (2, 136, 27, P::DefensiveMidfielder),
                (3, 132, 30, P::MidfielderRight),
                (4, 130, 24, P::Striker),
                (5, 130, 28, P::Striker),
                (6, 128, 25, P::MidfielderRight),
                (7, 128, 29, P::DefensiveMidfielder),
                (8, 128, 26, P::MidfielderLeft),
                (9, 128, 31, P::DefenderCenter),
                (10, 126, 26, P::DefensiveMidfielder),
                (11, 126, 30, P::DefenderCenter),
                (12, 124, 28, P::Goalkeeper),
                (13, 122, 24, P::DefenderCenter),
                (14, 122, 28, P::DefenderRight),
                (16, 120, 26, P::DefensiveMidfielder),
                (17, 120, 32, P::DefenderRight),
                (18, 120, 30, P::MidfielderLeft),
                (19, 120, 23, P::DefenderRight),
                (20, 120, 28, P::DefenderLeft),
                (21, 118, 35, P::Striker),
                (22, 118, 29, P::Goalkeeper),
                (23, 116, 22, P::WingbackRight),
                (24, 116, 30, P::DefenderCenter),
                (25, 114, 25, P::DefenderRight),
                (26, 100, 22, P::MidfielderCenter),
                (27, 94, 39, P::Goalkeeper),
            ]
            .into_iter()
            .map(|(id, ca, age, position)| Self::player(id, ca, age, position))
            .collect()
        }

        /// The squad plus one centre-back who started 22 league games last
        /// season and whom the monthly pass has just labelled `status`. His
        /// ability sits a single point under the squad mean — the razor-thin
        /// margin the numeric surplus trigger reads.
        fn club_with_regular(status: PlayerSquadStatus, ca: u8) -> Club {
            let mut players = Self::roster();
            let mut regular = Self::player(99, ca, 24, PlayerPositionType::DefenderCenter);
            regular.contract.as_mut().unwrap().squad_status = status;
            let stats = PlayerStatistics {
                played: 22,
                ..Default::default()
            };
            regular
                .statistics_history
                .items
                .push(PlayerStatisticsHistoryItem {
                    season: Season::new(2025),
                    team_name: "Main".into(),
                    team_slug: "main".into(),
                    team_reputation: 7600,
                    league_name: "L".into(),
                    league_slug: "l".into(),
                    is_loan: false,
                    transfer_fee: None,
                    statistics: stats,
                    seq_id: 2025,
                });
            players.push(regular);

            let mut team = Fixture::team(10, "main", TeamType::Main, players);
            team.reputation = TeamReputation::new(7600, 7600, 7600);
            Fixture::club(vec![team])
        }
    }

    /// The Litvinov regression, end to end. A centre-back who started 22
    /// league games last season, one ability point below his squad's mean,
    /// freshly relabelled rotation by the monthly CA-rank pass, must not be
    /// loan-listed by the numeric surplus sweep three weeks into the new
    /// season. Before the fix this returned
    /// `Loan { "dec_reason_blocked_top_club" }` — the decision that sent a
    /// Premier League regular to a second-division club.
    #[test]
    fn top_flight_regular_is_not_loan_listed_as_positional_surplus() {
        let today = Fixture::date(2026, 8, 2);
        for status in [
            PlayerSquadStatus::NotYetSet,
            PlayerSquadStatus::FirstTeamSquadRotation,
            PlayerSquadStatus::MainBackupPlayer,
        ] {
            let club = TopFlightSquad::club_with_regular(status.clone(), 119);
            let analysis = ListingPass::analyze_squad_needs(&club, today);
            let player = club.teams.teams[0]
                .players
                .players
                .iter()
                .find(|p| p.id == 99)
                .unwrap();
            let decision = ListingPass::evaluate_player_listing(
                player,
                &analysis,
                &club,
                today,
                None,
                MarketPresence::default(),
            );
            assert!(
                matches!(decision, ListingDecision::Keep),
                "last season's regular must be kept under {:?} — saw {:?}",
                status,
                decision
            );
        }
    }

    /// A three-keeper squad is a normal squad. The old local threshold
    /// (`gk > 2`) called every one of them surplus at goalkeeper, which then
    /// listed any keeper sitting below the squad average.
    #[test]
    fn three_keepers_are_not_a_surplus_position() {
        let today = Fixture::date(2026, 8, 2);
        let club = TopFlightSquad::club_with_regular(PlayerSquadStatus::NotYetSet, 122);
        let analysis = ListingPass::analyze_squad_needs(&club, today);
        assert!(
            !analysis
                .surplus_positions
                .contains(&PlayerPositionType::Goalkeeper),
            "three keepers is normal depth, not surplus — saw {:?}",
            analysis.surplus_positions
        );
    }

    /// Regression guard for the flagged-but-unlisted limbo.
    ///
    /// `is_transfer_listed` blocks contract renewal and coach-agreed
    /// termination. If the depth cap then refuses to create the market row,
    /// the player keeps the flag with nothing behind it: the club has
    /// quietly decided to sell someone it cannot sell, cannot renew and
    /// cannot release, so he runs his deal down with no offers and no exit.
    /// The invariant is that the two always agree — after the listing pass,
    /// nobody still carries the sell intent without a market row.
    #[test]
    fn a_capped_listing_releases_the_sell_intent() {
        let today = Fixture::date(2026, 6, 12);
        // A two-keeper group sits at the minimum the depth cap protects, so
        // the club's decision to sell one of them cannot be honoured.
        let mut keeper = TopFlightSquad::player(201, 100, 29, PlayerPositionType::Goalkeeper);
        keeper.contract.as_mut().unwrap().is_transfer_listed = true;
        let deputy = TopFlightSquad::player(202, 120, 27, PlayerPositionType::Goalkeeper);

        let club = Fixture::club(vec![Fixture::team(
            10,
            "main",
            TeamType::Main,
            vec![keeper, deputy],
        )]);
        let mut country = Fixture::country(club);
        let mut summary = TransferActivitySummary::new();
        ListingPass::list_players_from_pipeline(&mut country, today, &mut summary);

        let rows = country
            .transfer_market
            .listings
            .iter()
            .filter(|l| l.player_id == 201)
            .count();
        let still_flagged = country.clubs[0].teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 201)
            .and_then(|p| p.contract.as_ref())
            .map(|c| c.is_transfer_listed)
            .unwrap_or(false);

        assert!(
            !(still_flagged && rows == 0),
            "sell intent must never outlive its market row: flagged={still_flagged} rows={rows}"
        );
    }
}
