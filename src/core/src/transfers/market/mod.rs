//! The market itself: what is for sale, where the money and the players
//! move between countries, and when a registration may be filed.
//!
//! Everything here is market STATE and market GEOGRAPHY. No pass runs from
//! this folder; the tick-time passes live in `pipeline`.

pub mod affinity;
pub mod knowledge;
mod listings;
pub mod map;
pub mod region;
pub mod route;
pub mod window;

use crate::transfers::gate::options::JobBoard;
use crate::transfers::loan::observation::{LoanCheck, LoanLook, LoanRoute};
use crate::transfers::squad::development::DevelopmentMarket;
use crate::transfers::view::club::LoanRegistration;
use crate::transfers::view::player::LoanMarket;
pub use affinity::*;
pub use knowledge::*;
pub use listings::TransferListings;
pub use map::*;
pub use region::*;
pub use route::*;
use std::sync::Arc;
pub use window::*;

use crate::club::player::model::registration::LoanSpellId;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::shared::CurrencyValue;
use crate::transfers::deal::negotiation::{
    NegotiationRejectionReason, NegotiationStatus, TransferNegotiation,
};
use crate::transfers::deal::offer::{ArrivalTerm, PromisedSquadStatus, TransferOffer};
use crate::transfers::deal::pitch::{PitchResponse, RecruitmentPitch};
use crate::transfers::{CompletedTransfer, TransferType};
use crate::{Player, PlayerFieldPositionGroup};
use chrono::Duration;
use chrono::{Datelike, NaiveDate};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::OnceLock;

/// Where to find players who have agreed to arrive on expiry, by destination.
pub(crate) type PreContractSources = FxHashMap<u32, Vec<(u32, u32)>>;

/// A Bosman offer put directly to an employed player. Its decision survives
/// expiry of the original contract, a refusal, and a later change of clubs.
#[derive(Debug, Clone)]
pub struct PreContractContact {
    pub proposed_on: NaiveDate,
    pub player_id: u32,
    pub player_age: u8,
    pub from_club_id: u32,
    pub to_club_id: u32,
    pub opening_id: Option<u32>,
    pub pitch_eligible: bool,
    pub pitch: Option<RecruitmentPitch>,
    pub response: Option<PitchResponse>,
    pub agreed: bool,
    pub annual_wage: u32,
    pub promised_role: Option<PromisedSquadStatus>,
}

/// An accepted free signing awaiting registration from the global pool.
#[derive(Debug, Clone)]
pub(crate) struct PoolArrival {
    pub upfront: f64,
    pub youth_team: Option<u32>,
    pub term: ArrivalTerm,
    pub nationality: u32,
    pub annual_wage: u32,
    pub playing_time: Option<BorrowerPlayingTime>,
    pub fills_group: Option<PlayerFieldPositionGroup>,
    pub request_id: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct TransferMarket {
    pub(crate) jobs: JobBoard,
    pub(crate) loan_market: FxHashMap<u32, Arc<LoanMarket>>,
    pub(crate) development: Option<Arc<DevelopmentMarket>>,
    /// Per-owner changes to the morning's world loan snapshot.
    pub(crate) loan_changes: FxHashMap<u32, FxHashMap<u32, Option<LoanRegistration>>>,
    pub(crate) pool_arrivals: FxHashMap<(u32, u32), PoolArrival>,
    pub(crate) pre_contract_sources: OnceLock<PreContractSources>,
    pub pre_contract_contacts: Vec<PreContractContact>,
    pub listings: TransferListings,
    pub negotiations: FxHashMap<u32, TransferNegotiation>,
    pub transfer_window_open: bool,
    pub transfer_history: Vec<CompletedTransfer>,
    pub next_negotiation_id: u32,
    /// Pending obligations from clauses on completed transfers —
    /// installment payments, performance add-ons (appearances, goals,
    /// promotion), and triggerable bonuses that pay out *after* the
    /// player has moved. Resolved daily via [`Self::settle_due_clauses`]
    /// at country tick time. Empty for clubs that haven't bought
    /// anyone with installment-style deals.
    pub pending_clauses: Vec<PendingTransferClause>,
    /// Cumulative counts of the market's *stories* — the beats that tell a
    /// live market from a procurement queue. Diagnostics only: nothing in
    /// the engine reads them back, and the census in `.dev/transfers` is
    /// their consumer.
    pub story: MarketStoryCounters,
}

/// How often the market did the things a real one does.
///
/// A census can count moves; it cannot see WHY a move looked the way it did.
/// These four say whether the mechanisms that were added actually fire: did
/// anybody fight over a player, did anything close because the clock ran out,
/// did a quiet sell-list entry ever convert, did an agent's phone call ever
/// start a deal. A layer that ships with its counter at zero has not landed,
/// whatever the aggregate move totals say.
#[derive(Debug, Clone, Default)]
pub struct MarketStoryCounters {
    /// Fee agreed on a player who had at least one other live bid.
    pub contested_agreements: u32,
    /// Fee agreed inside the window's last days.
    pub deadline_agreements: u32,
    /// Fee agreed for a player his club had quietly marketed rather than
    /// listed — see [`crate::transfers::AssetLedger`].
    pub sell_list_conversions: u32,
    /// Approaches opened on the agent channel — a player circulated to a
    /// bigger stage rather than a club answering an advertisement.
    pub agent_led_approaches: u32,
}

/// A future financial obligation arising from a clause that fires
/// *after* a player's transfer is complete: a tranche payment, a
/// performance bonus, a promotion top-up. Stored on the buying
/// country's `TransferMarket` (where the buyer lives) so the daily
/// settlement walk only touches the country whose club owes money.
///
/// The trigger model is intentionally simple — each clause carries the
/// information needed to resolve it without re-reading the original
/// `TransferClause` enum. Resolving an installment is a date check;
/// resolving an appearance / goal / promotion bonus is a counter check
/// the caller threads in.
#[derive(Debug, Clone)]
pub struct PendingTransferClause {
    pub is_loan: bool,
    /// Unique id within this market — used for cancellation / debug.
    pub id: u32,
    /// Buying club that owes the future payment.
    pub buying_club_id: u32,
    /// Selling club that receives the payment. Same club id is used
    /// even for installments owed back to the seller: the routing logic
    /// lives in `settle_due_clauses` which credits whichever side the
    /// clause names.
    pub selling_club_id: u32,
    /// Player the obligation tracks. Used by performance triggers to
    /// look up appearances/goals.
    pub player_id: u32,
    /// What the obligation pays for.
    pub trigger: ClauseTrigger,
    /// Per-fire payment amount. Total cost over time = `amount × max_fires`.
    pub amount: f64,
    /// Maximum number of times this clause can pay out before being
    /// retired. Installments cap at the agreed tranche count; one-off
    /// bonuses cap at 1.
    pub max_fires: u8,
    /// How many times the clause has fired so far.
    pub fires_so_far: u8,
    /// Last calendar date on which the clause can still fire. When `None`
    /// the clause has no end date — the `max_fires` cap retires it.
    pub expires_on: Option<NaiveDate>,
    /// Date the underlying transfer executed. Performance triggers count
    /// the player's at-club record from this point — without it, a spell
    /// at the club from years earlier would pre-fire an appearance
    /// milestone written on the new deal. `None` on legacy rows: the
    /// settler then counts the full at-club record.
    pub created_on: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub enum ClauseTrigger {
    /// Fire on a specific calendar date. The settler compares
    /// `today >= scheduled_date` and `fires_so_far < max_fires`.
    Installment { scheduled_date: NaiveDate },
    /// Earned on promotion, awaiting the next global payment run.
    PromotionDue { scheduled_date: NaiveDate },
    /// Fire when the player crosses `target_appearances` total at the
    /// buying club. The settler reads the player's appearance counter
    /// at the buying club and compares.
    AppearanceMilestone { target_appearances: u32 },
    /// Fire when the player crosses `target_goals` total at the buying
    /// club.
    GoalMilestone { target_goals: u32 },
    /// Fire when the buying club gets promoted out of its current
    /// league tier. The settler reads the buying club's league position
    /// at end-of-season.
    Promotion,
}

impl PendingTransferClause {
    /// The clause still has an unpaid obligation under its cap.
    fn has_fire_left(&self) -> bool {
        self.fires_so_far < self.max_fires
    }

