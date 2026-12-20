//! Candidate checks can repeat for the same player, club and day. Count actual
//! negotiations and registrations separately by their identities in the market.
use super::PlacementRequest;
mod review;
#[cfg(feature = "career-census")]
use crate::club::player::happiness::CompletedLoanSpell;
use crate::club::player::mind::objective::Action;
use crate::club::player::mind::objective::loans::LoanPreference;
#[cfg(feature = "career-census")]
use crate::club::player::model::registration::LoanSpellId;
use crate::transfers::pipeline::TransferRequest;
#[cfg(any(feature = "career-census", test))]
use crate::transfers::pipeline::trace::TransferTrace;
#[cfg(feature = "career-census")]
use crate::{Club, Team};
use crate::{Player, PlayerPositionType, TeamType};
use chrono::NaiveDate;
pub use review::{LoanCondition, LoanPhase, LoanReview};
#[cfg(feature = "career-census")]
use std::fmt::Arguments;
#[cfg(any(feature = "career-census", test))]
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum LoanRoute {
    Destination,
    Listed,
    Direct,
    Foreign,
    Broadcast,
    Invitation,
    Listing,
    Settlement,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LoanLook {
    pub date: NaiveDate,
    pub route: LoanRoute,
    pub player: u32,
    pub parent: u32,
    pub borrower: u32,
    pub request: Option<(u32, PlayerPositionType, u8)>,
    pub deal: Option<(u32, u32)>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum LoanCheck {
    Listed,
    SyntheticListing,
    Evaluated,
    Preference,
    ParentHold,
    ExpiredTerm,
    FullSquad,
    ForeignLimit,
    FeeBudget,
    WageBudget,
    NoRole,
    ProjectedRole,
    ParentWeakest,
    BorrowerWeakest,
    ConsentWeakest,
    MoneyWeakest,
    Priced,
    TermsUnavailable,
    ArrivalReserved,
    Offered,
    Opened,
    Agreed,
    DeliveryFailed,
    Unassessed,
    BelowBrief,
    InsufficientMinutes,
    ParentCommitment,
    ParentNeedsPlayer,
    RoleChanged,
    ReservationFailed,
    ParentRightsLost,
}

#[cfg(any(feature = "career-census", test))]
static OBSERVER: OnceLock<fn(LoanLook, LoanCheck)> = OnceLock::new();

#[cfg(feature = "career-census")]
type ReturnObserver = fn(LoanSpellId, &CompletedLoanSpell);
#[cfg(feature = "career-census")]
static RETURNS: OnceLock<ReturnObserver> = OnceLock::new();

#[cfg(feature = "career-census")]
type CampaignObserver = fn(NaiveDate, &Team, &Player, u32, Option<&Team>);
#[cfg(feature = "career-census")]
static CAMPAIGNS: OnceLock<CampaignObserver> = OnceLock::new();

/// One optional trace for joining an actual match to later decisions. Formatting
/// and output stay with the census subscriber, outside the decision path.
#[cfg(feature = "career-census")]
type AccessObserver = fn(Arguments<'_>);
#[cfg(feature = "career-census")]
static ACCESS: OnceLock<AccessObserver> = OnceLock::new();
#[cfg(feature = "career-census")]
static TRACKED: OnceLock<&'static [u32]> = OnceLock::new();

impl LoanLook {
    /// Speculative projections must never emit a check for a call that
    /// doesn't happen, or emit the same check twice.
    pub(super) fn observing(player: u32) -> bool {
        #[cfg(any(feature = "career-census", test))]
        if OBSERVER.get().is_some() || OUTREACH.get().is_some() || TransferTrace::is(player) {
            return true;
        }
        #[cfg(feature = "career-census")]
        if ACCESS.get().is_some() {
            return true;
        }
        let _ = player;
        false
    }

    #[cfg(feature = "career-census")]
    pub fn track(players: &'static [u32]) {
        let _ = TRACKED.set(players);
    }

    #[cfg(feature = "career-census")]
    pub(crate) fn tracked(id: u32) -> bool {
        TRACKED.get().is_some_and(|ids| ids.contains(&id))
    }

    #[cfg(feature = "career-census")]
    pub fn install_access(observer: AccessObserver) -> bool {
        ACCESS.set(observer).is_ok()
    }

    #[cfg(feature = "career-census")]
    pub(crate) fn detail(row: Arguments<'_>) {
        if let Some(record) = ACCESS.get() {
            record(row);
        }
    }

    #[cfg(feature = "career-census")]
    pub fn install_campaigns(observer: CampaignObserver) -> bool {
        CAMPAIGNS.set(observer).is_ok()
    }

    #[cfg(feature = "career-census")]
    pub(crate) fn campaigns(club: &Club, day: NaiveDate) {
        let Some(record) = CAMPAIGNS.get() else {
            return;
        };
        let main = club.teams.main();
        for side in club.teams.iter() {
            for p in side.players.iter() {
                let h = &p.mind.career.history;
                if h.home.trial.is_some() || h.campaign.is_some_and(|c| c.reviewed == Some(day)) {
                    record(day, side, p, p.registration, main);
                }
            }
        }
    }

    #[cfg(feature = "career-census")]
    pub fn install_returns(observer: ReturnObserver) -> bool {
        RETURNS.set(observer).is_ok()
    }

    #[cfg(feature = "career-census")]
    pub(crate) fn returned(id: LoanSpellId, spell: &CompletedLoanSpell) {
        if let Some(observer) = RETURNS.get() {
            observer(id, spell);
        }
    }

    #[cfg(any(feature = "career-census", test))]
    pub fn install(observer: fn(Self, LoanCheck)) -> bool {
        OBSERVER.set(observer).is_ok()
    }

    pub(crate) fn new(
        date: NaiveDate,
        route: LoanRoute,
        player: u32,
        parent: u32,
        borrower: u32,
    ) -> Self {
        Self {
            date,
            route,
            player,
            parent,
            borrower,
            request: None,
            deal: None,
        }
    }

    pub(crate) fn brief(mut self, request: Option<&TransferRequest>) -> Self {
        self.request = request.map(|r| (r.id, r.position, r.min_ability));
        self
    }

    #[inline]
    pub(crate) fn record(self, check: LoanCheck) {
        #[cfg(any(feature = "career-census", test))]
        if TransferTrace::is(self.player) {
            TransferTrace::line(self.player, "loan", format!("{self:?} {check:?}"));
        }
        #[cfg(any(feature = "career-census", test))]
        if let Some(record) = OBSERVER.get() {
            record(self, check);
        }
        #[cfg(not(any(feature = "career-census", test)))]
        let _ = (self, check);
    }

    pub(crate) fn settlement(
        date: NaiveDate,
        market: u32,
        id: u32,
        player: u32,
        parent: u32,
        borrower: u32,
        check: LoanCheck,
    ) {
        Self::new(date, LoanRoute::Settlement, player, parent, borrower)
            .negotiation(market, id, check);
    }

    pub(crate) fn negotiation(mut self, market: u32, id: u32, check: LoanCheck) {
        self.deal = Some((market, id));
        self.record(check);
    }

    pub(crate) fn offer(self, terms: bool, reserve: impl FnOnce() -> bool) -> bool {
        if !terms {
            self.record(LoanCheck::TermsUnavailable);
            return false;
        }
        if !reserve() {
            self.record(LoanCheck::ArrivalReserved);
            return false;
        }
        self.record(LoanCheck::Offered);
        true
    }
}

/// Independent from the compact mask of repeated candidate checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outreach {
    Preference {
        consent: Option<LoanPreference>,
        owner_allows_alternatives: bool,
        position: PlayerPositionType,
        minimum_pct: u8,
        review: NaiveDate,
    },
    Package {
        market: u32,
        fee: u32,
        salary: u32,
        wage: Option<u32>,
        charge: Option<u32>,
        forecast_pct: u8,
        end: NaiveDate,
    },
    Plan {
        squad: TeamType,
        position: PlayerPositionType,
        action: Option<Action>,
        alternative: Option<Action>,
        player_review: Option<NaiveDate>,
        decision: &'static str,
        grounds: &'static str,
        next: Option<NaiveDate>,
    },
    LeadEnded(&'static str),
    Screen {
        position: PlayerPositionType,
        league: u32,
        tier: u8,
    },
    Visit {
        observer: u32,
        assessed: bool,
    },
    Review {
        keeper: bool,
        jobs: usize,
        reason: &'static str,
    },
    Reply(&'static str),
    Quote {
        ordinary: u32,
        extra: u32,
        cap: u32,
        expected: u64,
        net: u64,
    },
    Paid {
        extra: u32,
        debit: i64,
        credit: i64,
    },
}

#[cfg(any(feature = "career-census", test))]
static OUTREACH: OnceLock<fn(LoanLook, Outreach)> = OnceLock::new();

impl LoanLook {
    pub(crate) fn preference(self, request: PlacementRequest) {
        self.outreach(Outreach::Preference {
            consent: request.preference,
            owner_allows_alternatives: request.owner_allows_alternatives,
            position: request.position,
            minimum_pct: (request.minimum * 100.0).round() as u8,
            review: request.review_on,
        });
    }

    pub(crate) fn review(
        day: NaiveDate,
        owner: u32,
        squad: TeamType,
        player: &Player,
        decision: &'static str,
        grounds: &'static str,
        next: Option<NaiveDate>,
    ) {
        #[cfg(any(feature = "career-census", test))]
        if let Some(record) = OUTREACH.get() {
            let aim = player.mind.career.objective;
            record(
                Self::new(day, LoanRoute::Invitation, player.id, owner, 0),
                Outreach::Plan {
                    squad,
                    position: player.position(),
                    action: aim.map(|a| a.action),
                    alternative: aim.and_then(|a| a.fallback),
                    player_review: aim.map(|a| a.review),
                    decision,
                    grounds,
                    next,
                },
            );
        }
        #[cfg(not(any(feature = "career-census", test)))]
        let _ = (day, owner, squad, player, decision, grounds, next);
    }

    pub(crate) fn screen(self, position: PlayerPositionType, division: impl FnOnce() -> (u32, u8)) {
        #[cfg(any(feature = "career-census", test))]
        if let Some(record) = OUTREACH.get() {
            let (league, tier) = division();
            record(
                self,
                Outreach::Screen {
                    position,
                    league,
                    tier,
                },
            );
        }
        #[cfg(not(any(feature = "career-census", test)))]
        let _ = (self, position, division);
    }

    #[cfg(any(feature = "career-census", test))]
    pub fn install_outreach(observer: fn(Self, Outreach)) -> bool {
        OUTREACH.set(observer).is_ok()
    }

    pub(crate) fn outreach(self, event: Outreach) {
        #[cfg(any(feature = "career-census", test))]
        if let Some(record) = OUTREACH.get() {
            record(self, event);
        }
        #[cfg(not(any(feature = "career-census", test)))]
        let _ = event;
    }
}