    /// Past the last day on which the clause could fire. Open-ended
    /// clauses are retired by the fire cap instead.
    fn expired_on(&self, today: NaiveDate) -> bool {
        self.expires_on.is_some_and(|deadline| today > deadline)
    }
}

#[derive(Debug, Clone)]
pub struct TransferListing {
    pub player_id: u32,
    pub club_id: u32,
    pub team_id: u32,
    pub asking_price: CurrencyValue,
    /// Kept separate from `asking_price` so decay steps have a reference
    /// point and can't drift below a sensible floor.
    pub original_asking_price: CurrencyValue,
    /// The decision recorded when this particular route was advertised.
    pub reason: Option<String>,
    pub listed_date: NaiveDate,
    /// Last date a decay step was applied. Equal to `listed_date` when
    /// freshly created. Used to gate "one decay per week" cadence.
    pub last_decay_date: NaiveDate,
    /// Days this row has been on offer while its country's window was
    /// open — how much of the market has actually seen him, which a
    /// listing's calendar age overstates by every shut month.
    pub exposure_days: u16,
    /// The highest fee the seller turned down for price. The market has
    /// named what it will pay; a board short of patience can take it.
    pub best_rejected_bid: Option<f64>,
    /// The lowest fee the seller's board has agreed to take, set when it
    /// reviews a listing that got through a window unsold.
    pub board_floor: Option<f64>,
    pub listing_type: TransferListingType,
    pub status: TransferListingStatus,
    /// A seller's explicit withdrawal survives a later settlement or rollback on this player.
    withdrawn: bool,
    /// Why this listing exists. Synthetic listings created to back an
    /// unsolicited approach must NOT confer the "player is listed"
    /// acceptance bonus when the negotiation resolver evaluates the
    /// seller's willingness to deal — that bonus is only earned when
    /// the parent club actually advertised the player.
    pub origin: TransferListingOrigin,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TransferListingType {
    Transfer,
    Loan,
    EndOfContract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferListingOrigin {
    /// Selling club listed the player for permanent transfer.
    SellerListed,
    /// He asked to go, by a formal request or a long unhappiness. A sale as
    /// genuine as any while he keeps asking, and it ends when he stops.
    PlayerAsked,
    /// Selling club listed the player for loan-out.
    LoanOutListed,
    /// Contract ran out — listing exists so the player surfaces in the
    /// free-agent market.
    EndOfContract,
    /// Created on-the-fly by the pipeline so a buyer's unsolicited
    /// approach has something to negotiate against. Does not represent
    /// a genuine willingness to sell — must not earn the listed bonus.
    SyntheticUnsolicited,
}

impl TransferListingOrigin {
    /// A permanent sale really on offer, whoever's idea it was.
    pub fn is_genuine_sale(self) -> bool {
        matches!(
            self,
            TransferListingOrigin::SellerListed | TransferListingOrigin::PlayerAsked
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TransferListingStatus {
    Available,
    InNegotiation,
    Completed,
    Cancelled,
}

impl TransferListingStatus {
    /// Still on the market: a seller will hear bids, and talks have not
    /// closed the row. The one definition of an open listing; every
    /// buyer-side walk and every listing reinstate path asks here.
    pub fn is_open(&self) -> bool {
        matches!(
            self,
            TransferListingStatus::Available | TransferListingStatus::InNegotiation
        )
    }
}

impl TransferListing {
    /// A recorded listing decision is specific to its route and publication day.
    pub fn recorded_reason<'a>(&'a self, player: &'a Player) -> Option<&'a str> {
        if player.id != self.player_id || !self.is_seller_advertised() {
            return None;
        }
        if let Some(reason) = self.reason.as_deref() {
            return Some(reason);
        }
        // Older rows can only be matched to a decision on the publication day.
        player
            .decision_history
            .items
            .iter()
            .rev()
            .find(|d| {
                d.date == self.listed_date
                    && match self.listing_type {
                        TransferListingType::Transfer => matches!(
                            d.movement.as_str(),
                            "dec_transfer_listed" | "dec_board_transfer_listed"
                        ),
                        TransferListingType::Loan => matches!(
                            d.movement.as_str(),
                            "dec_loan_listed" | "dec_board_loan_listed"
                        ),
                        TransferListingType::EndOfContract => {
                            d.movement == "dec_free_transfer_listed"
                        }
                    }
            })
            .map(|d| d.decision.as_str())
    }

    /// Only a live advertisement by this owner can carry a renewed search.
    pub(crate) fn available_loan_from(&self, owner: u32) -> bool {
        self.club_id == owner
            && self.status.is_open()
            && self.listing_type == TransferListingType::Loan
            && matches!(
                self.origin,
                TransferListingOrigin::LoanOutListed | TransferListingOrigin::SellerListed
            )
    }

    /// Share of its anchor an unbid listing decays to and no further.
    pub const DECAY_FLOOR: f64 = 0.6;

    pub fn new(
        player_id: u32,
        club_id: u32,
        team_id: u32,
        asking_price: CurrencyValue,
        listed_date: NaiveDate,
        listing_type: TransferListingType,
    ) -> Self {
        let origin = match listing_type {
            TransferListingType::Transfer => TransferListingOrigin::SellerListed,
            TransferListingType::Loan => TransferListingOrigin::LoanOutListed,
            TransferListingType::EndOfContract => TransferListingOrigin::EndOfContract,
        };
        Self::new_with_origin(
            player_id,
            club_id,
            team_id,
            asking_price,
            listed_date,
            listing_type,
            origin,
        )
    }

    /// Build a listing with an explicit origin tag. Used by the
    /// pipeline to mark synthetic listings backing unsolicited bids so
    /// the negotiation resolver doesn't grant them the listed bonus.
    pub fn new_with_origin(
        player_id: u32,
        club_id: u32,
        team_id: u32,
        asking_price: CurrencyValue,
        listed_date: NaiveDate,
        listing_type: TransferListingType,
        origin: TransferListingOrigin,
    ) -> Self {
        TransferListing {
            player_id,
            club_id,
            team_id,
            asking_price: asking_price.clone(),
            original_asking_price: asking_price,
            listed_date,
            reason: None,
            last_decay_date: listed_date,
            exposure_days: 0,
            best_rejected_bid: None,
            board_floor: None,
            listing_type,
            status: TransferListingStatus::Available,
            withdrawn: false,
            origin,
        }
    }

    /// True when this listing reflects a genuine seller-side decision
    /// to part with the player (Lst/Loa or EndOfContract). Synthetic
    /// listings backing unsolicited approaches return false.
    pub fn is_seller_advertised(&self) -> bool {
        !matches!(self.origin, TransferListingOrigin::SyntheticUnsolicited)
    }

    pub(crate) fn defer_withdrawal(&mut self, pending: bool) {
        self.withdrawn = pending;
    }

    pub(crate) fn withdraw(&mut self) {
        self.status = TransferListingStatus::Cancelled;
        self.withdrawn = true;
    }

    /// A permanent sale really on offer, still on the market.
    pub fn is_live_sale(&self) -> bool {
        self.listing_type == TransferListingType::Transfer
            && self.origin.is_genuine_sale()
            && self.status.is_open()
    }
}

impl Default for TransferMarket {
    fn default() -> Self {
        Self::new()
    }
}

impl TransferMarket {
    /// Reserve the outgoing loan on the owning association's registration ledger.
    pub fn open_loan_registration(&mut self, player: &Player) {
        if let Some(loan) = &player.contract_loan
            && let Some(owner) = loan.loan_from_club_id
        {
            self.record_loan_registration(
                owner,
                player.id,
                Some(LoanRegistration::new(player, loan)),
            );
        }
    }

    /// Medical agreement creates the receipt before the move takes place.
    /// Attach only the newly opened registration, including the other market's copy.
    pub(crate) fn link_loan_receipt(&mut self, spell: LoanSpellId) {
        if let Some(row) = self.transfer_history.iter_mut().rev().find(|row| {
            row.player_id == spell.player
                && row.loan_registration.is_none()
                && Some(row.from_club_id) == spell.owner
                && row.to_club_id == spell.borrower
                && Some(row.transfer_date) == spell.started
                && matches!(row.transfer_type, TransferType::Loan(end) if end == spell.expires)
        }) {
            row.loan_registration = Some(spell.registration);
        }
    }

    /// Override the owner's morning entry when an actual loan opens or closes during settlement.
    pub(crate) fn record_loan_registration(
        &mut self,
        owner: u32,
        player: u32,
        loan: Option<LoanRegistration>,
    ) {
        self.loan_changes
            .entry(owner)
            .or_default()
            .insert(player, loan);
    }

    pub(crate) fn incoming_from_pool(
        &self,
        buyer: u32,
        except: u32,
    ) -> impl Iterator<Item = &PoolArrival> {
        self.pool_arrivals
            .iter()
            .filter_map(move |(&(club, player), arrival)| {
                (club == buyer && player != except).then_some(arrival)
            })
    }

    pub(crate) fn incoming_for(
        &self,
        buyer: u32,
        except_player: u32,
    ) -> impl Iterator<Item = &TransferNegotiation> {
        self.negotiations.values().filter(move |talk| {
            talk.buying_club_id == buyer
                && talk.player_id != except_player
                && talk.reserves_arrival()
                && (talk.after_loan.is_none() || talk.delivery_pending())
        })
    }

    pub fn new() -> Self {
        TransferMarket {
            loan_market: FxHashMap::default(),
            development: None,
            jobs: JobBoard::default(),
            loan_changes: FxHashMap::default(),
            pool_arrivals: FxHashMap::default(),
            pre_contract_sources: OnceLock::new(),
            pre_contract_contacts: Vec::new(),
            listings: TransferListings::default(),
            negotiations: FxHashMap::default(),
            transfer_window_open: false,
            transfer_history: Vec::new(),
            next_negotiation_id: 1,
            pending_clauses: Vec::new(),
            story: MarketStoryCounters::default(),
        }
    }

    /// Schedule installment tranches for a permanent transfer fee.
    /// `years` tranches are scheduled one calendar year apart, starting
    /// `1 year` after `start_date`. The total over the schedule equals
    /// `amount` (the *deferred* portion of the headline fee — callers
    /// should subtract the upfront portion before calling).
    pub fn schedule_installments(
        &mut self,
        buying_club_id: u32,
        selling_club_id: u32,
        player_id: u32,
        amount: f64,
        years: u8,
        start_date: NaiveDate,
    ) {
        if years == 0 || amount <= 0.0 {
            return;
        }
        // Both clubs book whole currency units. Distribute the remainder
        // once so rounding each cash date cannot create or erase debt.
        let total = amount.round() as i64;
        let per_tranche = total / i64::from(years);
        let remainder = total % i64::from(years);
        let first_id = self.next_pending_clause_id();
        for (id, i) in (first_id..).zip(1..=years as i32) {
            let target_year = start_date.year() + i;
            let scheduled_date = start_date.with_year(target_year).unwrap_or_else(|| {
                start_date
                    .checked_add_signed(Duration::days(365 * i as i64))
                    .unwrap_or(start_date)
            });
            self.pending_clauses.push(PendingTransferClause {
                is_loan: false,
                id,
                buying_club_id,
                selling_club_id,
                player_id,
                trigger: ClauseTrigger::Installment { scheduled_date },
                amount: (per_tranche + i64::from(i64::from(i) <= remainder)) as f64,
                max_fires: 1,
                fires_so_far: 0,
                expires_on: None,
                created_on: Some(start_date),
            });
        }
    }

    /// Schedule a performance-bonus add-on (appearance/goal milestone)
    /// that fires when the player crosses `threshold` of the named
    /// counter at the buying club. `expires_on` lets the buyer cap the
    /// obligation by a date (e.g. end-of-contract); pass `None` for
    /// open-ended obligations.
    pub fn schedule_performance_addon(
        &mut self,
        buying_club_id: u32,
        selling_club_id: u32,
        player_id: u32,
        trigger: ClauseTrigger,
        amount: f64,
        expires_on: Option<NaiveDate>,
        created_on: NaiveDate,
    ) {
        if amount <= 0.0 {
            return;
        }
        // Performance add-ons fire at most once each — they reward a
        // single milestone crossing.
        let id = self.next_pending_clause_id();
        self.pending_clauses.push(PendingTransferClause {
            is_loan: false,
            id,
            buying_club_id,
            selling_club_id,
            player_id,
            trigger,
            amount,
            max_fires: 1,
            fires_so_far: 0,
            expires_on,
            created_on: Some(created_on),
        });
    }

    /// Drain pending clauses whose calendar trigger has now passed.
    /// Returns the list of due installments so the caller can route
    /// the money through the buying/selling club finances (the market
    /// doesn't hold club references). Drops fully-fired and expired
    /// clauses from the queue as a side effect.
    ///
    /// Performance triggers (appearances/goals/promotion) are NOT
    /// settled here — those need counters that live outside the
    /// market and are handled by [`Self::resolve_performance_clauses`].
    pub fn drain_due_installments(&mut self, today: NaiveDate) -> Vec<PendingTransferClause> {
        self.settle_due_clauses(today, |clause| {
            matches!(
                clause.trigger,
                ClauseTrigger::Installment { scheduled_date }
                    | ClauseTrigger::PromotionDue { scheduled_date } if today >= scheduled_date
            )
        })
    }

    /// Settle performance-triggered add-ons that have crossed their
    /// threshold given the latest counters. Caller supplies a closure
    /// that resolves the player's appearances/goals at the buying club
    /// (the market doesn't carry that state). Returns the list of
    /// triggered clauses so the caller can route the payouts.
    pub fn resolve_performance_clauses<F, G>(
        &mut self,
        today: NaiveDate,
        mut appearance_count: F,
        mut goal_count: G,
    ) -> Vec<PendingTransferClause>
    where
        // (player_id, buying_club_id, clause created_on) -> counter.
        // `created_on` lets the counter source scope the at-club record
        // to the deal the clause belongs to.
        F: FnMut(u32, u32, Option<NaiveDate>) -> Option<u32>,
        G: FnMut(u32, u32, Option<NaiveDate>) -> Option<u32>,
    {
        self.settle_due_clauses(today, |clause| match clause.trigger {
            ClauseTrigger::AppearanceMilestone { target_appearances } => {
                appearance_count(clause.player_id, clause.buying_club_id, clause.created_on)
                    .is_some_and(|apps| apps >= target_appearances)
            }
            ClauseTrigger::GoalMilestone { target_goals } => {
                goal_count(clause.player_id, clause.buying_club_id, clause.created_on)
                    .is_some_and(|goals| goals >= target_goals)
            }
            _ => false,
        })
    }

    /// Trigger promotion add-ons when the buying club has been promoted
    /// — the caller passes in the set of club ids that won promotion at
    /// season end. Cheap O(N) walk over pending clauses; clubs not in
    /// the promoted set leave their clauses untouched.
    pub fn resolve_promotion_clauses(
        &mut self,
        today: NaiveDate,
        promoted_clubs: &[u32],
    ) -> Vec<PendingTransferClause> {
        self.settle_due_clauses(today, |clause| {
            matches!(clause.trigger, ClauseTrigger::Promotion)
                && promoted_clubs.contains(&clause.buying_club_id)
        })
    }

    /// The one settlement walk behind every trigger family: retire
    /// expired rows, fire the ones whose predicate says they are due and
    /// still have a payment left, and requeue the rest. Keeping the
    /// expiry and fire-cap rules here is what stops an installment and an
    /// add-on from disagreeing about when a clause dies.
    fn settle_due_clauses<F>(
        &mut self,
        today: NaiveDate,
        mut is_due: F,
    ) -> Vec<PendingTransferClause>
    where
        F: FnMut(&PendingTransferClause) -> bool,
    {
        let mut settled = Vec::new();
        let mut keep = Vec::with_capacity(self.pending_clauses.len());
        for mut clause in self.pending_clauses.drain(..) {
            if clause.expired_on(today) {
                continue;
            }
            if clause.has_fire_left() && is_due(&clause) {
                clause.fires_so_far = clause.fires_so_far.saturating_add(1);
                settled.push(clause);
            } else {
                keep.push(clause);
            }
        }
        self.pending_clauses = keep;
        settled
    }

    fn next_pending_clause_id(&self) -> u32 {
        self.pending_clauses
            .iter()
            .map(|c| c.id)
            .max()
            .map(|m| m + 1)
            .unwrap_or(1)
    }

    pub fn add_listing(&mut self, listing: TransferListing) {
        if listing.listing_type == TransferListingType::Loan
            && !listing.is_seller_advertised()
            && self.loan_awaits_registration(listing.player_id)
        {
            return;
        }
        // Check for duplicates
        if !self.listings.open().any(|l| {
            l.player_id == listing.player_id
                && l.club_id == listing.club_id
                && l.listing_type == listing.listing_type
                && l.is_seller_advertised() == listing.is_seller_advertised()
        }) {
            if listing.listing_type == TransferListingType::Loan {
                LoanLook::new(
                    listing.listed_date,
                    LoanRoute::Listing,
                    listing.player_id,
                    listing.club_id,
                    0,
                )
                .record(if listing.is_seller_advertised() {
                    LoanCheck::Listed
                } else {
                    LoanCheck::SyntheticListing
                });
            }
            self.listings.push(listing);
        }
    }

    pub fn get_available_listings(&self) -> Vec<&TransferListing> {
        self.listings
            .open()
            .filter(|l| l.status == TransferListingStatus::Available && l.is_seller_advertised())
            .collect()
    }

    /// The fee a seller's board has agreed to take for a man it could not
    /// sell, when it has reviewed him. No seller refuses a bid at or above
    /// it for price.
    pub fn board_floor_for(&self, player_id: u32, club_id: u32) -> Option<f64> {
        self.listings
            .open()
            .filter(|l| l.is_live_sale() && l.player_id == player_id && l.club_id == club_id)
            .find_map(|l| l.board_floor)
    }

    pub fn public_listing(
        &self,
        owner: u32,
        player: u32,
        kind: TransferListingType,
    ) -> Option<&TransferListing> {
        self.listings.open().find(|row| {
            row.club_id == owner
                && row.player_id == player
                && row.listing_type == kind
                && row.is_seller_advertised()
        })
    }

    pub fn get_listing_by_player(&self, player_id: u32) -> Option<&TransferListing> {
        self.listings
            .open()
            .filter(|l| l.player_id == player_id && l.is_seller_advertised())
            .min_by_key(|l| !l.is_live_sale())
    }

    /// Close the player's live listings when he registers.
    pub fn complete_listings_for_player(&mut self, player_id: u32) {
        for listing in self.listings.open_mut() {
            if listing.player_id == player_id {
                listing.status = TransferListingStatus::Completed;
            }
        }
    }

    pub fn start_negotiation(
        &mut self,
        player_id: u32,
        buying_club_id: u32,
        offer: TransferOffer,
        current_date: NaiveDate,
        selling_reputation: f32,
        buying_reputation: f32,
        player_age: u8,
        player_ambition: f32,
    ) -> Option<u32> {
        self.start_for_parent(
            None,
            player_id,
            buying_club_id,
            offer,
            current_date,
            selling_reputation,
            buying_reputation,
            player_age,
            player_ambition,
        )
    }

    /// The winning bid can close its rivals before the world applies the
    /// registration. A stale snapshot must not reopen those talks in between.
    fn loan_awaits_registration(&self, player: u32) -> bool {
        self.negotiations.values().any(|n| {
            n.player_id == player
                && n.is_loan
                && n.status == NegotiationStatus::Accepted
                && n.registration_fee.is_some()
        })
    }

    /// The named owner must have a live loan listing for this proposal.
    pub(crate) fn start_for_parent(
        &mut self,
        target: Option<(u32, bool)>,
        player_id: u32,
        buying_club_id: u32,
        offer: TransferOffer,
        current_date: NaiveDate,
        selling_reputation: f32,
        buying_reputation: f32,
        player_age: u8,
        player_ambition: f32,
    ) -> Option<u32> {
        if self.has_active_negotiation_for(player_id, buying_club_id)
            || self.negotiations.values().any(|n| {
                n.player_id == player_id
                    && n.status == NegotiationStatus::Accepted
                    && n.registration_fee.is_some()
            })
        {
            return None;
        }
        let loan = target.map_or(offer.loan_duration_months.is_some(), |(_, loan)| loan);
        let selected = self
            .listings
            .open_with_ids()
            .filter(|(_, row)| {
                row.player_id == player_id
                    && !row.withdrawn
                    && target.is_none_or(|(owner, _)| row.club_id == owner)
                    && (row.listing_type == TransferListingType::Loan) == loan
            })
            .min_by_key(|(_, row)| !row.is_seller_advertised())
            .map(|(i, _)| i);
        if let Some(listing_index) = selected {
            let listing = &mut self.listings[listing_index];

            // Never negotiate with yourself
            if listing.club_id == buying_club_id {
                return None;
            }

            // Create a negotiation
            let negotiation_id = self.next_negotiation_id;
            self.next_negotiation_id += 1;

            let mut negotiation = TransferNegotiation::new(
                negotiation_id,
                player_id,
                listing_index as u32,
                listing.club_id,
                buying_club_id,
                offer,
                current_date,
                selling_reputation,
                buying_reputation,
                player_age,
                player_ambition,
            );

            negotiation.is_loan = loan;
            listing.status = TransferListingStatus::InNegotiation;

            // Store the negotiation
            self.negotiations.insert(negotiation_id, negotiation);

            Some(negotiation_id)
        } else {
            None
        }
    }

    /// A refreshed loan advert can replace the original row while the parties
    /// continue to negotiate. Never use a sale or a different owner's row.
    pub(crate) fn registration_listing(&self, n: &TransferNegotiation) -> Option<usize> {
        let original = n.listing_id as usize;
        let matches = |row: &TransferListing| {
            row.player_id == n.player_id && row.club_id == n.selling_club_id && row.status.is_open()
        };
        if self.listings.get(original).is_some_and(matches) {
            return Some(original);
        }
        if !n.is_loan {
            return None;
        }
        self.listings.open_with_ids().find_map(|(id, row)| {
            (matches(row) && row.listing_type == TransferListingType::Loan && !row.withdrawn)
                .then_some(id)
        })
    }

    /// Complete an accepted negotiation. A loan must carry the end the
    /// negotiation layer already resolved, so the completed-transfer
    /// record can never disagree with the loan contract.
    pub fn complete_transfer(
        &mut self,
        negotiation_id: u32,
        current_date: NaiveDate,
        player_name: String,
        from_team_name: String,
        to_team_name: String,
        resolved_loan_end: Option<NaiveDate>,
    ) -> Option<CompletedTransfer> {
        if let Some(negotiation) = self.negotiations.get(&negotiation_id) {
            if negotiation.status != NegotiationStatus::Accepted || negotiation.after_loan.is_some()
            {
                return None;
            }
            let loan_end = if negotiation.is_loan {
                resolved_loan_end?
            } else {
                current_date
            };

            let listing_idx = self.registration_listing(negotiation)?;
            let listing = self.listings.get_mut(listing_idx)?;
            listing.status = TransferListingStatus::Completed;
            let from_team_id = listing.team_id;
            let player_id = negotiation.player_id;

            // Use negotiation's is_loan flag (not listing type) since a buying club
            // may approach a Transfer-listed player as a loan or vice versa.
            // The end date is resolved once by the negotiation layer, so
            // this record, the contract and the career ledger all name it.
            let transfer_type = if negotiation.is_loan {
                TransferType::Loan(loan_end)
            } else if listing.listing_type == TransferListingType::EndOfContract {
                TransferType::Free
            } else {
                TransferType::Permanent
            };

            let reason = negotiation.reason.clone();

            let mut completed = CompletedTransfer::new(
                negotiation.player_id,
                player_name,
                negotiation.selling_club_id,
                from_team_id,
                from_team_name,
                negotiation.buying_club_id,
                to_team_name,
                current_date,
                negotiation.current_offer.base_fee.clone(),
                transfer_type,
            )
            .with_reason(reason);
            completed.negotiation_id = Some(negotiation_id);

            self.transfer_history.push(completed.clone());

            // Clear all remaining active negotiations for this player
            self.cancel_negotiations_for_player(player_id, negotiation_id);

            // Cancel all other listings for this player
            for listing in self.listings.open_mut() {
                if listing.player_id == player_id {
                    listing.status = TransferListingStatus::Cancelled;
                }
            }

            Some(completed)
        } else {
            None
        }
    }

    /// Cancel all active negotiations for a player, except the completed
    /// one. Public because the free-agent pool completion path closes a
    /// deal without going through [`Self::complete_transfer`] (the
    /// history row is written by the deferred executor instead) and
    /// still needs the losing bids swept.
    pub fn cancel_negotiations_for_player(&mut self, player_id: u32, except_negotiation_id: u32) {
        for (id, negotiation) in &mut self.negotiations {
            if negotiation.player_id == player_id
                && *id != except_negotiation_id
                && negotiation.status.is_active()
            {
                negotiation.status = NegotiationStatus::Rejected;
            }
        }
    }

    pub fn update(&mut self, current_date: NaiveDate) -> Vec<(u32, u32)> {
        // Stale-listing decay: an Available listing sitting without a bid
        // loses 5% of its asking every 7 days, down to 60% of its anchor —
        // the listing price, or whatever the seller's board last re-set it
        // to. Gives sellers a natural market-clearing signal and keeps
        // listings from sitting forever at an unrealistic price.
        for listing in self.listings.open_mut() {
            if listing.status != TransferListingStatus::Available || !listing.is_live_sale() {
                continue;
            }
            let days_since_decay = (current_date - listing.last_decay_date).num_days();
            if days_since_decay < 7 {
                continue;
            }
            let steps = (days_since_decay / 7) as i32;
            let floor = listing.original_asking_price.amount * TransferListing::DECAY_FLOOR;
            let multiplier = 0.95_f64.powi(steps);
            let decayed = (listing.asking_price.amount * multiplier).max(floor);
            listing.asking_price.amount = decayed;
            listing.last_decay_date = listing
                .last_decay_date
                .checked_add_signed(Duration::days(steps as i64 * 7))
                .unwrap_or(current_date);
        }

        self.record_exposure();
        self.record_rejected_bids();

        // Check for expired negotiations
        let expired_ids: Vec<u32> = self
            .negotiations
            .iter_mut()
            .filter_map(|(id, negotiation)| {
                if negotiation.check_expired(current_date) {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect();

        // Collect (buying_club_id, player_id) for pipeline cleanup
        let mut expired_info: Vec<(u32, u32)> = Vec::new();

        // Update listings for expired negotiations
        for id in expired_ids {
            if let Some((buying_club_id, player_id)) = self
                .negotiations
                .get(&id)
                .map(|n| (n.buying_club_id, n.player_id))
            {
                expired_info.push((buying_club_id, player_id));
                self.reopen_listing_if_no_active_bids(player_id);
            }
        }

        self.prune_resolved_negotiations(current_date);
        self.listings.compact();

        expired_info
    }

    /// Drop long-resolved negotiations so the map stays bounded across a
    /// multi-season save — it was previously insert-only and grew without
    /// limit, leaking memory and slowing every per-player scan that walks it.
    /// Active talks (Pending/Countered) always stay; a resolved entry is kept
    /// a short while (past its overall expiry) for any in-tick reads, then
    /// dropped. Every consumer that reads this map filters to active statuses,
    /// so removing settled rows changes no behaviour.
    fn prune_resolved_negotiations(&mut self, current_date: NaiveDate) {
        const RESOLVED_RETENTION_DAYS: i64 = 30;
        self.negotiations.retain(|_, n| {
            n.reserves_arrival()
                || n.after_loan.as_deref().is_some_and(|p| p.signed.is_some())
                || (current_date - n.expiry_date).num_days() < RESOLVED_RETENTION_DAYS
        });
    }

    /// Restore a seller's listing after an agreed deal failed to EXECUTE
    /// (squad full, lost race, or a route block at the final step). By that
    /// point `complete_transfer` had already flipped his listing to Completed
    /// and cancelled his others; the player is back at his club, so flip the
    /// seller-club listing(s) back to Available and let the market re-engage
    /// rather than leaving him silently absent. Scoped to the selling club so
    /// a stale Completed listing from an unrelated past deal isn't resurrected.
    pub fn reopen_after_failed_execution(&mut self, player_id: u32, selling_club_id: u32) {
        for kind in [
            TransferListingType::Transfer,
            TransferListingType::Loan,
            TransferListingType::EndOfContract,
        ] {
            let latest = self.listings.iter().rposition(|row| {
                row.player_id == player_id
                    && row.club_id == selling_club_id
                    && row.listing_type == kind
                    && row.is_seller_advertised()
            });
            if let Some(id) = latest
                && !self.listings[id].withdrawn
                && !self.listings[id].status.is_open()
            {
                self.listings[id].status = TransferListingStatus::Available;
            }
        }
    }

    /// One more day of the market looking at every live sale — but only
    /// while the window is open; a shut month is not a month of refusals.
    fn record_exposure(&mut self) {
        if !self.transfer_window_open {
            return;
        }
        for listing in self.listings.open_mut().filter(|l| l.is_live_sale()) {
            listing.exposure_days = listing.exposure_days.saturating_add(1);
        }
    }

    /// Fold every bid the seller refused for price into the listing it was
    /// made against. A max over the retained rows, so re-reading a row on
    /// the next day changes nothing and the figure outlives the row.
    fn record_rejected_bids(&mut self) {
        for negotiation in self.negotiations.values().filter(|n| {
            n.status == NegotiationStatus::Rejected
                && !n.is_loan
                && n.rejection_reason == Some(NegotiationRejectionReason::AskingPriceTooHigh)
        }) {
            let bid = negotiation.current_offer.base_fee.amount;
            for listing in self.listings.open_mut().filter(|l| {
                l.is_live_sale()
                    && l.player_id == negotiation.player_id
                    && l.club_id == negotiation.selling_club_id
                    && negotiation.created_date >= l.listed_date
            }) {
                listing.best_rejected_bid =
                    Some(listing.best_rejected_bid.map_or(bid, |b| b.max(bid)));
            }
        }
    }

    pub(crate) fn reopen_listing_if_no_active_bids(&mut self, player_id: u32) {
        for (index, listing) in self.listings.open_with_ids_mut() {
            if listing.player_id != player_id
                || listing.status != TransferListingStatus::InNegotiation
                || self.negotiations.values().any(|n| {
                    n.player_id == player_id
                        && n.listing_id as usize == index
                        && n.reserves_arrival()
                })
            {
                continue;
            }
            if listing.is_seller_advertised() && !listing.withdrawn {
                listing.status = TransferListingStatus::Available;
            } else {
                listing.withdraw();
            }
        }
    }

    pub fn has_active_negotiation_for(&self, player_id: u32, buying_club_id: u32) -> bool {
        self.negotiations.values().any(|n| {
            n.player_id == player_id && n.buying_club_id == buying_club_id && n.reserves_arrival()
        })
    }

    /// How many OTHER clubs are live on this player right now.
    ///
    /// What a bidding war is made of: the offer a buyer opens with, and how
    /// hard it will push later, both read the room. Asked once per approach
    /// so offer construction does not walk the negotiation map twice.
    pub fn active_rival_bids(&self, player_id: u32, excluding_club_id: u32, loan: bool) -> u32 {
        self.negotiations
            .values()
            .filter(|n| {
                n.player_id == player_id
                    && n.buying_club_id != excluding_club_id
                    && n.is_loan == loan
                    && n.after_loan.is_none()
                    && n.status.is_active()
            })
            .count() as u32
    }

    /// Count how many active negotiations a specific club currently has as a buyer.
    pub fn active_negotiation_count_for_club(&self, club_id: u32) -> u32 {
        self.negotiations
            .values()
            .filter(|n| n.buying_club_id == club_id && n.status.is_active())
            .count() as u32
    }

    /// One-pass snapshot of [`Self::active_negotiation_count_for_club`] for
    /// every buying club. For scan passes that only STAGE actions (and so
    /// see a frozen negotiation set), probing this map replaces a linear
    /// negotiation walk per club.
    pub fn active_negotiation_counts(&self) -> FxHashMap<u32, u32> {
        let mut counts: FxHashMap<u32, u32> = FxHashMap::default();
        for n in self.negotiations.values() {
            if n.status.is_active() {
                *counts.entry(n.buying_club_id).or_insert(0) += 1;
            }
        }
        counts
    }

    /// One-pass snapshot of the active `(player_id, buying_club_id)` pairs —
    /// the set form of [`Self::has_active_negotiation_for`], same staged-scan
    /// contract as [`Self::active_negotiation_counts`].
    pub fn active_negotiation_pairs(&self) -> FxHashSet<(u32, u32)> {
        self.negotiations
            .values()
            .filter(|n| n.status.is_active())
            .map(|n| (n.player_id, n.buying_club_id))
            .collect()
    }

    pub fn check_transfer_window(&mut self, is_open: bool) {
        self.transfer_window_open = is_open;

        // Interest, listings, and agreed talks survive closed windows. The
        // window controls when new pipeline activity and registrations happen;
        // it should not erase the market's memory between windows.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::league::{DayMonthPeriod, League, LeagueSettings};
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::offer::PersonalTermsOffer;
    use crate::transfers::loan::LoanTerm;
    use rayon::iter::ParallelIterator;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn money(amount: f64) -> CurrencyValue {
        CurrencyValue {
            amount,
            currency: Currency::Usd,
        }
    }

    fn offer(buyer_id: u32, amount: f64) -> TransferOffer {
        TransferOffer::new(money(amount), buyer_id, d(2026, 7, 1))
    }

    #[test]
    fn archived_listings_keep_their_ids_through_bids_and_failed_registrations() {
        let day = d(2026, 7, 1);
        let mut market = TransferMarket::new();
        let row =
            |id| TransferListing::new(id, 1, 100, money(200.0), day, TransferListingType::Transfer);
        market.listings.extend((1..=6).map(row));
        market.complete_listings_for_player(1);
        market.complete_listings_for_player(3);
        market.listings[4].withdraw();
        market.update(day);
        let snapshot = market.clone();
        assert_eq!(market.listings.par_current().count(), 3);
        let sale = market
            .start_negotiation(4, 2, offer(2, 200.), day, 0.5, 0.4, 24, 0.5)
            .unwrap();
        assert_eq!(market.negotiations[&sale].listing_id, 3);
        market.complete_listings_for_player(2);
        market.update(day);
        market.reopen_after_failed_execution(1, 1);
        market.reopen_after_failed_execution(5, 1);
        assert_eq!(market.listings[0].status, TransferListingStatus::Available);
        assert_eq!(market.listings[4].status, TransferListingStatus::Cancelled);
        assert_eq!(
            snapshot.listings[0].status,
            TransferListingStatus::Completed
        );
        assert_eq!(
            snapshot.listings[1].status,
            TransferListingStatus::Available
        );
        assert_eq!(
            market.registration_listing(&market.negotiations[&sale]),
            Some(3)
        );
        market.listings.push(row(7));
        let active = market
            .listings
            .open()
            .map(|r| r.player_id)
            .collect::<Vec<_>>();
        assert_eq!(active, [1, 4, 6, 7]);
        assert!(market.listings.iter().map(|r| r.player_id).eq(1..=7));
        market.listings[2].status = TransferListingStatus::Available;
        market.update(day);
        assert_eq!(market.listings.par_current().count(), 5);
        assert_eq!(market.listings.open().count(), 5);
        assert!(market.listings.iter_mut().map(|r| r.player_id).eq(1..=7));
        market.update(day);
        assert_eq!(market.listings.par_current().count(), 5);
    }

    #[test]
    fn competing_routes_reopen_by_reference_and_keep_fees_separate() {
        for first in [true, false] {
            for fail_loan in [true, false] {
                let mut m = TransferMarket::new();
                let date = d(2026, 7, 1);
                for loan in [first, !first] {
                    let kind = if loan {
                        TransferListingType::Loan
                    } else {
                        TransferListingType::Transfer
                    };
                    m.add_listing(TransferListing::new(
                        10,
                        1,
                        100,
                        money(if loan { 500.0 } else { 300_000.0 }),
                        date,
                        kind,
                    ));
                }
                let start = |m: &mut TransferMarket, buyer, loan| {
                    m.start_for_parent(
                        Some((1, loan)),
                        10,
                        buyer,
                        offer(buyer, if loan { 500.0 } else { 300_000.0 }),
                        date,
                        0.5,
                        0.5,
                        19,
                        0.5,
                    )
                };
                let sale = start(&mut m, 2, false).unwrap();
                assert!(start(&mut m, 2, true).is_none());
                let loan = start(&mut m, 3, true).unwrap();
                assert_eq!(m.active_rival_bids(10, 2, false), 0);
                assert_eq!(m.active_rival_bids(10, 3, true), 0);
                let (failed, live) = if fail_loan {
                    (loan, sale)
                } else {
                    (sale, loan)
                };
                let failed_row = m.negotiations[&failed].listing_id as usize;
                let live_row = m.negotiations[&live].listing_id as usize;
                m.negotiations.get_mut(&failed).unwrap().reject();
                m.reopen_listing_if_no_active_bids(10);
                assert_eq!(
                    m.listings[failed_row].status,
                    TransferListingStatus::Available
                );
                assert_eq!(
                    m.listings[live_row].status,
                    TransferListingStatus::InNegotiation
                );
                assert!(m.negotiations[&live].status.is_active());
                m.update(date + Duration::days(7));
                assert_eq!(
                    m.public_listing(1, 10, TransferListingType::Loan)
                        .unwrap()
                        .asking_price
                        .amount,
                    500.0
                );
            }
        }
    }

    #[test]
    fn a_private_anchor_cannot_hide_or_replace_a_public_quote() {
        let mut m = TransferMarket::new();
        let date = d(2026, 7, 1);
        m.add_listing(TransferListing::new_with_origin(
            10,
            1,
            100,
            money(90.0),
            date,
            TransferListingType::Transfer,
            TransferListingOrigin::SyntheticUnsolicited,
        ));
        assert!(
            m.public_listing(1, 10, TransferListingType::Transfer)
                .is_none()
        );
        let id = m
            .start_negotiation(10, 2, offer(2, 90.0), date, 0.5, 0.6, 24, 0.5)
            .unwrap();
        m.add_listing(TransferListing::new(
            10,
            1,
            100,
            money(100.0),
            date,
            TransferListingType::Transfer,
        ));
        assert_eq!(m.negotiations[&id].listing_id, 0);
        assert_eq!(
            m.public_listing(1, 10, TransferListingType::Transfer)
                .unwrap()
                .asking_price
                .amount,
            100.0
        );
        assert!(
            m.public_listing(9, 10, TransferListingType::Transfer)
                .is_none()
        );
    }

    #[test]
    fn allows_multiple_buyers_to_bid_for_same_listing() {
        let mut market = TransferMarket::new();
        market.add_listing(TransferListing::new(
            10,
            1,
            100,
            money(1_000_000.0),
            d(2026, 7, 1),
            TransferListingType::Transfer,
        ));

        let first =
            market.start_negotiation(10, 2, offer(2, 850_000.0), d(2026, 7, 1), 0.5, 0.6, 24, 0.5);
        let second =
            market.start_negotiation(10, 3, offer(3, 900_000.0), d(2026, 7, 1), 0.5, 0.7, 24, 0.5);

        assert!(first.is_some());
        assert!(second.is_some());
        assert_eq!(market.negotiations.len(), 2);
        assert_eq!(
            market.listings[0].status,
            TransferListingStatus::InNegotiation
        );
    }

    #[test]
    fn rejects_duplicate_active_bid_from_same_buyer() {
        let mut market = TransferMarket::new();
        market.add_listing(TransferListing::new(
            10,
            1,
            100,
            money(1_000_000.0),
            d(2026, 7, 1),
            TransferListingType::Transfer,
        ));

        assert!(
            market
                .start_negotiation(10, 2, offer(2, 850_000.0), d(2026, 7, 1), 0.5, 0.6, 24, 0.5)
                .is_some()
        );
        assert!(
            market
                .start_negotiation(10, 2, offer(2, 900_000.0), d(2026, 7, 2), 0.5, 0.6, 24, 0.5)
                .is_none()
        );
    }

    #[test]
    fn closing_window_preserves_market_interest() {
        let mut market = TransferMarket::new();
        market.add_listing(TransferListing::new(
            10,
            1,
            100,
            money(1_000_000.0),
            d(2026, 7, 1),
            TransferListingType::Transfer,
        ));
        let negotiation_id = market
            .start_negotiation(10, 2, offer(2, 850_000.0), d(2026, 7, 1), 0.5, 0.6, 24, 0.5)
            .unwrap();

        market.check_transfer_window(false);

        assert_eq!(
            market.listings[0].status,
            TransferListingStatus::InNegotiation
        );
        assert_eq!(
            market.negotiations.get(&negotiation_id).map(|n| &n.status),
            Some(&NegotiationStatus::Pending),
        );
    }

    fn listed_market(asking: f64) -> TransferMarket {
        let mut market = TransferMarket::new();
        market.add_listing(TransferListing::new(
            10,
            1,
            100,
            money(asking),
            d(2026, 7, 1),
            TransferListingType::Transfer,
        ));
        market
    }

    #[test]
    fn exposure_counts_only_open_window_days() {
        let mut market = listed_market(1_000_000.0);
        let mut date = d(2026, 7, 1);
        market.check_transfer_window(true);
        for _ in 0..30 {
            date = date.succ_opt().unwrap();
            market.update(date);
        }
        market.check_transfer_window(false);
        for _ in 0..60 {
            date = date.succ_opt().unwrap();
            market.update(date);
        }
        assert_eq!(market.listings[0].exposure_days, 30);
    }

    #[test]
    fn a_rejected_bid_is_remembered_after_its_row_is_gone() {
        let mut market = listed_market(3_000_000.0);
        for (buyer, bid) in [(2, 1_500_000.0), (3, 2_000_000.0)] {
            let id = market
                .start_negotiation(
                    10,
                    buyer,
                    offer(buyer, bid),
                    d(2026, 7, 2),
                    0.5,
                    0.6,
                    24,
                    0.5,
                )
                .unwrap();
            market
                .negotiations
                .get_mut(&id)
                .unwrap()
                .reject_with_reason(NegotiationRejectionReason::AskingPriceTooHigh);
        }
        market.update(d(2026, 7, 3));
        market.negotiations.clear();
        market.update(d(2026, 7, 4));
        assert_eq!(market.listings[0].best_rejected_bid, Some(2_000_000.0));
    }

    #[test]
    fn a_bid_refused_for_another_reason_names_no_price() {
        let mut market = listed_market(3_000_000.0);
        let id = market
            .start_negotiation(
                10,
                2,
                offer(2, 2_500_000.0),
                d(2026, 7, 2),
                0.5,
                0.6,
                24,
                0.5,
            )
            .unwrap();
        market
            .negotiations
            .get_mut(&id)
            .unwrap()
            .reject_with_reason(NegotiationRejectionReason::MedicalFailed);
        market.update(d(2026, 7, 3));
        assert_eq!(market.listings[0].best_rejected_bid, None);
    }

    #[test]
    fn a_reanchored_listing_decays_from_its_new_anchor() {
        let mut market = listed_market(5_000_000.0);
        let reviewed = d(2026, 9, 1);
        let listing = &mut market.listings[0];
        listing.asking_price = money(1_000_000.0);
        listing.original_asking_price = money(1_000_000.0);
        listing.last_decay_date = reviewed;

        market.update(reviewed + Duration::days(200));

        let asking = market.listings[0].asking_price.amount;
        assert!(
            (asking - 600_000.0).abs() < 1.0,
            "decay must stop at 60% of the new anchor, got {asking}"
        );
    }

    #[test]
    fn only_available_and_in_negotiation_listings_are_open() {
        assert!(TransferListingStatus::Available.is_open());
        assert!(TransferListingStatus::InNegotiation.is_open());
        assert!(!TransferListingStatus::Completed.is_open());
        assert!(!TransferListingStatus::Cancelled.is_open());
    }

    #[test]
    fn a_promotion_clause_fires_only_for_a_promoted_buyer() {
        let mut market = TransferMarket::new();
        market.schedule_performance_addon(
            2,
            1,
            10,
            ClauseTrigger::Promotion,
            500_000.0,
            None,
            d(2026, 7, 1),
        );

        assert!(
            market
                .resolve_promotion_clauses(d(2027, 5, 1), &[3])
                .is_empty()
        );
        assert_eq!(market.pending_clauses.len(), 1);

        let fired = market.resolve_promotion_clauses(d(2027, 5, 25), &[2, 3]);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].fires_so_far, 1);
        assert!(market.pending_clauses.is_empty());
    }

    #[test]
    fn an_expired_clause_never_fires_and_leaves_the_queue() {
        let mut market = TransferMarket::new();
        market.schedule_performance_addon(
            2,
            1,
            10,
            ClauseTrigger::Promotion,
            500_000.0,
            Some(d(2027, 5, 1)),
            d(2026, 7, 1),
        );

        assert!(
            market
                .resolve_promotion_clauses(d(2027, 5, 2), &[2])
                .is_empty()
        );
        assert!(market.pending_clauses.is_empty());
    }

    fn loan_league() -> League {
        let settings = LeagueSettings {
            season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
            season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
            tier: 1,
            promotion_spots: 0,
            relegation_spots: 0,
            league_group: None,
            split_season: false,
        };
        League::new(1, "L".into(), "l".into(), 1, 5_000, settings, false)
    }

    fn accepted_loan() -> (TransferMarket, u32) {
        let mut market = TransferMarket::new();
        market.add_listing(TransferListing::new(
            10,
            1,
            100,
            money(1_000_000.0),
            d(2026, 7, 1),
            TransferListingType::Loan,
        ));
        let id = market
            .start_for_parent(
                Some((1, true)),
                10,
                2,
                offer(2, 850_000.0),
                d(2026, 7, 1),
                0.5,
                0.6,
                24,
                0.5,
            )
            .unwrap();
        let negotiation = market.negotiations.get_mut(&id).unwrap();
        negotiation.is_loan = true;
        negotiation.accept();
        (market, id)
    }

    #[test]
    fn a_reserved_loan_blocks_a_rival_even_on_a_stale_market_snapshot() {
        let (mut market, id) = accepted_loan();
        market.negotiations.get_mut(&id).unwrap().registration_fee = Some(0.0);
        let bid = |market: &mut TransferMarket| {
            market.start_for_parent(
                Some((1, true)),
                10,
                3,
                offer(3, 850_000.0),
                d(2026, 7, 1),
                0.5,
                0.6,
                24,
                0.5,
            )
        };
        assert!(bid(&mut market).is_none());
        assert_eq!(market.negotiations.len(), 1);
        market.negotiations.get_mut(&id).unwrap().reject();
        assert!(bid(&mut market).is_some());
        assert!(bid(&mut market).is_none());
    }

    #[test]
    fn complete_transfer_records_the_resolved_loan_end() {
        let (mut market, id) = accepted_loan();
        let end = d(2027, 5, 31);
        let completed = market
            .complete_transfer(
                id,
                d(2026, 7, 1),
                "Player".into(),
                "Owner".into(),
                "Borrower".into(),
                Some(end),
            )
            .expect("an accepted loan with a resolved end must complete");
        match completed.transfer_type {
            TransferType::Loan(recorded) => assert_eq!(recorded, end),
            other => panic!("expected a loan record, got {other:?}"),
        }
    }

    #[test]
    fn complete_transfer_refuses_a_loan_without_a_resolved_end() {
        let (mut market, id) = accepted_loan();
        assert!(
            market
                .complete_transfer(
                    id,
                    d(2026, 7, 1),
                    "Player".into(),
                    "Owner".into(),
                    "Borrower".into(),
                    None,
                )
                .is_none()
        );
        assert_eq!(
            market.listings[0].status,
            TransferListingStatus::InNegotiation,
            "a refused loan must not close the listing as completed"
        );
    }

    #[test]
    fn an_explicit_personal_terms_end_is_the_resolved_loan_term() {
        let mut offer = offer(2, 850_000.0);
        offer.personal_terms = Some(PersonalTermsOffer {
            loan_end: Some(d(2027, 1, 31)),
            ..Default::default()
        });
        let term = LoanTerm::from_offer(&offer, Some(&loan_league()), d(2026, 7, 1));
        assert_eq!(term.map(|term| term.end), Some(d(2027, 1, 31)));
    }

    #[test]
    fn a_month_only_offer_resolves_its_agreed_months() {
        let offer = offer(2, 850_000.0).with_loan_duration_months(6);
        let term = LoanTerm::from_offer(&offer, Some(&loan_league()), d(2026, 7, 1));
        assert_eq!(term.map(|term| term.end), Some(d(2027, 1, 1)));
    }

    #[test]
    fn an_offer_with_no_term_falls_back_to_one_season() {
        let offer = offer(2, 850_000.0);
        let term = LoanTerm::from_offer(&offer, Some(&loan_league()), d(2026, 7, 1));
        assert_eq!(term.map(|term| term.end), Some(d(2027, 5, 31)));
    }
}
