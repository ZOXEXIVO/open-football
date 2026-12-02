//! Transfer-market telemetry harness.
//!
//! `.dev/simulate` answers "how fast is the world tick"; this answers "is
//! the market alive". It drives the same whole-world daily tick and then
//! walks the resulting world state, reporting the numbers a football
//! analyst would ask for:
//!
//!   * moves per season, split permanent / loan / free, with fee spread
//!   * squad turnover — how much of a squad changes in a year
//!   * the **stuck census**: senior players with zero official
//!     appearances, bucketed by the squad-asset class and squad status
//!     that decide whether any disposal path can touch them
//!   * listing lifecycle, including the `is_transfer_listed`-flag-without
//!     -a-listing-row limbo that blocks renewal *and* the market
//!   * free-agent pool health (reuses the in-core auditor)
//!   * the pursuit census: every file a club holds on another club's
//!     player, by the route that opened it, against standing fit
//!
//! None of this exists in-sim: `TransferActivitySummary` is built and
//! dropped every country every tick, and the free-agent auditor only
//! emits behind `debug!`. Everything here reads public world state, so it
//! measures the shipping pipeline rather than a parallel model of it.
//!
//! Usage:
//!   cargo build --release
//!   ./target/release/dev_transfers [days] [--every N] [--seed S] [--parallel] [--threads N] [--guard-observers] [--help]
//!
//! **A/B arms.** Every volume band in the design is written as "± 10 % of
//! HEAD", and there was no HEAD to compare against: the pre-design commit
//! carries a different harness, and comparing two builds compares two
//! worlds. So one binary produces both sides — set any of these to `1`
//! before a run and the named market arm is disarmed:
//!
//!   * `OF_HOME_REACH_OFF`       — a club sees only what its own scouts
//!     cover; no compatriot reach.
//!   * `OF_COMPATRIOT_SWEEP_OFF` — no Elite / Continental posted-
//!     compatriot sweep.
//!   * `OF_OWNER_MONEY_OFF`      — every owner cheque is zero: wage
//!     subsidy, tier envelopes, fee headroom.
//!   * `OF_GEOGRAPHY_OFF`        — the whole transfer GEOGRAPHY: corridor
//!     affinity on the buy side, the free-agent visibility layer, the scouting
//!     reach prefilter, the loan market's source weighting and the player's own
//!     place familiarity. The baseline arm for the corridor census.
//!   * `OF_LOAN_GUARD_OFF`      — the LOAN ASSET guard and every gate it
//!     re-shaped: destination pricing (weight / carry), the
//!     readiness-continuous level floors, the overqualified-minutes bound, the
//!     renown band on a loan, the seller's refusal and the broadcast cascade
//!     floor. Squad placement, the promotion rules and the label / asset-class
//!     fixes are data identity and stay ON in both arms — a world where a
//!     first-teamer is registered in the U20 is a different world, not a
//!     different policy. The baseline arm for the loan asset census.
//!   * `OF_LOAN_AGREEMENT_OFF`   — the LOAN AGREEMENT: the four continuous
//!     terms (parent willingness, borrower appetite, player consent,
//!     affordability) that replaced the conjunctive gate stack. Disarmed, the
//!     destination funnel is the HEAD cluster again — room, minutes, the
//!     level floors and the guard's verdict, each a hard `continue`. The
//!     baseline arm for every loan volume table.
//!   * `OF_LOAN_ROUTE_OFF`      — the ROUTE half of a loan's geography: the
//!     corridor between the lending league and the borrowing one. Disarmed, a
//!     loan is priced on the player's passport alone, and a J-League club
//!     borrows a Brazilian from Russia as readily as from Brazil. The baseline
//!     arm for the LOAN routes table.
//!   * `OF_LOAN_SLOTS_OFF`       — the borrower's REGISTRATION quota. Disarmed,
//!     a league that counts passports says nothing about how badly a club wants
//!     a loanee, and loans land at clubs already over quota. The baseline arm
//!     for the quota row.
//!   * `OF_LOAN_REACH_OFF`       — the borrower's REACH. Disarmed, the
//!     cross-border scan hands the staged plausibility model no market reach
//!     and `MARKET_REACH_FLOOR` is dead on the loan path, which is what let a
//!     club borrow out of a league it has never dealt with.
//!   * `OF_LOAN_PLACEMENT_OFF`   — the LENDER's half of the geography: the
//!     placement ledger, its day-0 bootstrap and the trust term it puts on the
//!     parent's willingness. Disarmed, a parent is destination-blind. The
//!     baseline arm for the lender-concentration row.
//!   * `OF_LOAN_FAMILIARITY_OFF` — what the PLAYER knows of the place: his
//!     country's export corridor, his diaspora and the language. Disarmed, a
//!     year in a league whose language he does not speak scores exactly what a
//!     year next door scores.
//!   * `OF_CORRIDOR_FLOOR_OFF`   — the corridor FLOOR: a pair a card names
//!     never reads below its own derived prior. Disarmed, a card weight
//!     replaces the prior, and since every weight is normalised by its list's
//!     maximum that inverts the model on two thirds of the pairs any card
//!     names. Moves the PERMANENT market and the free-agent and scouting
//!     layers, not just loans — read `corridor_overlap`, the foreign-share
//!     table and free-agent visibility across it.
//!   * `OF_STANDING_FIT_OFF`     — STANDING FIT: his level, his wage and the
//!     club's market no longer stop a pursuit before it starts. Every route
//!     still reads the gate's one entry, so the arm measures the rule alone.
//!     The baseline arm for the pursuit census.
//!
//! `OF_TRACE_PLAYER=<id>` prints one funnel line per stage for that
//! player, to stderr.
//!
//! Defaults to 400 days — one full season plus both windows, which is the
//! shortest horizon that answers the mobility questions, because the stuck
//! census reads the latest COMPLETED season and a shorter run may not have
//! crossed a season boundary.
//!
//! Budget for it: with the real engine that is roughly an hour and ~10 GB
//! of resident memory. Pass `--every 100` to get interim reports along the
//! way so a run can be cut short and still be worth something — and do NOT
//! pipe stdout through `grep`/`tee` into a file, which block-buffers the
//! whole run into silence; redirect directly instead.

mod guards;
mod membership;
#[path = "../../census/opening.rs"]
mod opening;
#[path = "../../census/pathways.rs"]
mod pathways;
mod recruitment;
mod replacement;
mod report;
#[path = "../../census/run.rs"]
mod run;

use core::club::board::ChairmanAmbition;
use core::club::board::mandate::{MandateExit, MandateOutcome, MandatePurpose};
use core::club::board::ownership::{ClubBenefactor, OwnershipType};
use core::club::player::mind::GoalKind;
use core::club::player::player::TransferRequestReason;
use core::club::player::statistics::StuckCareerScan;
use core::club::player::transfer::MarketStage;
use core::club::player::transfer::{BigStagePull, BigStagePullContext};
use core::club::staff::perception::AbilityEstimator;
use core::club::team::squad::{SquadAssetClass, SquadAssetContext};
use core::country::result::transfers::free::audit::FreeAgentMarketAuditor;
use core::country::result::transfers::free::pricing::FreeAgentMarketCalculator;
use core::transfers::deal::negotiation::{NegotiationRejectionReason, NegotiationStatus};
use core::transfers::gate::PursuitAction;
use core::transfers::gate::appraisal::TermsRefusalCause;
use core::transfers::pipeline::{LoanDestinationPreference, LoanOutReason};
use core::transfers::scouting::recruitment::{
    RecruitmentDecisionType, ScoutMonitoringSource, ScoutMonitoringStatus, ScoutPlayerMonitoring,
};
use core::transfers::squad::plan::BriefTier;
use core::transfers::value::PlayerValuationCalculator;
use core::transfers::{
    AppraisalConfig, BuyerLevelWage, PlayerOfferAppraisal, PlayerStance, ShortlistCandidateStatus,
    WagePower,
};
use core::transfers::{ClubMarketKnowledge, ScoutingRegion};
use core::transfers::{MarketAffinity, MarketAffinityInputs, MoveKind as GeographyMoveKind};
use core::transfers::{
    TransferListingOrigin, TransferListingStatus, TransferListingType, TransferType,
};
use core::utils::DateUtils;
use core::{
    Club, ClubLevelAnchor, ClubPhilosophy, Country, FootballSimulator, LoanSpellVerdict,
    PathwayStage, Person, Player, PlayerFieldPositionGroup, PlayerSquadStatus, PlayerStatusType,
    ReputationLevel, SimulationResult, SimulatorData, TeamType,
};
use database::{DatabaseEntity, DatabaseGenerator, DatabaseLoader};
use opening::OpeningLoans;
use pathways::PathwayCensus as CareerPathwayCensus;
use replacement::ReplacementCensus;
use run::CensusRun;

use chrono::{Datelike, Duration, NaiveDate};
use env_logger::Env;
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env::args;
use std::fmt::Write as _;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::Instant;

/// One full season plus both transfer windows, so a report covers a
/// complete market cycle rather than a single window's activity.
const DEFAULT_DAYS: u32 = 400;

/// Youngest age counted as a senior for the stuck census. Below this a
/// zero-appearance season is normal academy progression, not a symptom.
const SENIOR_AGE: u8 = 20;

// ---------------------------------------------------------------------
// Census structures
// ---------------------------------------------------------------------

/// Where a player sits in the club hierarchy. Splits the squads that owe
/// a player a career (main, senior reserve) from the youth pyramid, since
/// only the former makes a zero-appearance year a market failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum SquadBand {
    Main,
    SeniorReserve,
    Youth,
}

impl SquadBand {
    fn of(team_type: TeamType) -> Self {
        if team_type == TeamType::Main {
            SquadBand::Main
        } else if team_type.is_youth() {
            SquadBand::Youth
        } else {
            SquadBand::SeniorReserve
        }
    }

    fn label(self) -> &'static str {
        match self {
            SquadBand::Main => "main",
            SquadBand::SeniorReserve => "reserve",
            SquadBand::Youth => "youth",
        }
    }
}

/// Counters over every contracted player in the world.
#[derive(Debug, Default)]
struct PlayerCensus {
    total: usize,
    /// Seniors (>= SENIOR_AGE) on a main or senior-reserve squad, not out
    /// on loan — the population the market is supposed to serve.
    senior_servable: usize,
    /// Of `senior_servable`, those with at least one completed season on
    /// record. Only these can be judged for a wasted year.
    senior_judgeable: usize,
    /// Of `senior_judgeable`, those with zero appearances in their most
    /// recent completed season.
    senior_zero_apps: usize,
    /// Appearances in the latest completed season, for the distribution.
    last_season_apps: Vec<u16>,
    /// Live (in-progress season) appearances, as a cross-check that
    /// matches are actually being recorded at all.
    live_apps_nonzero: usize,
    /// Zero-appearance seniors split by the class that gates disposal.
    zero_by_asset_class: HashMap<&'static str, usize>,
    /// …and by their formal squad status.
    zero_by_squad_status: HashMap<&'static str, usize>,
    /// …and by which squad they sit on.
    zero_by_band: HashMap<SquadBand, usize>,
    /// Zero-appearance seniors carrying no availability signal at all —
    /// not listed, not loan-listed, not requested, not unhappy. Nobody is
    /// trying to move these players and they are not asking to move.
    zero_apps_no_availability: usize,
    /// Players whose contract carries `is_transfer_listed` but who have no
    /// live listing row. The latch blocks renewal and coach termination
    /// while the market cannot see them.
    flagged_without_listing: usize,
    /// Players carrying the `Loa` badge with no loan listing row.
    loan_badge_without_listing: usize,
    /// Availability statuses across the whole contracted population.
    status_counts: HashMap<&'static str, usize>,
    /// Contracts inside their final 12 months, by whether the club still
    /// has any market action live on them.
    expiring_12m: usize,
    expiring_12m_unlisted: usize,

    // ── Big-stage ambition ────────────────────────────────────────────
    /// Seniors whose big-stage pull has reached each of the three tiers.
    /// The silent tier should be much the largest: most good players in a
    /// sub-elite league would listen, few agitate, fewer still demand.
    stage_inclined: usize,
    stage_mood: usize,
    stage_requesting: usize,
    /// Inclined players by the reputation band of the league they are in,
    /// so an inspection can tell "the mid-tier leagues are restless" from
    /// "everybody everywhere wants out".
    stage_inclined_by_league_band: HashMap<&'static str, usize>,

    // ── Parked primes ─────────────────────────────────────────────────
    /// Players at/over `PARKED_PRIME_AGE` sitting on a B / Second /
    /// Reserve squad. This is the population the reserve trap used to
    /// hold indefinitely.
    parked_prime: usize,
    /// Of those, how many carry any market signal at all — the share the
    /// club or the player is actually trying to resolve.
    parked_prime_with_availability: usize,
}

/// Age from which a senior reserve squad has stopped being development.
/// Mirrors the club-side resolution pass.
const PARKED_PRIME_AGE: u8 = 24;

/// Tier bars, mirrored from [`core::BigStagePullConfig`] defaults so the
/// harness reports the same three tiers the simulation acts on.
const STAGE_INCLINED_BAR: f32 = 0.22;
const STAGE_MOOD_BAR: f32 = 0.40;

/// The exporter bands — the leagues a standout is supposed to be bought
/// OUT of. Turkey, Portugal, the Netherlands, Belgium, Russia, Brazil and
/// Argentina all sit inside this window.
const STANDOUT_LEAGUE_MIN: u16 = 5_500;
const STANDOUT_LEAGUE_MAX: u16 = 8_499;
/// Age window of the classic step-up move, measured off the real market
/// (Ünder 20, Yazıcı 22, Kadıoğlu 24, Aktürkoğlu 25, Tosun 26).
const STANDOUT_AGE_MIN: u8 = 21;
const STANDOUT_AGE_MAX: u8 = 27;
/// `BigStagePull::standing` at or above which a player reads as a genuine
/// standout for his league rather than merely a starter in it.
const STANDOUT_STANDING_BAR: f32 = 0.6;

/// Coarse league-strength label for the ambition breakdown.
fn league_band(reputation: u16) -> &'static str {
    match reputation {
        r if r >= 8_500 => "elite 8500+",
        r if r >= 7_000 => "strong 7000-8499",
        r if r >= 5_500 => "mid 5500-6999",
        r if r >= 4_000 => "modest 4000-5499",
        0 => "unknown",
        _ => "weak <4000",
    }
}

/// Moves recorded in `transfer_market.transfer_history`, deduplicated
/// across countries (a cross-border move is written on both sides).
#[derive(Debug, Default)]
struct MoveCensus {
    permanent: usize,
    loan: usize,
    free: usize,
    /// Permanent-move fees, for the spread.
    fees: Vec<f64>,
    /// Distinct (season, club) pairs seen, for turnover.
    per_club_in: HashMap<(u16, u32), usize>,
    per_club_out: HashMap<(u16, u32), usize>,
    by_season: HashMap<u16, (usize, usize, usize)>,
}

/// Live listing rows, by type and status.
#[derive(Debug, Default)]
struct ListingCensus {
    available_transfer: usize,
    available_loan: usize,
    in_negotiation: usize,
    synthetic: usize,
    /// Age in days of `Available` seller-advertised rows.
    ages: Vec<i64>,
}

/// Who lends to whom, and how repetitively.
///
/// The market can post healthy loan *volume* and still be a fixed
/// permutation underneath — the same parent sending its prospects to the
/// same borrower every window, because the pipeline chose destinations with
/// an argmax over a number that barely moves. Volume alone cannot see that;
/// these counters can.
#[derive(Debug, Default)]
struct LoanFlowCensus {
    /// Loans out per (parent, borrower) pair.
    pairs: HashMap<(u32, u32), usize>,
    /// Total loans out per parent club.
    per_parent: HashMap<u32, usize>,
    /// Total loans in per borrowing club.
    per_borrower: HashMap<u32, usize>,
}

impl LoanFlowCensus {
    /// Parents that lent at least this often are the ones whose habits are
    /// worth reading — below it, "all my loans went to one club" is small
    /// numbers rather than a pattern.
    const MIN_LOANS_FOR_HABIT: usize = 3;

    fn record(&mut self, from_club_id: u32, to_club_id: u32) {
        *self.pairs.entry((from_club_id, to_club_id)).or_insert(0) += 1;
        *self.per_parent.entry(from_club_id).or_insert(0) += 1;
        *self.per_borrower.entry(to_club_id).or_insert(0) += 1;
    }

    /// Mean share of a lending club's loans that landed at its single
    /// most-used destination, over parents past [`Self::MIN_LOANS_FOR_HABIT`].
    /// 1.0 means every such parent used exactly one borrower; the lower the
    /// better, floored by how many plausible destinations actually exist.
    fn mean_top_destination_share(&self) -> f64 {
        let mut shares = Vec::new();
        for (parent, total) in &self.per_parent {
            if *total < Self::MIN_LOANS_FOR_HABIT {
                continue;
            }
            let top = self
                .pairs
                .iter()
                .filter(|((from, _), _)| from == parent)
                .map(|(_, n)| *n)
                .max()
                .unwrap_or(0);
            shares.push(top as f64 / *total as f64);
        }
        if shares.is_empty() {
            return 0.0;
        }
        shares.iter().sum::<f64>() / shares.len() as f64
    }

    /// Mean number of distinct destinations used by those same parents.
    fn mean_distinct_destinations(&self) -> f64 {
        let mut counts = Vec::new();
        for (parent, total) in &self.per_parent {
            if *total < Self::MIN_LOANS_FOR_HABIT {
                continue;
            }
            counts.push(self.pairs.keys().filter(|(from, _)| from == parent).count() as f64);
        }
        if counts.is_empty() {
            return 0.0;
        }
        counts.iter().sum::<f64>() / counts.len() as f64
    }

    /// Pairs that repeated at least `n` times — the literal "this club keeps
    /// taking that club's players" reading.
    fn pairs_repeating(&self, n: usize) -> usize {
        self.pairs.values().filter(|c| **c >= n).count()
    }

    /// Share of all loans absorbed by the single busiest borrower in the
    /// world. A market with one universal destination shows up here.
    fn busiest_borrower_share(&self) -> f64 {
        let total: usize = self.per_borrower.values().sum();
        if total == 0 {
            return 0.0;
        }
        self.per_borrower.values().copied().max().unwrap_or(0) as f64 / total as f64
    }
}

/// What the career-pathway campaign actually claims, counted.
///
/// Volume alone says nothing about it: a market can post the same number
/// of loans while sending only teenagers, only from giants, and never
/// reading what the spell was worth. These are the rows §5 of the brief
/// asks for — who lends, who borrows, how far down, at what age, and
/// what a club does with a man when he comes back.
#[derive(Debug, Default)]
struct PathwayCensus {
    /// Loans out and in, keyed by the band of the league the club plays
    /// in — the same ladder every other flow row in this harness uses.
    out_by_band: HashMap<&'static str, usize>,
    in_by_band: HashMap<&'static str, usize>,
    /// Club-seasons observed per band, so the rows above read per
    /// club-season rather than as a raw total.
    club_seasons_by_band: HashMap<&'static str, usize>,
    /// Loans whose lender plays in a league worth more than
    /// [`Self::DEEP_DROP`] times the borrower's.
    deep_drops: usize,
    loans_with_leagues: usize,
    /// Loanee ages at the moment the spell started.
    loanees_young: usize,
    loanees_old: usize,
    loanees_aged: usize,
    /// What the club did with a returnee, by what the spell was worth.
    good_returns: usize,
    good_returns_promoted: usize,
    poor_returns: usize,
    poor_returns_moved_on: usize,
    /// Seniors carrying a live arc, and which one.
    seniors: usize,
    seniors_with_plan: usize,
    arcs: HashMap<&'static str, usize>,
    /// Stages the clubs of the world have their players on.
    stages: HashMap<&'static str, usize>,
    /// What the clubs of the world are FOR.
    philosophies: HashMap<&'static str, usize>,
    develop_and_sell_club_seasons: usize,
    sell_at_peak_sales: usize,
}

impl PathwayCensus {
    /// League-reputation ratio at which a loan is a genuine drop in
    /// level rather than a move between peers.
    const DEEP_DROP: f32 = 1.5;
    /// The two ends of the age distribution the brief reads.
    const YOUNG: u8 = 23;
    const OLD: u8 = 28;
    /// Days a club has to act on what a spell was worth before the
    /// census reads it as not having acted.
    const PROMOTED_WITHIN_DAYS: i64 = 180;
    const MOVED_ON_WITHIN_DAYS: i64 = 90;

    fn share(part: usize, whole: usize) -> f64 {
        if whole == 0 {
            return 0.0;
        }
        part as f64 / whole as f64
    }

    /// What a club did with a returnee, by what his spell was worth.
    fn record_return(
        &mut self,
        verdict: Option<LoanSpellVerdict>,
        stage: PathwayStage,
        days_since_stage: i64,
    ) {
        let Some(verdict) = verdict else {
            return;
        };
        if verdict.is_positive() {
            self.good_returns += 1;
            if stage.is_first_team() && days_since_stage <= Self::PROMOTED_WITHIN_DAYS {
                self.good_returns_promoted += 1;
            }
            return;
        }
        if matches!(
            verdict,
            LoanSpellVerdict::Peripheral | LoanSpellVerdict::Struggled
        ) {
            self.poor_returns += 1;
            let acted = matches!(stage, PathwayStage::LoanOut) || stage.is_terminal();
            if acted && days_since_stage <= Self::MOVED_ON_WITHIN_DAYS {
                self.poor_returns_moved_on += 1;
            }
        }
    }

    /// One executed loan, read from both ends.
    fn record_loan(&mut self, from: Option<&ClubFacts>, to: Option<&ClubFacts>, age: Option<u8>) {
        if let Some(from) = from {
            *self.out_by_band.entry(from.band()).or_insert(0) += 1;
        }
        if let Some(to) = to {
            *self.in_by_band.entry(to.band()).or_insert(0) += 1;
        }
        if let (Some(from), Some(to)) = (from, to)
            && from.league_reputation > 0
            && to.league_reputation > 0
        {
            self.loans_with_leagues += 1;
            if from.league_reputation as f32 > to.league_reputation as f32 * Self::DEEP_DROP {
                self.deep_drops += 1;
            }
        }
        if let Some(age) = age {
            self.loanees_aged += 1;
            if age <= Self::YOUNG {
                self.loanees_young += 1;
            }
            if age >= Self::OLD {
                self.loanees_old += 1;
            }
        }
    }

    fn per_club_season(&self, counts: &HashMap<&'static str, usize>, band: &str) -> f64 {
        let seasons = self.club_seasons_by_band.get(band).copied().unwrap_or(0);
        Self::share(counts.get(band).copied().unwrap_or(0), seasons)
    }
}

// ---------------------------------------------------------------------
// Springboard census
// ---------------------------------------------------------------------

/// What the world knows about one club, resolved once so the move walk and
/// the cohort walk can both ask questions about clubs that live in a
/// different country from the row they are reading.
#[derive(Debug, Clone)]
struct ClubFacts {
    name: String,
    country_id: u32,
    /// Main-team league reputation, 0..10000. Zero when the club has no
    /// registered senior league.
    league_reputation: u16,
    league_id: Option<u32>,
    league_name: String,
    /// Annualised trailing income — never the raw trailing sum (memory
    /// `club_finance_fm_rebuild`).
    annual_income: i64,
    balance: i64,
    transfer_budget: f64,
}

impl ClubFacts {
    fn band(&self) -> &'static str {
        league_band(self.league_reputation)
    }
}

/// Ordered strength of the league bands, so "moved up a band" is a
/// comparison rather than a table of special cases.
struct BandLadder;

impl BandLadder {
    /// Rungs, weakest first. `league_band` returns one of these labels.
    const RUNGS: [&'static str; 6] = [
        "unknown",
        "weak <4000",
        "modest 4000-5499",
        "mid 5500-6999",
        "strong 7000-8499",
        "elite 8500+",
    ];

    fn rung(label: &str) -> usize {
        Self::RUNGS.iter().position(|r| *r == label).unwrap_or(0)
    }

    /// True when `to` sits strictly above `from`. "unknown" never counts as
    /// a step in either direction — it is missing data, not a weak league.
    fn is_step_up(from: &str, to: &str) -> bool {
        if from == "unknown" || to == "unknown" {
            return false;
        }
        Self::rung(to) > Self::rung(from)
    }
}

/// One permanent move, reduced to the facts the flow matrix needs.
#[derive(Debug, Clone)]
struct FlowMove {
    season: u16,
    from_band: &'static str,
    to_band: &'static str,
    fee: f64,
    age: Option<u8>,
    /// Fee ÷ the SELLING club's annual income — the number that actually
    /// decides these deals in real life.
    fee_over_seller_income: Option<f64>,
    /// The selling club's league, for the exporter-drain table.
    from_league: Option<(u32, String)>,
    /// True when the two clubs sit in different countries. The springboard
    /// is a CROSS-BORDER phenomenon, and a domestic promotion between
    /// bands is a different market; counting them together would let a
    /// healthy domestic ladder hide a border that nothing crosses.
    cross_border: bool,
}

/// Permanent moves bucketed by `(from band → to band)`, the two-cell
/// question this whole campaign turns on: `strong → elite` and
/// `mid → elite/strong`.
#[derive(Debug, Default)]
struct FlowMatrix {
    moves: Vec<FlowMove>,
    /// Distinct seasons seen, so per-season rates are honest.
    seasons: HashSet<u16>,
}

impl FlowMatrix {
    /// Age band of the classic step-up move — the population the calibration
    /// targets are written against.
    const STEP_UP_AGE_MIN: u8 = 21;
    const STEP_UP_AGE_MAX: u8 = 27;

    fn record(&mut self, m: FlowMove) {
        self.seasons.insert(m.season);
        self.moves.push(m);
    }

    fn season_count(&self) -> usize {
        self.seasons.len().max(1)
    }

    /// Every move from a named band to a named band.
    fn cell(&self, from: &str, to: &str) -> Vec<&FlowMove> {
        self.moves
            .iter()
            .filter(|m| m.from_band == from && m.to_band == to)
            .collect()
    }

    /// Step-up moves by a player inside the classic age window, out of the
    /// exporter bands. The cohort the targets are about.
    fn step_ups(&self) -> Vec<&FlowMove> {
        self.moves
            .iter()
            .filter(|m| {
                BandLadder::is_step_up(m.from_band, m.to_band)
                    && m.age.is_none_or(|a| {
                        (Self::STEP_UP_AGE_MIN..=Self::STEP_UP_AGE_MAX).contains(&a)
                    })
            })
            .collect()
    }
}

/// The population the springboard is supposed to serve: a standout in a
/// sub-elite league, young enough to be bought, playing senior football.
#[derive(Debug, Default)]
struct StandoutCohort {
    /// Cohort size.
    total: usize,
    /// Of those, how many at least one club in ANOTHER country is actively
    /// carrying on its books — a monitoring row, a standing recommendation,
    /// a shortlist place or a live negotiation. This is the funnel's first
    /// stage made visible: before this work, a contented standout abroad
    /// generated none of the four.
    with_foreign_file: usize,
    /// …and how many have a live cross-border negotiation right now.
    with_live_foreign_bid: usize,
    /// Ages, for the distribution.
    ages: Vec<u8>,
    /// Cohort members per exporter league, so the drain table can report a
    /// rate rather than a raw count.
    per_league: HashMap<u32, (String, usize)>,
}

/// Balance-sheet hoarding — money that is never spendable is a finance leak
/// of its own, and the budget ceiling is the thing that decides whether it
/// ever reaches the market.
#[derive(Debug, Clone)]
struct HoardRow {
    name: String,
    balance: i64,
    annual_income: i64,
    transfer_budget: f64,
    /// Fees paid for players signed in the most recent recorded season.
    gross_spend: f64,
}

/// The live-market instruments: what the seven planning / knowledge /
/// pricing layers actually produced, as distinct from how many players
/// moved.
///
/// Move totals alone cannot tell a market from a procurement queue — a
/// queue that processes the same requests faster posts the same totals.
/// These read the state the new layers write: whether clubs are planning at
/// all, whether their boards diverge, whether anything was quietly for sale,
/// and whether the price of money moved.
#[derive(Debug, Default)]
struct LiveMarketCensus {
    /// Clubs carrying a written recruitment brief, and the tier mix of the
    /// slots on them.
    clubs_with_brief: usize,
    briefed_slots: usize,
    tier_a: usize,
    tier_b: usize,
    tier_c: usize,
    /// Money slack recorded on each brief — the axis the appetite runs on.
    money_slack: Vec<f32>,
    /// Watchlist depth per club, and the names the biggest clubs carry, so
    /// the herd failure mode is measurable.
    watchlist_sizes: Vec<usize>,
    /// (club reputation, set of watched player ids) for the top clubs.
    top_club_boards: Vec<(u16, HashSet<u32>)>,
    /// Sell-list depth per club, and how many entries are marketed.
    sell_list_sizes: Vec<usize>,
    marketed_players: usize,
    /// Senior squad sizes against the board's registered cap.
    squad_sizes: Vec<usize>,
    squads_over_cap: usize,
    /// Registered-foreigner violations against the country's own rules —
    /// the P5 acceptance metric, which must be zero.
    regulation_violations: usize,
    /// Price level per country, keyed by name.
    price_levels: Vec<(String, f32)>,
    /// Cumulative story counters, summed across countries.
    contested_agreements: u32,
    deadline_agreements: u32,
    sell_list_conversions: u32,
    agent_led_approaches: u32,
    /// Gross fee spend per league in the most recent recorded season.
    gross_spend_by_league: HashMap<u32, (String, f64)>,
    /// Ages at fee moves of at least ten million.
    big_move_ages: Vec<u8>,
}

impl LiveMarketCensus {
    /// How many of the biggest clubs' boards to compare for overlap. Twenty
    /// is the P2 acceptance cohort.
    const OVERLAP_CLUBS: usize = 20;
    /// Fee at which a move is a headline one — the band whose median age
    /// the real market reports at about 24.
    const BIG_MOVE_FEE: f64 = 10_000_000.0;

    /// Mean pairwise overlap between the top clubs' watchlists, as a share
    /// of the smaller board. The herd failure mode is this number going up:
    /// if every rich club watches the same eight names the market is one
    /// auction and the losers buy nothing.
    fn board_overlap(&self) -> Option<f64> {
        let mut boards: Vec<&HashSet<u32>> = self
            .top_club_boards
            .iter()
            .filter(|(_, b)| !b.is_empty())
            .map(|(_, b)| b)
            .collect();
        if boards.len() < 2 {
            return None;
        }
        boards.truncate(Self::OVERLAP_CLUBS);
        let mut total = 0.0;
        let mut pairs = 0usize;
        for i in 0..boards.len() {
            for j in (i + 1)..boards.len() {
                let shared = boards[i].intersection(boards[j]).count() as f64;
                let smaller = boards[i].len().min(boards[j].len()) as f64;
                if smaller > 0.0 {
                    total += shared / smaller;
                    pairs += 1;
                }
            }
        }
        (pairs > 0).then(|| total / pairs as f64)
    }
}

#[derive(Debug, Default)]
struct MarketReport {
    players: PlayerCensus,
    moves: MoveCensus,
    listings: ListingCensus,
    loan_flow: LoanFlowCensus,
    flow: FlowMatrix,
    cohort: StandoutCohort,
    hoard: Vec<HoardRow>,
    live_negotiations: usize,
    clubs: usize,
    free_agents: usize,
    live: LiveMarketCensus,
    pathway: PathwayCensus,
}

// ---------------------------------------------------------------------
// Collection
// ---------------------------------------------------------------------

/// Every club resolved once, birth dates by player, and watchers by player.
type WorldIndex = (
    HashMap<u32, ClubFacts>,
    HashMap<u32, NaiveDate>,
    HashMap<u32, HashSet<u32>>,
);

struct MarketCensus;

impl MarketCensus {
    /// Official appearances in the *current* (in-progress) season, read
    /// off the live counters.
    fn live_apps(player: &Player) -> u16 {
        player.statistics.played
            + player.statistics.played_subs
            + player.cup_statistics.played
            + player.cup_statistics.played_subs
    }

    /// Official appearances in the player's most recent **completed**
    /// season, read off the canonical ledger.
    ///
    /// The live counters are drained into the ledger at season rollover,
    /// so a census sampled just after a rollover would score every player
    /// in the world at zero. Reading the ledger's newest season instead
    /// asks the question the stalled-career logic itself asks — "did he
    /// play last year" — and is stable wherever in the calendar the
    /// sample lands. `None` for a player with no completed season yet
    /// (a first-year academy graduate), who is not a market failure.
    fn last_season_apps(player: &Player) -> Option<(u16, u16)> {
        let ledger = &player.statistics_history.season_ledger;
        let newest = ledger
            .iter()
            .filter(|e| e.competition_kind.counts_toward_career_history())
            .map(|e| e.season_start_year)
            .max()?;
        let apps: u16 = ledger
            .iter()
            .filter(|e| {
                e.season_start_year == newest && e.competition_kind.counts_toward_career_history()
            })
            .map(|e| e.statistics.played + e.statistics.played_subs)
            .sum();
        Some((newest, apps))
    }

    fn squad_status_label(status: &PlayerSquadStatus) -> &'static str {
        match status {
            PlayerSquadStatus::Invalid => "invalid",
            PlayerSquadStatus::NotYetSet => "not_yet_set",
            PlayerSquadStatus::KeyPlayer => "key_player",
            PlayerSquadStatus::FirstTeamRegular => "first_team_regular",
            PlayerSquadStatus::FirstTeamSquadRotation => "rotation",
            PlayerSquadStatus::MainBackupPlayer => "backup",
            PlayerSquadStatus::HotProspectForTheFuture => "hot_prospect",
            PlayerSquadStatus::DecentYoungster => "decent_youngster",
            PlayerSquadStatus::NotNeeded => "not_needed",
            PlayerSquadStatus::SquadStatusCount => "count",
        }
    }

    /// Resolve every club in the world once, plus the two cross-country
    /// indexes the springboard census needs.
    ///
    /// A transfer-history row names two club ids and nothing else, and the
    /// clubs it names routinely live in different countries from the row.
    /// Without a world-wide index, "did this move go up a band?" and "what
    /// was the fee worth to the seller?" are unanswerable — which is why
    /// the report could count moves and say nothing about direction.
    fn world_index(data: &SimulatorData, date: NaiveDate) -> WorldIndex {
        let mut clubs: HashMap<u32, ClubFacts> = HashMap::new();
        let mut birth_dates: HashMap<u32, NaiveDate> = HashMap::new();
        // player_id → the country ids of clubs carrying him on their books.
        let mut watchers: HashMap<u32, HashSet<u32>> = HashMap::new();

        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    let league = club
                        .teams
                        .main()
                        .and_then(|t| t.league_id)
                        .and_then(|lid| country.leagues.leagues.iter().find(|l| l.id == lid));
                    clubs.insert(
                        club.id,
                        ClubFacts {
                            name: club.name.clone(),
                            country_id: country.id,
                            league_reputation: league.map(|l| l.reputation).unwrap_or(0),
                            league_id: league.map(|l| l.id),
                            league_name: league
                                .map(|l| l.name.clone())
                                .unwrap_or_else(|| "—".to_string()),
                            annual_income: club.finance.estimated_annual_income(date),
                            balance: club.finance.balance.balance,
                            transfer_budget: club
                                .finance
                                .transfer_budget
                                .as_ref()
                                .map(|b| b.amount)
                                .unwrap_or(0.0),
                        },
                    );

                    // Everything this club is carrying on another player.
                    let plan = &club.transfer_plan;
                    let watched = plan
                        .scout_monitoring
                        .iter()
                        .map(|m| m.player_id)
                        .chain(plan.staff_recommendations.iter().map(|r| r.player_id))
                        .chain(
                            plan.shortlists
                                .iter()
                                .flat_map(|s| s.candidates.iter().map(|c| c.player_id)),
                        );
                    for player_id in watched {
                        watchers.entry(player_id).or_default().insert(country.id);
                    }

                    for team in &club.teams.teams {
                        for player in team.players.iter() {
                            birth_dates.insert(player.id, player.birth_date);
                        }
                    }
                }
                // A live negotiation is the strongest form of "carrying him".
                for negotiation in country.transfer_market.negotiations.values() {
                    watchers
                        .entry(negotiation.player_id)
                        .or_default()
                        .insert(country.id);
                }
            }
        }
        (clubs, birth_dates, watchers)
    }

    /// Walk the whole world and build the report.
    fn collect(data: &SimulatorData) -> MarketReport {
        let date = data.date.date();
        let mut report = MarketReport {
            free_agents: data.free_agents.len(),
            ..Default::default()
        };
        let (club_facts, birth_dates, watchers) = Self::world_index(data, date);
        // Gross spend per buying club in the most recent recorded season —
        // the "does the money actually leave the building?" half of the
        // hoard line.
        let mut gross_spend: HashMap<u32, f64> = HashMap::new();
        let mut live_negotiation_countries: HashMap<u32, HashSet<u32>> = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for negotiation in country.transfer_market.negotiations.values() {
                    live_negotiation_countries
                        .entry(negotiation.player_id)
                        .or_default()
                        .insert(country.id);
                }
            }
        }

        // Deduplicate cross-border history rows: the same move is written
        // into both the selling and the buying country's market.
        let mut seen_moves: HashSet<(u32, NaiveDate, u32)> = HashSet::new();

        for continent in &data.continents {
            for country in &continent.countries {
                let market = &country.transfer_market;

                // ---- moves -------------------------------------------
                for t in &market.transfer_history {
                    let key = (t.player_id, t.transfer_date, t.to_club_id);
                    if !seen_moves.insert(key) {
                        continue;
                    }
                    let entry = report
                        .moves
                        .by_season
                        .entry(t.season_year)
                        .or_insert((0, 0, 0));
                    match t.transfer_type {
                        TransferType::Permanent => {
                            report.moves.permanent += 1;
                            entry.0 += 1;
                            report.moves.fees.push(t.fee.amount);
                            // Direction of travel — the whole springboard
                            // question. Both clubs are resolved through the
                            // world index because either can live in a
                            // different country from this history row.
                            let from = club_facts.get(&t.from_club_id);
                            let to = club_facts.get(&t.to_club_id);
                            *gross_spend.entry(t.to_club_id).or_insert(0.0) += t.fee.amount;
                            // Gross spend belongs to the BUYER's league —
                            // that is the market whose price level and
                            // budgets it reflects.
                            if let Some(buyer) = to
                                && let Some(league_id) = buyer.league_id
                            {
                                let row = report
                                    .live
                                    .gross_spend_by_league
                                    .entry(league_id)
                                    .or_insert_with(|| (buyer.league_name.clone(), 0.0));
                                row.1 += t.fee.amount;
                            }
                            // The headline band: real markets put its
                            // median age at about 24, with 90 % between 19
                            // and 29. A drift upward means clubs are buying
                            // the finished article instead of an asset.
                            if t.fee.amount >= LiveMarketCensus::BIG_MOVE_FEE
                                && let Some(age) = birth_dates
                                    .get(&t.player_id)
                                    .map(|b| DateUtils::age(*b, t.transfer_date))
                            {
                                report.live.big_move_ages.push(age);
                            }
                            report.flow.record(FlowMove {
                                season: t.season_year,
                                from_band: from.map(|c| c.band()).unwrap_or("unknown"),
                                to_band: to.map(|c| c.band()).unwrap_or("unknown"),
                                fee: t.fee.amount,
                                age: birth_dates
                                    .get(&t.player_id)
                                    .map(|b| DateUtils::age(*b, t.transfer_date)),
                                fee_over_seller_income: from
                                    .filter(|c| c.annual_income > 0)
                                    .map(|c| t.fee.amount / c.annual_income as f64),
                                from_league: from.and_then(|c| {
                                    c.league_id.map(|id| (id, c.league_name.clone()))
                                }),
                                cross_border: match (from, to) {
                                    (Some(f), Some(t)) => f.country_id != t.country_id,
                                    _ => false,
                                },
                            });
                        }
                        TransferType::Loan(_) => {
                            report.moves.loan += 1;
                            entry.1 += 1;
                            report.loan_flow.record(t.from_club_id, t.to_club_id);
                            report.pathway.record_loan(
                                club_facts.get(&t.from_club_id),
                                club_facts.get(&t.to_club_id),
                                birth_dates
                                    .get(&t.player_id)
                                    .map(|b| DateUtils::age(*b, t.transfer_date)),
                            );
                        }
                        TransferType::Free => {
                            report.moves.free += 1;
                            entry.2 += 1;
                        }
                    }
                    *report
                        .moves
                        .per_club_in
                        .entry((t.season_year, t.to_club_id))
                        .or_insert(0) += 1;
                    *report
                        .moves
                        .per_club_out
                        .entry((t.season_year, t.from_club_id))
                        .or_insert(0) += 1;
                }

                // ---- listings ----------------------------------------
                // Index live rows so the player walk can tell a flagged
                // player apart from an actually-advertised one.
                let mut listed_for_transfer: HashSet<u32> = HashSet::new();
                let mut listed_for_loan: HashSet<u32> = HashSet::new();
                for l in &market.listings {
                    let live = matches!(
                        l.status,
                        TransferListingStatus::Available | TransferListingStatus::InNegotiation
                    );
                    if !live {
                        continue;
                    }
                    if l.origin == TransferListingOrigin::SyntheticUnsolicited {
                        report.listings.synthetic += 1;
                        continue;
                    }
                    match l.listing_type {
                        TransferListingType::Transfer => {
                            listed_for_transfer.insert(l.player_id);
                        }
                        TransferListingType::Loan => {
                            listed_for_loan.insert(l.player_id);
                        }
                        TransferListingType::EndOfContract => {}
                    }
                    if l.status == TransferListingStatus::InNegotiation {
                        report.listings.in_negotiation += 1;
                        continue;
                    }
                    match l.listing_type {
                        TransferListingType::Transfer => report.listings.available_transfer += 1,
                        TransferListingType::Loan => report.listings.available_loan += 1,
                        TransferListingType::EndOfContract => {}
                    }
                    report
                        .listings
                        .ages
                        .push((date - l.listed_date).num_days().max(0));
                }

                report.live_negotiations += market.negotiations.len();
                // ---- the live-market layers --------------------------
                // Everything the planner, the watchlist, the ledger and
                // the pricing model wrote this tick. Read before the
                // player walk so a club that produced nothing still shows
                // up as a zero rather than as an absence.
                let story = &market.story;
                report.live.contested_agreements += story.contested_agreements;
                report.live.deadline_agreements += story.deadline_agreements;
                report.live.sell_list_conversions += story.sell_list_conversions;
                report.live.agent_led_approaches += story.agent_led_approaches;
                report
                    .live
                    .price_levels
                    .push((country.name.clone(), country.settings.pricing.price_level));

                for club in &country.clubs {
                    let plan = &club.transfer_plan;
                    if let Some(brief) = plan.brief.as_ref() {
                        report.live.clubs_with_brief += 1;
                        report.live.briefed_slots += brief.slots.len();
                        report.live.money_slack.push(brief.money_slack);
                        for slot in brief.slots.iter() {
                            match slot.tier {
                                BriefTier::A => report.live.tier_a += 1,
                                BriefTier::B => report.live.tier_b += 1,
                                BriefTier::C => report.live.tier_c += 1,
                            }
                        }
                    }
                    report.live.watchlist_sizes.push(plan.watchlist.len());
                    report.live.sell_list_sizes.push(plan.sell_list.len());
                    report.live.marketed_players +=
                        plan.sell_list.iter().filter(|e| e.is_marketed()).count();

                    let Some(main) = club.teams.main() else {
                        continue;
                    };
                    report.live.top_club_boards.push((
                        main.reputation.world,
                        plan.watchlist.iter().map(|e| e.player_id).collect(),
                    ));

                    // Squad size against the board's own registered cap,
                    // and the country's foreigner rule. Both are P5
                    // acceptance metrics and both must stay clean.
                    let senior: Vec<&Player> =
                        main.players.iter().filter(|p| !p.is_on_loan()).collect();
                    report.live.squad_sizes.push(senior.len());
                    if let Some(cap) = club.board.season_targets.as_ref().map(|t| t.max_squad_size)
                        && cap > 0
                        && senior.len() > cap as usize
                    {
                        report.live.squads_over_cap += 1;
                    }
                    if !country
                        .regulations
                        .omitted_for_foreign_limit(&senior, country.id)
                        .is_empty()
                    {
                        report.live.regulation_violations += 1;
                    }
                }

                // ---- players -----------------------------------------
                for club in &country.clubs {
                    report.clubs += 1;
                    // Strength of the stage this club competes on — the
                    // yardstick the big-stage pull is measured against,
                    // and the band the pathway rows are read per
                    // club-season against.
                    let club_league_reputation = club
                        .teams
                        .main()
                        .and_then(|t| t.league_id)
                        .and_then(|lid| country.leagues.leagues.iter().find(|l| l.id == lid))
                        .map(|l| l.reputation)
                        .unwrap_or(0);
                    *report
                        .pathway
                        .club_seasons_by_band
                        .entry(league_band(club_league_reputation))
                        .or_insert(0) += 1;
                    let philosophy = match club.philosophy {
                        ClubPhilosophy::DevelopAndSell => "develop_and_sell",
                        ClubPhilosophy::SignToCompete => "sign_to_compete",
                        ClubPhilosophy::LoanFocused => "loan_focused",
                        ClubPhilosophy::Balanced => "balanced",
                    };
                    *report.pathway.philosophies.entry(philosophy).or_insert(0) += 1;
                    if club.philosophy == ClubPhilosophy::DevelopAndSell {
                        report.pathway.develop_and_sell_club_seasons += 1;
                    }
                    for team in club.teams.teams.iter() {
                        let band = SquadBand::of(team.team_type);
                        // Classify against the player's own squad: that is
                        // the roster whose depth and level decide whether
                        // any sweep may act on him.
                        let ctx = SquadAssetContext::for_squad(&team.players);
                        for player in team.players.iter() {
                            let Some(contract) = player.contract.as_ref() else {
                                continue;
                            };
                            report.players.total += 1;

                            // ---- pathway ------------------------------
                            let stage = player.pathway_stage();
                            *report.pathway.stages.entry(stage.as_token()).or_insert(0) += 1;
                            if player.age(date) >= PathwayCensus::YOUNG {
                                report.pathway.seniors += 1;
                                if let Some(arc) = player.mind.career.plan.map(|plan| plan.arc) {
                                    report.pathway.seniors_with_plan += 1;
                                    *report.pathway.arcs.entry(arc.as_token()).or_insert(0) += 1;
                                }
                            }
                            if stage == PathwayStage::SellAtPeak
                                && club.philosophy == ClubPhilosophy::DevelopAndSell
                            {
                                report.pathway.sell_at_peak_sales += 1;
                            }
                            // What the club did with a man who came back,
                            // read off the verdict it recorded and how
                            // long ago it last moved him.
                            if let Some(plan) = player.plan.as_ref() {
                                report.pathway.record_return(
                                    plan.last_verdict,
                                    stage,
                                    (date - plan.stage_since).num_days(),
                                );
                            }

                            for status in player.statuses.statuses.iter() {
                                let label = match status.status {
                                    PlayerStatusType::Lst => Some("Lst"),
                                    PlayerStatusType::Loa => Some("Loa"),
                                    PlayerStatusType::Req => Some("Req"),
                                    PlayerStatusType::Unh => Some("Unh"),
                                    PlayerStatusType::Wnt => Some("Wnt"),
                                    PlayerStatusType::Bid => Some("Bid"),
                                    _ => None,
                                };
                                if let Some(label) = label {
                                    *report.players.status_counts.entry(label).or_insert(0) += 1;
                                }
                            }

                            let has_transfer_row = listed_for_transfer.contains(&player.id);
                            let has_loan_row = listed_for_loan.contains(&player.id);
                            if contract.is_transfer_listed && !has_transfer_row {
                                report.players.flagged_without_listing += 1;
                            }
                            if player.statuses.has(PlayerStatusType::Loa) && !has_loan_row {
                                report.players.loan_badge_without_listing += 1;
                            }

                            let months_left = (contract.expiration - date).num_days() as f32 / 30.0;
                            if months_left > 0.0 && months_left <= 12.0 {
                                report.players.expiring_12m += 1;
                                if !has_transfer_row && !has_loan_row {
                                    report.players.expiring_12m_unlisted += 1;
                                }
                            }

                            let age = DateUtils::age(player.birth_date, date);
                            let servable = age >= SENIOR_AGE
                                && band != SquadBand::Youth
                                && !player.is_on_loan();
                            if !servable {
                                continue;
                            }
                            report.players.senior_servable += 1;
                            if Self::live_apps(player) > 0 {
                                report.players.live_apps_nonzero += 1;
                            }

                            // ── Springboard standout cohort ──
                            // A first-team player in one of the exporter
                            // bands who is plainly above his league's own
                            // starter level, young enough to be bought.
                            // This is the population every calibration
                            // target in the campaign is written against.
                            if band == SquadBand::Main
                                && (STANDOUT_LEAGUE_MIN..=STANDOUT_LEAGUE_MAX)
                                    .contains(&club_league_reputation)
                                && (STANDOUT_AGE_MIN..=STANDOUT_AGE_MAX).contains(&age)
                            {
                                // Neutral context: the harness measures
                                // STANDING (how far above his league he is),
                                // which the boyhood-club and isolation terms
                                // do not touch. Reusing the shipped model
                                // keeps the census and the simulation from
                                // disagreeing about who a standout is.
                                let assessed = BigStagePull::assess(
                                    player,
                                    date,
                                    &BigStagePullContext {
                                        league_reputation: club_league_reputation,
                                        continentally_isolated: false,
                                        squad_tier: TeamType::Main,
                                        at_favourite_club: false,
                                    },
                                );
                                if assessed.standing >= STANDOUT_STANDING_BAR {
                                    report.cohort.total += 1;
                                    report.cohort.ages.push(age);
                                    let foreign_watchers = watchers
                                        .get(&player.id)
                                        .map(|set| set.iter().any(|c| *c != country.id))
                                        .unwrap_or(false);
                                    if foreign_watchers {
                                        report.cohort.with_foreign_file += 1;
                                    }
                                    let foreign_bid = live_negotiation_countries
                                        .get(&player.id)
                                        .map(|set| set.iter().any(|c| *c != country.id))
                                        .unwrap_or(false);
                                    if foreign_bid {
                                        report.cohort.with_live_foreign_bid += 1;
                                    }
                                    if let Some(league_id) =
                                        club.teams.main().and_then(|t| t.league_id)
                                    {
                                        let league_name = country
                                            .leagues
                                            .leagues
                                            .iter()
                                            .find(|l| l.id == league_id)
                                            .map(|l| l.name.clone())
                                            .unwrap_or_else(|| "—".to_string());
                                        let row = report
                                            .cohort
                                            .per_league
                                            .entry(league_id)
                                            .or_insert((league_name, 0));
                                        row.1 += 1;
                                    }
                                }
                            }

                            // Big-stage ambition, by tier.
                            let pull = player.big_stage_inclination;
                            if pull >= STAGE_INCLINED_BAR {
                                report.players.stage_inclined += 1;
                                *report
                                    .players
                                    .stage_inclined_by_league_band
                                    .entry(league_band(club_league_reputation))
                                    .or_insert(0) += 1;
                            }
                            if pull >= STAGE_MOOD_BAR {
                                report.players.stage_mood += 1;
                            }
                            if player
                                .transfer_request_reasons
                                .iter()
                                .any(|r| matches!(r, TransferRequestReason::WantsStrongerLeague))
                            {
                                report.players.stage_requesting += 1;
                            }

                            // Prime-age professionals parked below the
                            // first team, and whether anything is being
                            // done about them.
                            if band == SquadBand::SeniorReserve && age >= PARKED_PRIME_AGE {
                                report.players.parked_prime += 1;
                                let moving = player.statuses.has(PlayerStatusType::Lst)
                                    || player.statuses.has(PlayerStatusType::Loa)
                                    || player.statuses.has(PlayerStatusType::Req)
                                    || listed_for_transfer.contains(&player.id)
                                    || listed_for_loan.contains(&player.id);
                                if moving {
                                    report.players.parked_prime_with_availability += 1;
                                }
                            }

                            let Some((_, apps)) = Self::last_season_apps(player) else {
                                // No completed season on record yet — a
                                // first-year graduate is not a stuck career.
                                continue;
                            };
                            report.players.senior_judgeable += 1;
                            report.players.last_season_apps.push(apps);
                            if apps > 0 {
                                continue;
                            }
                            report.players.senior_zero_apps += 1;

                            let class = ctx.classify(player, date);
                            *report
                                .players
                                .zero_by_asset_class
                                .entry(class.label())
                                .or_insert(0) += 1;
                            *report
                                .players
                                .zero_by_squad_status
                                .entry(Self::squad_status_label(&contract.squad_status))
                                .or_insert(0) += 1;
                            *report.players.zero_by_band.entry(band).or_insert(0) += 1;

                            let any_availability = player.statuses.has(PlayerStatusType::Lst)
                                || player.statuses.has(PlayerStatusType::Loa)
                                || player.statuses.has(PlayerStatusType::Req)
                                || player.statuses.has(PlayerStatusType::Unh)
                                || has_transfer_row
                                || has_loan_row;
                            if !any_availability {
                                report.players.zero_apps_no_availability += 1;
                            }
                        }
                    }
                }
            }
        }

        // ---- hoard ------------------------------------------------
        // Top clubs by cash, and whether that cash is reachable. A club
        // whose balance is several years of income while its budget is a
        // fraction of one is not rich — it is a leak.
        let mut by_balance: Vec<(&u32, &ClubFacts)> = club_facts.iter().collect();
        by_balance.sort_by_key(|b| Reverse(b.1.balance));
        report.hoard = by_balance
            .into_iter()
            .take(HOARD_ROWS)
            .map(|(club_id, c)| HoardRow {
                name: c.name.clone(),
                balance: c.balance,
                annual_income: c.annual_income,
                transfer_budget: c.transfer_budget,
                gross_spend: gross_spend.get(club_id).copied().unwrap_or(0.0),
            })
            .collect();

        report
    }
}

/// How many clubs the hoard table reports.
const HOARD_ROWS: usize = 20;

// ---------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------

struct ReportPrinter;

impl ReportPrinter {
    /// The career-pathway rows: who lends, who borrows, how far down, at
    /// what age, what a club does with a returnee, and what the players
    /// of the world have decided about themselves.
    fn print_pathway(report: &MarketReport) {
        let p = &report.pathway;
        println!("\n-- pathway --");
        for band in BandLadder::RUNGS.iter().rev() {
            if p.club_seasons_by_band.get(band).copied().unwrap_or(0) == 0 {
                continue;
            }
            println!(
                "{band:<20} out {:.3} / club-season  in {:.3} / club-season",
                p.per_club_season(&p.out_by_band, band),
                p.per_club_season(&p.in_by_band, band),
            );
        }
        println!(
            "deep drops (lender league > {:.1}x borrower's): {:.1}% of {} priced loans",
            PathwayCensus::DEEP_DROP,
            PathwayCensus::share(p.deep_drops, p.loans_with_leagues) * 100.0,
            p.loans_with_leagues,
        );
        println!(
            "loanee ages: {:.1}% <= {}  |  {:.1}% >= {}  ({} loans dated)",
            PathwayCensus::share(p.loanees_young, p.loanees_aged) * 100.0,
            PathwayCensus::YOUNG,
            PathwayCensus::share(p.loanees_old, p.loanees_aged) * 100.0,
            PathwayCensus::OLD,
            p.loanees_aged,
        );
        println!(
            "returnees: {:.1}% of {} good spells back in the reckoning within {}d  |  {:.1}% of {} poor ones re-loaned or listed within {}d",
            PathwayCensus::share(p.good_returns_promoted, p.good_returns) * 100.0,
            p.good_returns,
            PathwayCensus::PROMOTED_WITHIN_DAYS,
            PathwayCensus::share(p.poor_returns_moved_on, p.poor_returns) * 100.0,
            p.poor_returns,
            PathwayCensus::MOVED_ON_WITHIN_DAYS,
        );
        println!(
            "seniors with a live arc: {:.1}% of {}",
            PathwayCensus::share(p.seniors_with_plan, p.seniors) * 100.0,
            p.seniors,
        );
        let mut arcs: Vec<(&&str, &usize)> = p.arcs.iter().collect();
        arcs.sort_by(|a, b| b.1.cmp(a.1));
        if !arcs.is_empty() {
            let line: Vec<String> = arcs
                .iter()
                .map(|(arc, n)| {
                    format!(
                        "{arc} {:.0}%",
                        PathwayCensus::share(**n, p.seniors_with_plan) * 100.0
                    )
                })
                .collect();
            println!("  arcs: {}", line.join("  "));
        }
        let mut stages: Vec<(&&str, &usize)> = p.stages.iter().collect();
        stages.sort_by(|a, b| b.1.cmp(a.1));
        let total_stages: usize = p.stages.values().sum();
        if total_stages > 0 {
            let line: Vec<String> = stages
                .iter()
                .map(|(stage, n)| {
                    format!(
                        "{stage} {:.0}%",
                        PathwayCensus::share(**n, total_stages) * 100.0
                    )
                })
                .collect();
            println!("  stages: {}", line.join("  "));
        }
        let mut philosophies: Vec<(&&str, &usize)> = p.philosophies.iter().collect();
        philosophies.sort_by(|a, b| b.1.cmp(a.1));
        let total_clubs: usize = p.philosophies.values().sum();
        if total_clubs > 0 {
            let line: Vec<String> = philosophies
                .iter()
                .map(|(what, n)| {
                    format!(
                        "{what} {:.0}%",
                        PathwayCensus::share(**n, total_clubs) * 100.0
                    )
                })
                .collect();
            println!("  philosophies: {}", line.join("  "));
        }
        println!(
            "sell-at-peak staged at trading clubs: {:.2} / club-season",
            PathwayCensus::share(p.sell_at_peak_sales, p.develop_and_sell_club_seasons),
        );
    }

    fn pct(part: usize, whole: usize) -> f64 {
        if whole == 0 {
            0.0
        } else {
            part as f64 * 100.0 / whole as f64
        }
    }

    fn top(map: &HashMap<&'static str, usize>, take: usize) -> String {
        let mut rows: Vec<(&&str, &usize)> = map.iter().collect();
        rows.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let mut out = String::new();
        for (k, v) in rows.into_iter().take(take) {
            if !out.is_empty() {
                out.push_str(", ");
            }
            let _ = write!(out, "{k}={v}");
        }
        if out.is_empty() {
            out.push_str("none");
        }
        out
    }

    fn median(values: &mut [f64]) -> f64 {
        if values.is_empty() {
            return 0.0;
        }
        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        values[values.len() / 2]
    }

    fn median_i64(values: &mut [i64]) -> i64 {
        if values.is_empty() {
            return 0;
        }
        values.sort_unstable();
        values[values.len() / 2]
    }

    /// The springboard block: does a standout in a sub-elite league get
    /// bought by a bigger one, at the ages and fees the real market does
    /// it at — and is anybody's money actually moving?
    ///
    /// Every line here answers a question the rest of the report cannot.
    /// Move VOLUME was always healthy; direction was never measured, so a
    /// world in which the exporter leagues were terminal posted exactly
    /// The live-market section: did the seven layers actually run, and did
    /// they produce a market rather than a faster queue?
    fn print_live_market(report: &MarketReport) {
        let live = &report.live;
        println!("\n-- LIVE MARKET (planner / watchlist / ledger / pricing) --");

        let brief_share = Self::pct(live.clubs_with_brief, report.clubs);
        println!(
            "briefs: {} of {} clubs ({brief_share:.1}%), {} slots  |  tiers A {} / B {} / C {}",
            live.clubs_with_brief,
            report.clubs,
            live.briefed_slots,
            live.tier_a,
            live.tier_b,
            live.tier_c,
        );
        if !live.money_slack.is_empty() {
            let mut slack: Vec<f64> = live.money_slack.iter().map(|s| *s as f64).collect();
            let mean = slack.iter().sum::<f64>() / slack.len() as f64;
            println!(
                "money slack: mean {mean:.2}, median {:.2}, clubs above 0.30 {:.1}%",
                Self::median(&mut slack),
                Self::pct(
                    live.money_slack.iter().filter(|s| **s > 0.30).count(),
                    live.money_slack.len()
                ),
            );
        }

        if !live.watchlist_sizes.is_empty() {
            let carried = live.watchlist_sizes.iter().filter(|n| **n > 0).count();
            let total: usize = live.watchlist_sizes.iter().sum();
            println!(
                "watchlists: {} of {} clubs carry one, mean depth {:.1}",
                carried,
                live.watchlist_sizes.len(),
                total as f64 / live.watchlist_sizes.len().max(1) as f64,
            );
            match live.board_overlap() {
                // The herd guard. Above ~35 % the biggest clubs are all
                // chasing the same names, the market becomes one auction,
                // and everybody who loses it signs nobody.
                Some(overlap) => println!(
                    "top-{} board overlap: {:.1}% of the smaller board (target <= 35%)",
                    LiveMarketCensus::OVERLAP_CLUBS,
                    overlap * 100.0
                ),
                None => println!("top-club board overlap: not enough boards to compare"),
            }
        }

        let sell_total: usize = live.sell_list_sizes.iter().sum();
        println!(
            "sell lists: {} entries, {} marketed, on {} clubs",
            sell_total,
            live.marketed_players,
            live.sell_list_sizes.iter().filter(|n| **n > 0).count(),
        );

        if !live.squad_sizes.is_empty() {
            let mut sizes: Vec<f64> = live.squad_sizes.iter().map(|n| *n as f64).collect();
            // "Trimmed" rather than "in violation": omitting the weakest
            // foreigners at registration is how a club MEETS the quota, not
            // how it breaks it. The number to watch is whether it grows —
            // a club buying past its own country's rule is wasting money.
            println!(
                "senior squads: median {:.0}, max {:.0}, over the board cap {} ({:.1}%)  |  \
                 squads the foreigner quota trims {} ({:.1}%)",
                Self::median(&mut sizes),
                sizes.iter().copied().fold(0.0f64, f64::max),
                live.squads_over_cap,
                Self::pct(live.squads_over_cap, live.squad_sizes.len()),
                live.regulation_violations,
                Self::pct(live.regulation_violations, live.squad_sizes.len()),
            );
        }

        if !live.big_move_ages.is_empty() {
            let mut ages: Vec<f64> = live.big_move_ages.iter().map(|a| *a as f64).collect();
            let in_band = live
                .big_move_ages
                .iter()
                .filter(|a| (19..=29).contains(*a))
                .count();
            println!(
                "fee moves >= {:.0}M: {}, median age {:.1} (real ~24), {:.1}% aged 19-29 (real ~90%)",
                LiveMarketCensus::BIG_MOVE_FEE / 1_000_000.0,
                ages.len(),
                Self::median(&mut ages),
                Self::pct(in_band, live.big_move_ages.len()),
            );
        }

        println!(
            "stories: contested agreements {}, deadline-week {}, sell-list conversions {}, \
             agent-led approaches {}",
            live.contested_agreements,
            live.deadline_agreements,
            live.sell_list_conversions,
            live.agent_led_approaches,
        );

        let mut leagues: Vec<(&u32, &(String, f64))> = live.gross_spend_by_league.iter().collect();
        leagues.sort_by(|a, b| b.1.1.partial_cmp(&a.1.1).unwrap_or(Ordering::Equal));
        if !leagues.is_empty() {
            println!("gross fee spend by buying league (top 8):");
            for (_, (name, spend)) in leagues.iter().take(8) {
                println!("  {name:<28} {:.1}M", spend / 1_000_000.0);
            }
        }

        // Price level is the slowest-moving instrument here. It is SEEDED
        // per country by the database (England 1.5, Spain 1.2, …), so the
        // number to read across two runs is the drift, not the level: a
        // country that has moved more than a tenth in a year is the
        // inflation spiral this model exists to bound.
        let mut levels: Vec<&(String, f32)> = live.price_levels.iter().collect();
        levels.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
        let spread: Vec<f32> = levels.iter().map(|(_, l)| *l).collect();
        println!(
            "price level across {} countries: min {:.3}, max {:.3}  (compare run-to-run for drift)",
            spread.len(),
            spread.iter().copied().fold(f32::INFINITY, f32::min),
            spread.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        );
        for (name, level) in levels.iter().take(6) {
            println!("  {name:<28} {level:.3}");
        }
    }

    /// the same headline numbers as one in which they were springboards.
    fn print_springboard(report: &MarketReport) {
        let flow = &report.flow;
        let seasons = flow.season_count() as f64;

        println!("\n-- FLOW MATRIX (permanent moves, from band → to band) --");
        println!(
            "{:<20} {:<20} {:>7} {:>12} {:>12} {:>7}",
            "from", "to", "moves", "median fee", "max fee", "med age"
        );
        for from in BandLadder::RUNGS.iter().rev() {
            for to in BandLadder::RUNGS.iter().rev() {
                let cell = flow.cell(from, to);
                if cell.is_empty() {
                    continue;
                }
                let mut fees: Vec<f64> = cell.iter().map(|m| m.fee).collect();
                let mut ages: Vec<f64> = cell
                    .iter()
                    .filter_map(|m| m.age)
                    .map(|a| a as f64)
                    .collect();
                println!(
                    "{:<20} {:<20} {:>7} {:>12.0} {:>12.0} {:>7.0}",
                    from,
                    to,
                    cell.len(),
                    Self::median(&mut fees),
                    fees.iter().copied().fold(0.0f64, f64::max),
                    Self::median(&mut ages),
                );
            }
        }
        // The two cells this campaign is about, plus the reverse flow that
        // must survive it.
        for (from, to) in [
            ("strong 7000-8499", "elite 8500+"),
            ("mid 5500-6999", "elite 8500+"),
            ("mid 5500-6999", "strong 7000-8499"),
            ("elite 8500+", "strong 7000-8499"),
        ] {
            let n = flow.cell(from, to).len();
            println!(
                "  {from:<20} → {to:<20} {n:>5} total, {:.1}/season",
                n as f64 / seasons
            );
        }

        let step_ups = flow.step_ups();
        let mut step_ages: Vec<f64> = step_ups
            .iter()
            .filter_map(|m| m.age)
            .map(|a| a as f64)
            .collect();
        let mut step_income: Vec<f64> = step_ups
            .iter()
            .filter_map(|m| m.fee_over_seller_income)
            .collect();
        let mut step_fees: Vec<f64> = step_ups.iter().map(|m| m.fee).collect();
        let cross_border = step_ups.iter().filter(|m| m.cross_border).count();
        println!(
            "step-ups (age {}-{}, band strictly up): {} total, {:.1}/season, \
             {} cross-border ({:.1}%)  |  median age {:.0}, median fee {:.0}, \
             median fee/seller income {:.2}",
            FlowMatrix::STEP_UP_AGE_MIN,
            FlowMatrix::STEP_UP_AGE_MAX,
            step_ups.len(),
            step_ups.len() as f64 / seasons,
            cross_border,
            Self::pct(cross_border, step_ups.len()),
            Self::median(&mut step_ages),
            Self::median(&mut step_fees),
            Self::median(&mut step_income),
        );

        let c = &report.cohort;
        println!(
            "\n-- STANDOUT COHORT (Main squad, league {}-{}, age {}-{}, standing >= {:.1}) --",
            STANDOUT_LEAGUE_MIN,
            STANDOUT_LEAGUE_MAX,
            STANDOUT_AGE_MIN,
            STANDOUT_AGE_MAX,
            STANDOUT_STANDING_BAR,
        );
        let mut cohort_ages: Vec<f64> = c.ages.iter().map(|a| *a as f64).collect();
        println!(
            "size {}  |  median age {:.0}  |  carried by a FOREIGN club {} ({:.1}%)  \
             |  live foreign bid {} ({:.1}%)",
            c.total,
            Self::median(&mut cohort_ages),
            c.with_foreign_file,
            Self::pct(c.with_foreign_file, c.total),
            c.with_live_foreign_bid,
            Self::pct(c.with_live_foreign_bid, c.total),
        );

        // Exporter drain: standouts sold UP per league per season, next to
        // how many that league is holding. An over-correction that empties
        // the Super Lig is as wrong as one that never sells.
        println!("\n-- EXPORTER DRAIN (standouts sold up, per league per season) --");
        let mut sold_up_per_league: HashMap<u32, (String, usize)> = HashMap::new();
        for m in &step_ups {
            if let Some((id, name)) = &m.from_league {
                let row = sold_up_per_league.entry(*id).or_insert((name.clone(), 0));
                row.1 += 1;
            }
        }
        let mut drains: Vec<(&u32, &(String, usize))> = sold_up_per_league.iter().collect();
        drains.sort_by_key(|d| Reverse(d.1.1));
        if drains.is_empty() {
            println!("  none");
        }
        for (league_id, (name, sold)) in drains.into_iter().take(12) {
            let holding = c.per_league.get(league_id).map(|(_, n)| *n).unwrap_or(0);
            println!(
                "  {name:<34} sold up {:>5.1}/season   (currently holding {holding} standouts)",
                *sold as f64 / seasons,
            );
        }

        println!("\n-- HOARD (top {HOARD_ROWS} clubs by balance) --");
        println!(
            "{:<30} {:>14} {:>10} {:>10} {:>10}",
            "club", "balance", "bal/inc", "budget/inc", "spend/bud"
        );
        for row in &report.hoard {
            let inc = row.annual_income.max(1) as f64;
            println!(
                "{:<30} {:>14.0} {:>10.2} {:>10.2} {:>10.2}",
                row.name,
                row.balance as f64,
                row.balance as f64 / inc,
                row.transfer_budget / inc,
                if row.transfer_budget > 0.0 {
                    row.gross_spend / row.transfer_budget
                } else {
                    0.0
                },
            );
        }
    }

    fn print(report: &mut MarketReport, data: &SimulatorData, day: u32) {
        let date = data.date.date();
        let m = &report.moves;
        let total_moves = m.permanent + m.loan + m.free;

        println!("\n================ TRANSFER MARKET REPORT ================");
        println!("day {day}  {date}   clubs={}", report.clubs);

        println!("\n-- moves (cumulative, deduped) --");
        println!(
            "total {total_moves}  |  permanent {} ({:.1}%)  loan {} ({:.1}%)  free {} ({:.1}%)",
            m.permanent,
            Self::pct(m.permanent, total_moves),
            m.loan,
            Self::pct(m.loan, total_moves),
            m.free,
            Self::pct(m.free, total_moves),
        );
        let mut fees = m.fees.clone();
        let paid: Vec<f64> = fees.iter().copied().filter(|f| *f > 0.0).collect();
        println!(
            "permanent fees: {} with a fee, median {:.0}, max {:.0}",
            paid.len(),
            Self::median(&mut fees),
            fees.iter().copied().fold(0.0f64, f64::max),
        );

        let mut seasons: Vec<(&u16, &(usize, usize, usize))> = m.by_season.iter().collect();
        seasons.sort_by_key(|(y, _)| **y);
        for (year, (p, l, f)) in seasons {
            println!("  season {year}: permanent {p}, loan {l}, free {f}");
        }

        // Turnover: mean incoming moves per club per season, as a share
        // of a nominal 25-man senior squad.
        if !m.per_club_in.is_empty() {
            let season_count = m.by_season.len().max(1);
            let total_in: usize = m.per_club_in.values().sum();
            let mean_in = total_in as f64 / (report.clubs.max(1) * season_count) as f64;
            let total_out: usize = m.per_club_out.values().sum();
            let mean_out = total_out as f64 / (report.clubs.max(1) * season_count) as f64;
            println!(
                "turnover: {mean_in:.1} in / {mean_out:.1} out per club per season  \
                 (~{:.0}% of a 25-man squad)",
                mean_in * 100.0 / 25.0,
            );
        }

        // Is the loan market a market, or a fixed permutation? Volume above
        // says nothing about this: a pipeline that picks destinations by
        // argmax over a near-constant reputation posts the same throughput
        // while sending the same players to the same clubs every window.
        let lf = &report.loan_flow;
        if !lf.pairs.is_empty() {
            println!("\n-- loan flow (who lends to whom) --");
            println!(
                "lending clubs {}  |  borrowing clubs {}  |  distinct pairs {}",
                lf.per_parent.len(),
                lf.per_borrower.len(),
                lf.pairs.len(),
            );
            println!(
                "parents with {}+ loans: mean {:.2} distinct destinations, \
                 {:.0}% of their loans to their top one",
                LoanFlowCensus::MIN_LOANS_FOR_HABIT,
                lf.mean_distinct_destinations(),
                lf.mean_top_destination_share() * 100.0,
            );
            println!(
                "repeat pairs: {} used 3+ times, {} used 5+  |  busiest borrower takes {:.1}% of all loans",
                lf.pairs_repeating(3),
                lf.pairs_repeating(5),
                lf.busiest_borrower_share() * 100.0,
            );
        }

        Self::print_pathway(report);

        println!("\n-- listings --");
        println!(
            "available: {} transfer, {} loan  |  in negotiation {}  |  synthetic {}",
            report.listings.available_transfer,
            report.listings.available_loan,
            report.listings.in_negotiation,
            report.listings.synthetic,
        );
        println!(
            "live negotiations {}  |  median listing age {}d",
            report.live_negotiations,
            Self::median_i64(&mut report.listings.ages),
        );

        let p = &report.players;
        println!("\n-- population --");
        println!(
            "contracted {}  |  senior servable {}  |  free agents {}",
            p.total, p.senior_servable, report.free_agents
        );
        println!("statuses: {}", Self::top(&p.status_counts, 8));

        println!("\n-- STUCK CENSUS (senior, non-loan, latest COMPLETED season) --");
        let mut apps_dist = p.last_season_apps.clone();
        apps_dist.sort_unstable();
        let median_apps = if apps_dist.is_empty() {
            0
        } else {
            apps_dist[apps_dist.len() / 2]
        };
        println!(
            "judgeable {} of {} servable  |  median apps last season {median_apps}  \
             |  playing right now {} ({:.1}%)",
            p.senior_judgeable,
            p.senior_servable,
            p.live_apps_nonzero,
            Self::pct(p.live_apps_nonzero, p.senior_servable),
        );
        println!(
            "zero-app seniors: {} ({:.1}% of judgeable)",
            p.senior_zero_apps,
            Self::pct(p.senior_zero_apps, p.senior_judgeable),
        );
        println!(
            "  of which NO availability signal at all: {} ({:.1}% of zero-app)",
            p.zero_apps_no_availability,
            Self::pct(p.zero_apps_no_availability, p.senior_zero_apps),
        );
        println!(
            "  by asset class:  {}",
            Self::top(&p.zero_by_asset_class, 8)
        );
        println!(
            "  by squad status: {}",
            Self::top(&p.zero_by_squad_status, 8)
        );
        let mut bands: Vec<(&SquadBand, &usize)> = p.zero_by_band.iter().collect();
        bands.sort_by_key(|(b, _)| **b);
        let band_line: Vec<String> = bands
            .iter()
            .map(|(b, n)| format!("{}={}", b.label(), n))
            .collect();
        println!("  by squad band:   {}", band_line.join(", "));

        println!("\n-- big-stage ambition (senior, servable) --");
        println!(
            "would listen {} ({:.1}%)  |  publicly restless {} ({:.1}%)  |  formally asking {} ({:.1}%)",
            p.stage_inclined,
            Self::pct(p.stage_inclined, p.senior_servable),
            p.stage_mood,
            Self::pct(p.stage_mood, p.senior_servable),
            p.stage_requesting,
            Self::pct(p.stage_requesting, p.senior_servable),
        );
        println!(
            "  would listen, by league: {}",
            Self::top(&p.stage_inclined_by_league_band, 6)
        );

        Self::print_springboard(report);
        Self::print_live_market(report);

        println!("\n-- parked primes (24+ on a B / Second / Reserve squad) --");
        println!(
            "total {}  |  {} being moved ({:.1}%)",
            p.parked_prime,
            p.parked_prime_with_availability,
            Self::pct(p.parked_prime_with_availability, p.parked_prime),
        );

        println!("\n-- limbo --");
        println!(
            "is_transfer_listed flag with NO listing row: {}",
            p.flagged_without_listing
        );
        println!(
            "Loa badge with NO loan listing row:          {}",
            p.loan_badge_without_listing
        );
        println!(
            "expiring within 12m: {} ({} with no market action = {:.1}%)",
            p.expiring_12m,
            p.expiring_12m_unlisted,
            Self::pct(p.expiring_12m_unlisted, p.expiring_12m),
        );

        let fa = FreeAgentMarketAuditor::aggregate(data, date);
        println!("\n-- free-agent pool --");
        let buckets: Vec<String> = fa
            .buckets
            .iter()
            .map(|b| format!("{}:{} (cp {:.2})", b.label, b.count, b.avg_career_pressure))
            .collect();
        println!("total {}  |  {}", fa.total, buckets.join("  "));
        let reasons: Vec<String> = fa
            .block_reason_counts
            .iter()
            .take(6)
            .map(|(r, n)| format!("{}={}", r.label(), n))
            .collect();
        println!(
            "top block reasons: {}",
            if reasons.is_empty() {
                "none".to_string()
            } else {
                reasons.join(", ")
            }
        );
        println!(
            "flow this month: {} global + {} domestic-expiry + {} pre-contract signed; \
             {} released, {} retired",
            fa.flow.signed_from_global_pool,
            fa.flow.signed_same_country_expired,
            fa.flow.signed_pre_contract,
            fa.flow.released_to_pool,
            fa.flow.retired_from_pool,
        );
        println!("=======================================================\n");
    }
}

// ---------------------------------------------------------------------
// The player's side of the market — P0 instrumentation
// ---------------------------------------------------------------------
//
// Everything above measures the market as a flow of moves. None of it can
// answer the three questions the player-side model exists to settle:
//
//   * does anybody take a PAY CUT to move, and who?
//   * does money in a weak league ever buy a good player out of a strong
//     one, and at what multiple?
//   * does a stuck foreign prospect go home on loan, and does it convert?
//
// The transfer record carries no wage, so the wage question has to be
// answered by watching: a snapshot of every player each day, and a
// comparison when his club changes. That is the only way to see a cut at
// all, and it is why this census is a running tracker rather than a
// report-time walk.

/// One player, as he was yesterday. The comparison that turns "he moved"
/// into "he moved and took 60 % less".
#[derive(Debug, Clone, Copy)]
struct PlayerSnapshot {
    club_id: u32,
    wage: u32,
    /// League reputation of the club he was at, so a move's direction is a
    /// comparison rather than a lookup.
    league_reputation: u16,
    country_id: u32,
    age: u8,
    /// The availability signal he carried BEFORE the move — the cell the
    /// pay-cut share is bucketed by.
    availability: Availability,
    starter_ratio: f32,
    tenure_days: u16,
    nationality_country_id: u32,
    nationality_region: Option<u8>,
    /// He is at this club on LOAN — `contract_loan` is set.
    ///
    /// Without it every loan leg read as a permanent move: a loan
    /// physically relocates the player, so the day-to-day club change
    /// banked the loan out AND the return as wage moves at a ratio of
    /// ≈ 1.0, diluting the pay-cut share from both ends, and a buyout
    /// (which mutates the contract in place, never changing the club id)
    /// was unreachable as a conversion.
    on_loan: bool,
    /// The club that OWNS him. His own club when he is not on loan.
    owner_club_id: u32,
    /// When the deal he is on runs out.
    ///
    /// The discriminator for C1: a contract that expires and is re-signed
    /// elsewhere INSIDE one tick — the June-30 sweep, then the same-day
    /// free-agent match — leaves BOTH snapshots contracted and reads as a
    /// permanent move at whatever ratio the free market paid. 3156 wage
    /// moves against 2729 permanent transfers in history, and the pay-cut
    /// share jumped 20 % → 33 % on the July expiry wave.
    contract_expiration: NaiveDate,
}

/// What a day-to-day club change actually was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoveKind {
    /// Owned there, owned here — the only kind that carries a wage.
    Permanent,
    /// Lent out.
    LoanOut,
    /// Back from a loan, at the club that owns him.
    LoanReturn,
    /// Lent somewhere and then bought by the same club.
    LoanConversion,
}

impl MoveKind {
    /// Classify by BOTH snapshots' loan state — never by the club id
    /// alone, which cannot tell a season away from a sale.
    fn classify(before: &PlayerSnapshot, now: &PlayerSnapshot) -> Option<Self> {
        // A buyout keeps him where he is and flips the contract, so it
        // never shows as a club change. Catch it first.
        if before.club_id == now.club_id {
            return (before.on_loan && !now.on_loan && now.owner_club_id == now.club_id)
                .then_some(MoveKind::LoanConversion);
        }
        Some(match (before.on_loan, now.on_loan) {
            (_, true) => MoveKind::LoanOut,
            (true, false) if now.club_id == before.owner_club_id => MoveKind::LoanReturn,
            (true, false) => MoveKind::Permanent,
            (false, false) => MoveKind::Permanent,
        })
    }
}

/// What the player's own state said about him when the move began.
///
/// Ordered loudest to quietest, and read in that order: a man can be
/// several of these at once and the market only ever acts on the loudest.
/// The three rungs below `Listed` are the C2 addition — "no signal" used
/// to absorb every squad-status outcast, every sell-listed man and
/// everybody in the last six months of a deal, which is precisely the
/// population that SHOULD take cuts, and it made the design's "≤ 5 %
/// among no-signal starters" cell unreadable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Availability {
    None,
    /// Six months or less left to run.
    Expiring,
    /// On the club's own sell list at a score it would answer a call on
    /// (`ClubTransferPlan::is_marketed`) — never advertised, but for sale.
    Marketed,
    /// The squad status itself says the club is done with him.
    NotNeeded,
    /// A live transfer or loan listing (`Lst` / `Loa`).
    Listed,
    Unhappy,
    Requested,
}

impl Availability {
    fn label(self) -> &'static str {
        match self {
            Availability::None => "no signal",
            Availability::Expiring => "expiring",
            Availability::Marketed => "marketed",
            Availability::NotNeeded => "NotNeeded",
            Availability::Listed => "listed",
            Availability::Unhappy => "Unh",
            Availability::Requested => "Req",
        }
    }

    const ALL: [Availability; 7] = [
        Availability::None,
        Availability::Expiring,
        Availability::Marketed,
        Availability::NotNeeded,
        Availability::Listed,
        Availability::Unhappy,
        Availability::Requested,
    ];

    /// The design's band for "the club wants him gone, and he knows it".
    fn is_pushed(self) -> bool {
        matches!(self, Availability::Unhappy | Availability::Requested)
    }
}

/// One completed permanent move, with both wages.
#[derive(Debug, Clone, Copy)]
struct WageMove {
    ratio: f64,
    age: u8,
    availability: Availability,
    /// −1 down a band, 0 the same, +1 up.
    direction: i8,
    /// The buyer's owner-funding read, 0..1.
    buyer_benefactor: f32,
    /// Buyer league reputation minus seller's.
    league_gap: i32,
    /// He was starting at least half the matches where he was. The
    /// design's tightest cell — "≤ 5 % cuts among no-signal STARTERS aged
    /// 23–28" — is about him and nobody else.
    starter: bool,
}

impl WageMove {
    fn age_band(&self) -> &'static str {
        match self.age {
            0..=23 => "≤23",
            24..=27 => "24–27",
            28..=30 => "28–30",
            _ => "31+",
        }
    }

    fn direction_label(&self) -> &'static str {
        match self.direction {
            i8::MIN..=-1 => "down",
            0 => "same",
            _ => "up",
        }
    }

    /// A money move: the buyer's cash cannot be explained by its revenue,
    /// and its league is clearly weaker than the one it is buying out of.
    /// No country list, no flag — two numbers.
    fn is_money_move(&self) -> bool {
        self.buyer_benefactor >= PlayerSideCensus::BENEFACTOR_BAR
            && self.league_gap <= -PlayerSideCensus::MONEY_MOVE_LEAGUE_GAP
    }
}

/// One loan out of a stronger league by a stuck young foreigner.
#[derive(Debug, Clone, Copy)]
struct LoanHomeMove {
    /// Where he went, relative to where he is from.
    destination: HomeDestination,
    /// Converted to a permanent at the same club inside two years.
    converted: bool,
    /// The loan date, so conversions can be dated against it.
    day: u32,
    /// Half-year bucket the loan fell in — the cohort's outcome is read
    /// against the window it qualified in.
    window: u32,
    /// His own country's top flight is a league worth going back to
    /// (≥ 6000). The design's home split is written for this half of the
    /// population; a weak home league should show home loans near zero.
    strong_home_league: bool,
    player_id: u32,
    to_club_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HomeDestination {
    HomeCountry,
    HomeRegion,
    Elsewhere,
}

/// Every personal-terms phase that resolved in one cell of the split.
#[derive(Debug, Default)]
struct TermsCell {
    agreed: usize,
    /// Refusals by cause label.
    refused: HashMap<&'static str, usize>,
    /// `reservation ÷ offered` on every refusal that named a number.
    demand_ratios: Vec<f64>,
    /// `reservation ÷ the buyer's own level wage`. The ratio that says
    /// whether a demand is a big ask or an ordinary one: `offered` climbs
    /// across the wage rounds, so `demand ÷ offered` shrinks on exactly
    /// the deals the buyer tried hardest on.
    reservation_over_level: Vec<f64>,
}

/// How personal terms actually ended, and why — split by the two things
/// that change the answer completely.
///
/// One flat table read `WageDemand` 97 %, which was true and useless: a
/// LOAN negotiates no wage at all, so every loan refusal was mislabelled
/// (C3), and a step down and a step up refuse for opposite reasons.
#[derive(Debug, Default)]
struct TermsOutcomes {
    cells: HashMap<(&'static str, &'static str), TermsCell>,
}

impl TermsOutcomes {
    fn cell(&mut self, kind: &'static str, direction: &'static str) -> &mut TermsCell {
        self.cells.entry((kind, direction)).or_default()
    }

    fn totals(&self) -> (usize, usize) {
        self.cells.values().fold((0, 0), |(agreed, refused), cell| {
            (
                agreed + cell.agreed,
                refused + cell.refused.values().sum::<usize>(),
            )
        })
    }
}

/// Every stage between "a foreigner is unhappy" and "a club in his own
/// country signed him", as one column of numbers.
///
/// Without it, "1 % of stuck-cohort loans went home" is a result with no
/// cause: nothing said whether the men were never posted, never seen,
/// never approached, or approached and refused. The stock stages are
/// re-read every day (they are a state of the world); the flow stages are
/// cumulative counters deduped by negotiation.
#[derive(Debug, Default, Clone)]
struct HomeFunnel {
    /// Playing outside the country on his passport.
    abroad: usize,
    /// …and carrying a formed home pull.
    with_desire: usize,
    /// …and posted to the world as a man who would go home.
    posted: usize,
    /// On his club's loan-out list under `UnsettledAbroad`.
    candidates: usize,
    /// …by what the parent decided he should ask for.
    prefers_country: usize,
    prefers_region: usize,
    prefers_any: usize,
    /// `GoHome` pressure across every foreigner abroad.
    go_home_zero: usize,
    go_home_low: usize,
    go_home_mid: usize,
    go_home_high: usize,
}

/// The running player-side census. Fed once a day; printed with the rest.
#[derive(Debug, Default)]
struct PlayerSideCensus {
    snapshots: HashMap<u32, PlayerSnapshot>,
    wage_moves: Vec<WageMove>,
    /// Pairs the wage fold refused because the old contract had already
    /// expired — a free signing wearing a permanent move's clothes (C1).
    wage_moves_dropped_free: usize,
    /// …and pairs with no completed `Permanent` history row behind them.
    wage_moves_dropped_unrecorded: usize,
    /// Foreign U23s with a start share under the bar after six months —
    /// the population Part I.3 is written against, sampled the day they
    /// first qualify so the "share loaned next window" denominator is a
    /// cohort rather than a moving target.
    /// Player id → the window he first qualified in, so "loaned in the
    /// FOLLOWING window" is answerable: membership is evaluated at each
    /// window OPEN and the outcome is a loan before that window's close.
    stuck_cohort: HashMap<u32, u32>,
    stuck_cohort_loaned: HashSet<u32>,
    loans_home: Vec<LoanHomeMove>,
    terms: TermsOutcomes,
    /// Top-flight reputation of each country, so "his HOME league" can be
    /// asked about a passport rather than a postcode. Built once.
    home_league_reputation: HashMap<u32, u16>,
    /// Cross-border moves, split by kind — the compatriot-loophole guard
    /// is about PERMANENT flow alone.
    cross_border_permanent: u32,
    cross_border_loan: u32,
    /// Owner-funded clubs and what their cheques did. Refreshed each day
    /// from the world; only the latest reading is kept per club.
    benefactors: HashMap<u32, BenefactorRow>,
    /// Every input the benefactor signal reads, for every club (C7).
    /// Refreshed daily; printed as two slices.
    owner_inputs: Vec<OwnerInputRow>,
    /// Idle-cash trajectory of the five biggest benefactors, sampled per
    /// print period — the drain shape.
    idle_trail: Vec<(u32, Vec<i64>)>,
    /// Negotiations already banked, so a multi-day rejection is counted
    /// once.
    seen_negotiations: HashSet<(u32, u32)>,
    /// The posting funnel's stock stages, re-read every day (C4).
    funnel: HomeFunnel,
    /// Loan negotiations a club in the player's OWN country opened, and
    /// how many of them the player said yes to.
    home_approaches: u32,
    home_agreed: u32,
    seen_home_approaches: HashSet<(u32, u32)>,
    seen_home_agreements: HashSet<(u32, u32)>,
    /// Loans that actually landed him in his own country — every
    /// foreigner, not just the stuck cohort.
    home_loans_completed: u32,
    day: u32,
}

/// One owner-funded club, as the census sees it.
#[derive(Debug, Clone)]
struct BenefactorRow {
    name: String,
    league_reputation: u16,
    benefactor: f32,
    idle_cash: i64,
    /// Owner envelope per brief tier: granted and consumed.
    envelopes: [(f64, f64); 3],
}

/// Everything [`ClubBenefactor::signal`] reads, for one club (C7).
///
/// The first benefactor read named four Saudi second-division clubs and
/// no giant, and nothing in the census could say why — the inputs were
/// never printed, so the only way to argue with the answer was to guess
/// at its arithmetic.
#[derive(Debug, Clone)]
struct OwnerInputRow {
    name: String,
    league_reputation: u16,
    balance: i64,
    annual_wages: i64,
    trailing_income: i64,
    projected_income: i64,
    idle_cash: f64,
    benefactor: f32,
    ownership: &'static str,
    ambition: &'static str,
}

impl OwnerInputRow {
    /// The RETIRED signal's ratio, kept so the two candidate tells can be
    /// read side by side.
    fn idle_over_income(&self) -> f64 {
        if self.projected_income <= 0 {
            return 0.0;
        }
        self.idle_cash / self.projected_income as f64
    }

    /// The shipped signal's ratio: the wage bill against a year's revenue.
    fn wages_over_income(&self) -> f64 {
        if self.projected_income <= 0 {
            return 0.0;
        }
        self.annual_wages as f64 / self.projected_income as f64
    }
}

impl PlayerSideCensus {
    /// Owner funding at which a club reads as bankrolled rather than
    /// merely solvent — [`ClubBenefactor::STATE_BACKED_BAR`].
    const BENEFACTOR_BAR: f32 = 0.5;
    /// League-reputation gap that makes a purchase a MONEY move rather
    /// than an ordinary one: the buyer is buying out of a clearly stronger
    /// competition than its own.
    const MONEY_MOVE_LEAGUE_GAP: i32 = 1_500;
    /// Below this share of starts a young foreigner is not playing.
    const STUCK_STARTER_BAR: f32 = 0.20;
    /// …and this long is enough for that to be a verdict.
    const STUCK_TENURE_DAYS: u16 = 180;
    const STUCK_MAX_AGE: u8 = 23;
    /// A cut, as the calibration table defines one.
    const CUT_RATIO: f64 = 0.8;
    /// Conversion window for a home loan.
    const CONVERSION_DAYS: u32 = 730;
    /// A loan this old has run its season, so its option date has passed
    /// and it belongs in the conversion DENOMINATOR. A 400-day run's
    /// first window ends in June 2027 and the run stops in September,
    /// which is why the flat "converted ÷ all loans" figure read 1 % and
    /// meant nothing (C5).
    const OPTION_MATURES_DAYS: u32 = 365;
    /// A home top flight at or above this reputation is a league worth
    /// going back to — the split the design's loan-home band is written
    /// against, and the same bar the parent's preference now forms on
    /// (`UnsettledAbroadScan::HOME_LEAGUE_BAR`).
    const STRONG_HOME_LEAGUE: u16 = 6_000;
    /// Days in a transfer-window bucket. Half a year: the summer and the
    /// January windows, one bucket each, which is the granularity
    /// "loaned in the FOLLOWING window" needs.
    const WINDOW_DAYS: u32 = 183;
    /// He is starting, as the wage table's `role` column defines it.
    const STARTER_SHARE: f32 = 0.5;
    /// Six months or less to run is an expiring deal.
    const EXPIRING_DAYS: i64 = 183;
    /// How far back a completed `Permanent` history row still counts as
    /// "this move". The world advances its own date before the census
    /// walks it, and a completion is executed a stage after the row is
    /// written, so the club change and the record are never guaranteed to
    /// land on the same day.
    const RECENT_TRANSFER_DAYS: i64 = 3;
    /// A formed home pull, as `HomeLoanGates::WANTS_HOME_BAR` reads it.
    const HOME_DESIRE_BAR: f32 = 0.4;

    /// Which half-year bucket a day falls in.
    fn window_index(day: u32) -> u32 {
        day / Self::WINDOW_DAYS
    }

    /// Bank today's idle cash for the five biggest benefactors. Called at
    /// each print, so the trail is the drain SHAPE across the run rather
    /// than a single reading — "does the pot regenerate?" is not a
    /// question a snapshot can answer.
    fn sample_idle_trail(&mut self) {
        let mut top: Vec<(u32, f32, i64)> = self
            .benefactors
            .iter()
            .map(|(id, row)| (*id, row.benefactor, row.idle_cash))
            .collect();
        top.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
        for (club_id, _, idle) in top.into_iter().take(5) {
            match self.idle_trail.iter_mut().find(|(id, _)| *id == club_id) {
                Some((_, trail)) => trail.push(idle),
                None => self.idle_trail.push((club_id, vec![idle])),
            }
        }
    }

    /// Walk the world once and fold today into the running census.
    fn observe(&mut self, data: &SimulatorData, day: u32) {
        self.day = day;
        let date = data.date.date();

        // Club-level facts the move classification needs, resolved once
        // per day rather than per player.
        let mut club_league: HashMap<u32, u16> = HashMap::new();
        let mut club_country: HashMap<u32, u32> = HashMap::new();
        let mut club_benefactor: HashMap<u32, f32> = HashMap::new();
        let mut club_region: HashMap<u32, u8> = HashMap::new();
        // Each country's TOP-FLIGHT reputation, so "is his home league
        // worth going back to?" is a lookup on a passport rather than a
        // question nobody could answer. Built once — league reputations
        // do not move inside a run.
        if self.home_league_reputation.is_empty() {
            for continent in &data.continents {
                for country in &continent.countries {
                    let best = country
                        .leagues
                        .leagues
                        .iter()
                        .map(|l| l.reputation)
                        .max()
                        .unwrap_or(0);
                    self.home_league_reputation.insert(country.id, best);
                }
            }
        }
        self.benefactors.clear();
        let mut owner_inputs: Vec<OwnerInputRow> = Vec::new();
        for continent in &data.continents {
            for country in &continent.countries {
                let region = CensusFacts::region_code(country.continent_id, &country.code);
                for club in &country.clubs {
                    let league_rep = club
                        .teams
                        .main()
                        .or_else(|| club.teams.teams.first())
                        .and_then(|t| t.league_id)
                        .and_then(|lid| country.leagues.leagues.iter().find(|l| l.id == lid))
                        .map(|l| l.reputation)
                        .unwrap_or(0);
                    club_league.insert(club.id, league_rep);
                    club_country.insert(club.id, country.id);
                    club_benefactor.insert(club.id, club.board.ownership.benefactor);
                    club_region.insert(club.id, region);
                    let wages: i64 = club
                        .teams
                        .iter()
                        .map(|t| t.get_annual_salary() as i64)
                        .sum();
                    let read = club.board.last_income_read;
                    // Every input the signal reads, for every club — the
                    // table is sliced at print time (C7).
                    owner_inputs.push(OwnerInputRow {
                        name: club.name.clone(),
                        league_reputation: league_rep,
                        balance: club.finance.balance.balance,
                        annual_wages: wages,
                        trailing_income: read.trailing_annual_income,
                        projected_income: read.projected_annual_income,
                        idle_cash: ClubBenefactor::idle_cash(club.finance.balance.balance, wages),
                        benefactor: club.board.ownership.benefactor,
                        ownership: CensusFacts::ownership_label(
                            club.board.ownership.ownership_type,
                        ),
                        ambition: CensusFacts::ambition_label(club.board.chairman.ambition),
                    });
                    // Who the owners actually are, and what their cheques
                    // have bought this season (D3 / D4).
                    if club.board.ownership.benefactor >= Self::BENEFACTOR_BAR {
                        let envelopes = club
                            .board
                            .season_targets
                            .as_ref()
                            .map(|t| {
                                [BriefTier::A, BriefTier::B, BriefTier::C].map(|tier| {
                                    (
                                        t.owner_envelopes.granted(tier),
                                        t.owner_envelopes.consumed(tier),
                                    )
                                })
                            })
                            .unwrap_or([(0.0, 0.0); 3]);
                        self.benefactors.insert(
                            club.id,
                            BenefactorRow {
                                name: club.name.clone(),
                                league_reputation: league_rep,
                                benefactor: club.board.ownership.benefactor,
                                idle_cash: ClubBenefactor::idle_cash(
                                    club.finance.balance.balance,
                                    wages,
                                ) as i64,
                                envelopes,
                            },
                        );
                    }
                }
            }
        }
        self.owner_inputs = owner_inputs;
        self.read_terms(data);
        self.read_home_approaches(data, &club_country);

        // ---- today's completed permanent transfers -----------------
        // The ONE thing that separates a sale from an expiry-and-resign
        // (C1): the market's own record of a `Permanent` move.
        let cutoff = date - Duration::days(Self::RECENT_TRANSFER_DAYS);
        let mut permanent_recently: HashSet<u32> = HashSet::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for t in &country.transfer_market.transfer_history {
                    if t.transfer_date >= cutoff
                        && matches!(t.transfer_type, TransferType::Permanent)
                    {
                        permanent_recently.insert(t.player_id);
                    }
                }
            }
        }

        // ---- the daily player walk ---------------------------------
        let mut today: HashMap<u32, PlayerSnapshot> = HashMap::with_capacity(self.snapshots.len());
        let mut funnel = HomeFunnel::default();
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    let league_reputation = club_league.get(&club.id).copied().unwrap_or(0);
                    // The sell list, hoisted once per club rather than
                    // asked once per player: `is_marketed` walks it
                    // linearly, and this loop is every player in the world
                    // every day.
                    let marketed: HashSet<u32> = club
                        .transfer_plan
                        .sell_list
                        .iter()
                        .filter(|entry| entry.is_marketed())
                        .map(|entry| entry.player_id)
                        .collect();
                    for team in &club.teams.teams {
                        for player in &team.players.players {
                            let Some(contract) = player.contract.as_ref() else {
                                continue;
                            };
                            let snap = PlayerSnapshot {
                                club_id: club.id,
                                wage: contract.salary,
                                league_reputation,
                                country_id: country.id,
                                age: DateUtils::age(player.birth_date, date),
                                availability: CensusFacts::availability_of(player, &marketed, date),
                                starter_ratio: player.happiness.starter_ratio,
                                tenure_days: CensusFacts::tenure_days(player, date),
                                nationality_country_id: player.country_id,
                                nationality_region: player
                                    .home_region()
                                    .map(CensusFacts::region_of),
                                on_loan: player.contract_loan.is_some(),
                                // Who OWNS him: the parent named on the
                                // loan contract, or this club when he is
                                // nobody's loanee.
                                owner_club_id: player
                                    .contract_loan
                                    .as_ref()
                                    .and_then(|c| c.loan_from_club_id)
                                    .unwrap_or(club.id),
                                contract_expiration: contract.expiration,
                            };
                            Self::fold_funnel(&mut funnel, player, club, country.id);
                            self.fold_move(
                                player.id,
                                &snap,
                                &club_benefactor,
                                &club_region,
                                &permanent_recently,
                                date,
                            );
                            today.insert(player.id, snap);
                        }
                    }
                }
            }
        }
        self.snapshots = today;
        self.funnel = funnel;
    }

    /// Every personal-terms phase that resolved today, in the cell it
    /// belongs to (C3).
    fn read_terms(&mut self, data: &SimulatorData) {
        for continent in &data.continents {
            for country in &continent.countries {
                for negotiation in country.transfer_market.negotiations.values() {
                    let key = (country.id, negotiation.id);
                    let kind = if negotiation.is_loan { "loan" } else { "perm" };
                    let direction = CensusFacts::stage_direction(
                        negotiation.buying_league_reputation,
                        negotiation.selling_league_reputation,
                    );
                    if let Some(cause) = negotiation.terms_refusal_cause {
                        if self.seen_negotiations.insert(key) {
                            let level = negotiation.opening_salary;
                            let reservation = negotiation.terms_reservation_wage;
                            let offered = negotiation.offered_salary;
                            let cell = self.terms.cell(kind, direction);
                            *cell
                                .refused
                                .entry(CensusFacts::refusal_label(cause))
                                .or_insert(0) += 1;
                            if let (Some(reservation), Some(offered)) = (reservation, offered)
                                && offered > 0
                            {
                                cell.demand_ratios.push(reservation as f64 / offered as f64);
                            }
                            if let (Some(reservation), Some(level)) = (reservation, level)
                                && level > 0
                            {
                                cell.reservation_over_level
                                    .push(reservation as f64 / level as f64);
                            }
                        }
                    } else if matches!(
                        negotiation.phase,
                        core::transfers::NegotiationPhase::MedicalAndFinalization { .. }
                    ) && self.seen_negotiations.insert(key)
                    {
                        self.terms.cell(kind, direction).agreed += 1;
                    }
                }
            }
        }
    }

    /// The home funnel's FLOW stages: a loan a club in the player's OWN
    /// country opened, and whether he said yes.
    ///
    /// His passport comes off yesterday's snapshot, which is the only
    /// place the census holds a nationality for a player who lives in
    /// another country's borrow.
    fn read_home_approaches(&mut self, data: &SimulatorData, club_country: &HashMap<u32, u32>) {
        for continent in &data.continents {
            for country in &continent.countries {
                for negotiation in country.transfer_market.negotiations.values() {
                    if !negotiation.is_loan {
                        continue;
                    }
                    let Some(before) = self.snapshots.get(&negotiation.player_id) else {
                        continue;
                    };
                    let nationality = before.nationality_country_id;
                    // He has to be ABROAD for this to be a homecoming. An
                    // ordinary domestic loan of a native has a home-country
                    // buyer too, and counting those made the funnel's last
                    // stage the domestic loan market.
                    if nationality == 0 || before.country_id == nationality {
                        continue;
                    }
                    if club_country.get(&negotiation.buying_club_id).copied() != Some(nationality) {
                        continue;
                    }
                    let key = (country.id, negotiation.id);
                    if self.seen_home_approaches.insert(key) {
                        self.home_approaches += 1;
                    }
                    if matches!(
                        negotiation.phase,
                        core::transfers::NegotiationPhase::MedicalAndFinalization { .. }
                    ) && self.seen_home_agreements.insert(key)
                    {
                        self.home_agreed += 1;
                    }
                }
            }
        }
    }

    /// One player's contribution to the posting funnel (C4).
    fn fold_funnel(funnel: &mut HomeFunnel, player: &Player, club: &Club, club_country_id: u32) {
        // "Abroad" by PASSPORT — the same test the mind now makes.
        if player.country_id == 0 || player.country_id == club_country_id {
            return;
        }
        funnel.abroad += 1;
        match player.mind.pressure_of(GoalKind::GoHome) {
            p if p <= 0.0 => funnel.go_home_zero += 1,
            p if p < 0.25 => funnel.go_home_low += 1,
            p if p < 0.55 => funnel.go_home_mid += 1,
            _ => funnel.go_home_high += 1,
        }
        if player.home_pull.desire >= PlayerSideCensus::HOME_DESIRE_BAR {
            funnel.with_desire += 1;
        }
        let candidate = club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .find(|c| c.player_id == player.id);
        // The ONE posting predicate, as `HomeLoanGates::is_posted` reads
        // it: the want has formed, or the club has decided where he goes.
        let has_preference = candidate
            .map(|c| c.preferred_destination != LoanDestinationPreference::Any)
            .unwrap_or(false);
        if player.home_pull.wanted || has_preference {
            funnel.posted += 1;
        }
        if let Some(candidate) = candidate
            && matches!(candidate.reason, LoanOutReason::UnsettledAbroad)
        {
            funnel.candidates += 1;
            match candidate.preferred_destination {
                LoanDestinationPreference::HomeCountry => funnel.prefers_country += 1,
                LoanDestinationPreference::HomeRegion => funnel.prefers_region += 1,
                LoanDestinationPreference::Any => funnel.prefers_any += 1,
            }
        }
    }

    /// Compare a player against yesterday, and bank whatever the
    /// comparison says.
    fn fold_move(
        &mut self,
        player_id: u32,
        now: &PlayerSnapshot,
        club_benefactor: &HashMap<u32, f32>,
        club_region: &HashMap<u32, u8>,
        permanent_recently: &HashSet<u32>,
        date: NaiveDate,
    ) {
        // The stuck cohort is sampled continuously: once a man qualifies
        // he stays in the denominator, so "share loaned next window" is a
        // rate over a fixed population rather than a moving one.
        if now.age <= Self::STUCK_MAX_AGE
            && !now.on_loan
            && now.nationality_country_id != 0
            && now.nationality_country_id != now.country_id
            && now.starter_ratio < Self::STUCK_STARTER_BAR
            && now.tenure_days >= Self::STUCK_TENURE_DAYS
        {
            self.stuck_cohort
                .entry(player_id)
                .or_insert_with(|| Self::window_index(self.day));
        }

        let Some(before) = self.snapshots.get(&player_id).copied() else {
            return;
        };
        let Some(kind) = MoveKind::classify(&before, now) else {
            return;
        };

        // Cross-border flow, split by KIND. The compatriot-loophole guard
        // is "zero change in cross-border PERMANENT flow from the reach
        // arm", and a matrix that mixed loans into it could never say so.
        if before.country_id != now.country_id {
            match kind {
                MoveKind::Permanent | MoveKind::LoanConversion => self.cross_border_permanent += 1,
                MoveKind::LoanOut => self.cross_border_loan += 1,
                MoveKind::LoanReturn => {}
            }
        }

        // A home loan that converts: he was lent here, and now the same
        // club owns him.
        if matches!(kind, MoveKind::LoanConversion) {
            for loan in self.loans_home.iter_mut() {
                if loan.player_id == player_id
                    && loan.to_club_id == now.club_id
                    && self.day.saturating_sub(loan.day) <= Self::CONVERSION_DAYS
                {
                    loan.converted = true;
                }
            }
        }

        if matches!(kind, MoveKind::LoanOut) {
            let destination = if now.nationality_country_id != 0
                && now.nationality_country_id == now.country_id
            {
                HomeDestination::HomeCountry
            } else if now.nationality_region.is_some()
                && now.nationality_region == club_region.get(&now.club_id).copied()
            {
                HomeDestination::HomeRegion
            } else {
                HomeDestination::Elsewhere
            };
            // The funnel's last stage, over every foreigner rather than
            // over the stuck cohort alone — and it is a RETURN, so he has
            // to have been outside his own country before the loan. Without
            // that clause every ordinary domestic loan of a native counted
            // as a homecoming, and the stage read 1402 against the 496
            // approaches above it.
            if matches!(destination, HomeDestination::HomeCountry)
                && before.country_id != now.nationality_country_id
            {
                self.home_loans_completed += 1;
            }
            if self.stuck_cohort.contains_key(&player_id) {
                self.stuck_cohort_loaned.insert(player_id);
                self.loans_home.push(LoanHomeMove {
                    destination,
                    converted: false,
                    day: self.day,
                    window: Self::window_index(self.day),
                    strong_home_league: self
                        .home_league_reputation
                        .get(&now.nationality_country_id)
                        .copied()
                        .unwrap_or(0)
                        >= Self::STRONG_HOME_LEAGUE,
                    player_id,
                    to_club_id: now.club_id,
                });
            }
        }

        // ONLY a permanent move carries a wage. A loan leg pays the
        // parent's deal at a ratio of ≈ 1.0 in both directions, and
        // banking it diluted every cell of the pay-cut table.
        if !matches!(kind, MoveKind::Permanent) {
            return;
        }
        if before.wage == 0 || now.wage == 0 {
            return;
        }
        // C1 — a FREE signing is not a pay cut, it is a new job. Two
        // independent tests, because either alone leaves a hole: the deal
        // he was on had to still be running (an expiry-and-resign inside
        // one tick leaves both snapshots contracted), and the market had
        // to record a `Permanent` move (a `Free` row is exactly the one
        // the wage table must never see).
        if before.contract_expiration <= date {
            self.wage_moves_dropped_free += 1;
            return;
        }
        if !permanent_recently.contains(&player_id) {
            self.wage_moves_dropped_unrecorded += 1;
            return;
        }
        let league_gap = now.league_reputation as i32 - before.league_reputation as i32;
        self.wage_moves.push(WageMove {
            ratio: now.wage as f64 / before.wage as f64,
            age: before.age,
            availability: before.availability,
            direction: match league_gap {
                g if g >= 750 => 1,
                g if g <= -750 => -1,
                _ => 0,
            },
            buyer_benefactor: club_benefactor.get(&now.club_id).copied().unwrap_or(0.0),
            league_gap,
            starter: before.starter_ratio >= Self::STARTER_SHARE,
        });
    }
}

/// Small facts the player-side census needs. Free of the harness's own
/// state so they read the way a football fact reads.
struct CensusFacts;

impl CensusFacts {
    /// What the market would say about this player if it were asked.
    ///
    /// Read loudest-first. The three quiet rungs below `Listed` are what
    /// lets the design's "no signal" cell mean what it says: a
    /// `NotNeeded` squad status, a live sell-list entry and an expiring
    /// deal are all reasons a man takes less money, and folding them into
    /// "no signal" put them in the same bucket as a settled starter.
    /// `marketed` is the club's sell list, hoisted once per club — asking
    /// `ClubTransferPlan::is_marketed` per player is a linear scan of that
    /// list, and this runs for every player in the world every day.
    fn availability_of(player: &Player, marketed: &HashSet<u32>, date: NaiveDate) -> Availability {
        if player.statuses.has(PlayerStatusType::Req) {
            Availability::Requested
        } else if player.statuses.has(PlayerStatusType::Unh) {
            Availability::Unhappy
        } else if player.statuses.has(PlayerStatusType::Lst)
            || player.statuses.has(PlayerStatusType::Loa)
        {
            Availability::Listed
        } else if player
            .contract
            .as_ref()
            .map(|c| matches!(c.squad_status, PlayerSquadStatus::NotNeeded))
            .unwrap_or(false)
        {
            Availability::NotNeeded
        } else if marketed.contains(&player.id) {
            Availability::Marketed
        } else if player
            .contract
            .as_ref()
            .map(|c| (c.expiration - date).num_days() <= PlayerSideCensus::EXPIRING_DAYS)
            .unwrap_or(false)
        {
            Availability::Expiring
        } else {
            Availability::None
        }
    }

    /// The honest anchor for a stay — a loan return re-stamps
    /// `last_transfer_date` (memory `loan_pipeline`).
    fn tenure_days(player: &Player, date: NaiveDate) -> u16 {
        StuckCareerScan::club_tenure_days(player, date)
            .unwrap_or(i64::from(u16::MAX))
            .clamp(0, i64::from(u16::MAX)) as u16
    }

    fn region_of(region: ScoutingRegion) -> u8 {
        ScoutingRegion::all()
            .iter()
            .position(|r| *r == region)
            .unwrap_or(usize::MAX) as u8
    }

    fn region_code(continent_id: u32, country_code: &str) -> u8 {
        Self::region_of(ScoutingRegion::from_country(continent_id, country_code))
    }

    fn refusal_label(cause: TermsRefusalCause) -> &'static str {
        match cause {
            TermsRefusalCause::WageDemand => "wage demand",
            TermsRefusalCause::SportingStepDown => "sporting step down",
            TermsRefusalCause::Role => "role",
            TermsRefusalCause::Place => "place",
            TermsRefusalCause::Attachment => "attachment",
            TermsRefusalCause::Career => "his career",
        }
    }

    /// Is the buyer's competition a bigger stage than the seller's? The
    /// same 750-point band the wage table's direction column uses.
    fn stage_direction(buying: u16, selling: u16) -> &'static str {
        match buying as i32 - selling as i32 {
            g if g >= 750 => "up",
            g if g <= -750 => "down",
            _ => "same",
        }
    }

    fn ownership_label(kind: OwnershipType) -> &'static str {
        match kind {
            OwnershipType::MemberOwned => "member",
            OwnershipType::LocalBusiness => "local",
            OwnershipType::Consortium => "consortium",
            OwnershipType::StateBacked => "state",
            OwnershipType::PrivateEquity => "PE",
            OwnershipType::FamilyOwned => "family",
        }
    }

    fn ambition_label(ambition: ChairmanAmbition) -> &'static str {
        match ambition {
            ChairmanAmbition::Balanced => "balanced",
            ChairmanAmbition::Ambitious => "ambitious",
            ChairmanAmbition::Reckless => "reckless",
            ChairmanAmbition::Conservative => "conservative",
        }
    }

    fn median(values: &mut [f64]) -> f64 {
        if values.is_empty() {
            return 0.0;
        }
        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
        values[values.len() / 2]
    }
}

/// Prints the three questions the player-side model exists to settle.
struct PlayerSidePrinter;

impl PlayerSidePrinter {
    fn print(census: &PlayerSideCensus) {
        println!();
        println!("── The player's side ─────────────────────────────────");

        Self::wage_census(census);
        Self::money_moves(census);
        Self::owner_inputs(census);
        Self::owners(census);
        Self::loan_home(census);
        Self::home_funnel(census);
        Self::cross_border(census);
        Self::terms(census);
    }

    /// Everything the benefactor signal reads, for the clubs it ought to
    /// be reading (C7).
    ///
    /// Two slices, because the two candidate tells disagree about who is
    /// interesting: the biggest BALANCES are what the retired cash-ratio
    /// model looked at, and the worst WAGES ÷ INCOME is what the shipped
    /// one looks at. Printing both is the only way to say which clubs
    /// each finds.
    fn owner_inputs(census: &PlayerSideCensus) {
        if census.owner_inputs.is_empty() {
            return;
        }
        let header = || {
            println!(
                "    {:<26} {:>6} {:>9} {:>9} {:>9} {:>9} {:>8} {:>8} {:>5} {:<11} {:<12}",
                "club",
                "league",
                "balance",
                "wages",
                "trailing",
                "projected",
                "idle/inc",
                "wage/inc",
                "b",
                "ownership",
                "chairman",
            );
        };
        let row = |r: &OwnerInputRow| {
            println!(
                "    {:<26} {:>6} {:>8}M {:>8}M {:>8}M {:>8}M {:>8.2} {:>8.2} {:>5.2} {:<11} {:<12}",
                r.name.chars().take(26).collect::<String>(),
                r.league_reputation,
                r.balance / 1_000_000,
                r.annual_wages / 1_000_000,
                r.trailing_income / 1_000_000,
                r.projected_income / 1_000_000,
                r.idle_over_income(),
                r.wages_over_income(),
                r.benefactor,
                r.ownership,
                r.ambition,
            );
        };

        let mut by_balance: Vec<&OwnerInputRow> = census.owner_inputs.iter().collect();
        by_balance.sort_by_key(|b| Reverse(b.balance));
        println!("  owner inputs — top 40 balances:");
        header();
        for r in by_balance.iter().take(40) {
            row(r);
        }

        let mut by_overspend: Vec<&OwnerInputRow> = census
            .owner_inputs
            .iter()
            .filter(|r| r.projected_income > 0)
            .collect();
        by_overspend.sort_by(|a, b| {
            b.wages_over_income()
                .partial_cmp(&a.wages_over_income())
                .unwrap_or(Ordering::Equal)
        });
        println!("  owner inputs — top 20 wages ÷ income:");
        header();
        for r in by_overspend.iter().take(20) {
            row(r);
        }
    }

    /// Who the world's owner-funded clubs actually are, what their cheques
    /// have bought, and what is left of the pile.
    ///
    /// The share is the first thing to read after any change to
    /// `ClubBenefactor::signal`: the DB's honest answer is a handful of
    /// clubs — five Saudi sides, Zenit, Krasnodar, Inter Miami, a few
    /// more — and anything above ≈ 2 % of the world means the signal is
    /// reading reserves as an owner again.
    fn owners(census: &PlayerSideCensus) {
        if census.benefactors.is_empty() {
            println!("  owners: no club reads as owner-funded");
            return;
        }
        let mut rows: Vec<&BenefactorRow> = census.benefactors.values().collect();
        rows.sort_by(|a, b| {
            b.benefactor
                .partial_cmp(&a.benefactor)
                .unwrap_or(Ordering::Equal)
        });
        println!(
            "  owners: {} clubs at benefactor ≥ 0.5 ({:.1}% of {} clubs)",
            rows.len(),
            100.0 * rows.len() as f64 / census.owner_inputs.len().max(1) as f64,
            census.owner_inputs.len(),
        );
        println!(
            "    {:<28} {:>6} {:>6} {:>12} {:>26}",
            "club", "league", "b", "idle cash", "envelope A/B/C used"
        );
        for row in rows.iter().take(30) {
            let used = |i: usize| -> String {
                let (granted, consumed) = row.envelopes[i];
                if granted <= 0.0 {
                    "—".to_string()
                } else {
                    format!("{:.0}%", 100.0 * consumed / granted)
                }
            };
            println!(
                "    {:<28} {:>6} {:>6.2} {:>12} {:>8} {:>8} {:>8}",
                row.name.chars().take(28).collect::<String>(),
                row.league_reputation,
                row.benefactor,
                row.idle_cash,
                used(0),
                used(1),
                used(2),
            );
        }
        for (club_id, trail) in &census.idle_trail {
            let Some(row) = census.benefactors.get(club_id) else {
                continue;
            };
            let shape: Vec<String> = trail.iter().map(|v| format!("{}", v / 1_000_000)).collect();
            println!("    drain {:<24} {}M", row.name, shape.join(" → "));
        }
    }

    /// Does the reach arm move PERMANENT business? It must not — that is
    /// the compatriot-loophole guard, and it is only a guard if it is a
    /// printed number.
    fn cross_border(census: &PlayerSideCensus) {
        println!(
            "  cross-border flow: {} permanent, {} loans",
            census.cross_border_permanent, census.cross_border_loan
        );
    }

    /// Does anybody take a cut, and who? The share of permanent moves at
    /// under 80 % of the previous wage, cell by cell.
    fn wage_census(census: &PlayerSideCensus) {
        let moves = &census.wage_moves;
        if moves.is_empty() {
            println!(
                "  wage census: no wage-bearing moves observed yet \
                 (dropped {} expired-contract, {} unrecorded)",
                census.wage_moves_dropped_free, census.wage_moves_dropped_unrecorded
            );
            return;
        }
        let cut_share = |cell: &[&WageMove]| -> f64 {
            let cuts = cell
                .iter()
                .filter(|m| m.ratio < PlayerSideCensus::CUT_RATIO)
                .count();
            100.0 * cuts as f64 / cell.len().max(1) as f64
        };
        let all: Vec<&WageMove> = moves.iter().collect();
        let mut ratios: Vec<f64> = moves.iter().map(|m| m.ratio).collect();
        println!(
            "  wage census: {} moves, {:.0}% at a cut (<0.8x), median ratio {:.2}x \
             (dropped {} expired-contract, {} unrecorded)",
            moves.len(),
            cut_share(&all),
            CensusFacts::median(&mut ratios),
            census.wage_moves_dropped_free,
            census.wage_moves_dropped_unrecorded,
        );

        // The design's three cells, named and printed as such — the read
        // in Part III is against these and nothing else.
        let pushed_28: Vec<&WageMove> = moves
            .iter()
            .filter(|m| m.availability.is_pushed() && m.age >= 28)
            .collect();
        let quiet_starters: Vec<&WageMove> = moves
            .iter()
            .filter(|m| {
                m.availability == Availability::None && m.starter && (23..=28).contains(&m.age)
            })
            .collect();
        println!(
            "    band: overall {:.0}% (want 15–25) | Unh|Req 28+ {:.0}% of {} (want ≥ 35) | \
             no-signal starters 23–28 {:.0}% of {} (want ≤ 5)",
            cut_share(&all),
            cut_share(&pushed_28),
            pushed_28.len(),
            cut_share(&quiet_starters),
            quiet_starters.len(),
        );

        println!(
            "    {:<8} {:<11} {:<8} {:<6} {:>6} {:>8} {:>8}",
            "age", "signal", "role", "dir", "n", "cut %", "median"
        );
        for band in ["≤23", "24–27", "28–30", "31+"] {
            for signal in Availability::ALL {
                for starter in [true, false] {
                    for dir in ["up", "same", "down"] {
                        let cell: Vec<&WageMove> = moves
                            .iter()
                            .filter(|m| {
                                m.age_band() == band
                                    && m.availability == signal
                                    && m.starter == starter
                                    && m.direction_label() == dir
                            })
                            .collect();
                        if cell.len() < 5 {
                            continue;
                        }
                        let mut ratios: Vec<f64> = cell.iter().map(|m| m.ratio).collect();
                        println!(
                            "    {:<8} {:<11} {:<8} {:<6} {:>6} {:>7.0}% {:>7.2}x",
                            band,
                            signal.label(),
                            if starter { "starter" } else { "squad" },
                            dir,
                            cell.len(),
                            cut_share(&cell),
                            CensusFacts::median(&mut ratios),
                        );
                    }
                }
            }
        }
    }

    /// Money out of a weak league into a strong one's players. Two ratios
    /// decide membership — owner funding and the league gap — so the Gulf,
    /// Russia and MLS appear or do not appear on their own.
    fn money_moves(census: &PlayerSideCensus) {
        let cell: Vec<&WageMove> = census
            .wage_moves
            .iter()
            .filter(|m| m.is_money_move())
            .collect();
        if cell.is_empty() {
            println!("  money moves: none — no benefactor club bought out of a stronger league");
            return;
        }
        let mut multiples: Vec<f64> = cell.iter().map(|m| m.ratio).collect();
        let mut ages: Vec<f64> = cell.iter().map(|m| m.age as f64).collect();
        let under_26 = cell.iter().filter(|m| m.age < 26).count();
        println!(
            "  money moves: {} — median age {:.0}, {:.0}% under 26, median wage multiple {:.1}x",
            cell.len(),
            CensusFacts::median(&mut ages),
            100.0 * under_26 as f64 / cell.len() as f64,
            CensusFacts::median(&mut multiples),
        );
    }

    /// Every stage between "he is abroad" and "a club at home signed him"
    /// (C4). One line per stage, so a dead cell names its own cause.
    fn home_funnel(census: &PlayerSideCensus) {
        let funnel = &census.funnel;
        if funnel.abroad == 0 {
            println!("  home funnel: nobody is abroad yet");
            return;
        }
        let pct = |n: usize| 100.0 * n as f64 / funnel.abroad as f64;
        println!("  home funnel (stock, today):");
        println!(
            "    {:<34} {:>7}",
            "foreigners abroad (passport)", funnel.abroad
        );
        println!(
            "    {:<34} {:>7} ({:.1}%)",
            "…home pull ≥ 0.4",
            funnel.with_desire,
            pct(funnel.with_desire)
        );
        println!(
            "    {:<34} {:>7} ({:.1}%)",
            "…posted to the world",
            funnel.posted,
            pct(funnel.posted)
        );
        println!(
            "    {:<34} {:>7} ({:.1}%)  country {} / region {} / any {}",
            "…UnsettledAbroad loan candidates",
            funnel.candidates,
            pct(funnel.candidates),
            funnel.prefers_country,
            funnel.prefers_region,
            funnel.prefers_any,
        );
        println!(
            "    {:<34} 0 {:>6} | <0.25 {:>6} | <0.55 {:>6} | ≥0.55 {:>6}",
            "GoHome pressure",
            funnel.go_home_zero,
            funnel.go_home_low,
            funnel.go_home_mid,
            funnel.go_home_high,
        );
        println!("  home funnel (flow, cumulative):");
        println!(
            "    {:<34} {:>7}",
            "loans opened by a home club", census.home_approaches
        );
        println!("    {:<34} {:>7}", "…agreed", census.home_agreed);
        println!(
            "    {:<34} {:>7}",
            "…landed him in his own country", census.home_loans_completed
        );
    }

    /// The stuck foreign prospect: is he lent, and does he go home?
    fn loan_home(census: &PlayerSideCensus) {
        if census.stuck_cohort.is_empty() {
            println!("  loan home: no stuck foreign U23 cohort yet");
            return;
        }
        let loaned = census.stuck_cohort_loaned.len();
        let home = census
            .loans_home
            .iter()
            .filter(|l| l.destination == HomeDestination::HomeCountry)
            .count();
        let region = census
            .loans_home
            .iter()
            .filter(|l| l.destination == HomeDestination::HomeRegion)
            .count();
        let moved = census.loans_home.len().max(1);
        println!(
            "  loan home: cohort {} stuck foreign U23, {} moved ({:.0}%)",
            census.stuck_cohort.len(),
            loaned,
            100.0 * loaned as f64 / census.stuck_cohort.len() as f64,
        );
        println!(
            "    destinations: {:.0}% home country, {:.0}% home region, {:.0}% elsewhere",
            100.0 * home as f64 / moved as f64,
            100.0 * region as f64 / moved as f64,
            100.0 * (moved - home - region) as f64 / moved as f64,
        );

        // C5 — conversions have a denominator, and it is not "every loan
        // ever made". A loan runs to its season's end and only then can
        // its option be taken, so a 400-day run's second window has not
        // had the chance and counting it read 1 % of nothing.
        let matured: Vec<&LoanHomeMove> = census
            .loans_home
            .iter()
            .filter(|l| census.day.saturating_sub(l.day) >= PlayerSideCensus::OPTION_MATURES_DAYS)
            .collect();
        let converted = matured.iter().filter(|l| l.converted).count();
        if matured.is_empty() {
            println!(
                "    conversions: no loan has reached its option date yet ({} days run)",
                census.day
            );
        } else {
            println!(
                "    conversions: {}/{} loans past their option date ({:.0}%, want ≥ 25)",
                converted,
                matured.len(),
                100.0 * converted as f64 / matured.len() as f64,
            );
        }

        // The design's band is written for men whose own top flight is
        // worth going back to. Split it, because the other half SHOULD
        // read near zero home moves — a Ghanaian at a Premier League club
        // is loaned inside Europe, and the level gates say so.
        for (label, strong) in [("home league ≥ 6000", true), ("weak home league", false)] {
            let cell: Vec<&LoanHomeMove> = census
                .loans_home
                .iter()
                .filter(|l| l.strong_home_league == strong)
                .collect();
            if cell.is_empty() {
                continue;
            }
            let at_home = cell
                .iter()
                .filter(|l| l.destination == HomeDestination::HomeCountry)
                .count();
            let in_region = cell
                .iter()
                .filter(|l| l.destination == HomeDestination::HomeRegion)
                .count();
            println!(
                "    {:<20} {:>5} loans, {:.0}% home country, {:.0}% home region",
                label,
                cell.len(),
                100.0 * at_home as f64 / cell.len() as f64,
                100.0 * in_region as f64 / cell.len() as f64,
            );
        }

        // …and the promise the band is actually about: he qualifies in one
        // window, and is he lent in the NEXT one?
        let mut by_window: Vec<(u32, usize, usize)> = Vec::new();
        for (player_id, qualified_in) in &census.stuck_cohort {
            let loaned_next = census
                .loans_home
                .iter()
                .any(|l| l.player_id == *player_id && l.window <= qualified_in + 1);
            match by_window.iter_mut().find(|(w, _, _)| w == qualified_in) {
                Some(row) => {
                    row.1 += 1;
                    row.2 += usize::from(loaned_next);
                }
                None => by_window.push((*qualified_in, 1, usize::from(loaned_next))),
            }
        }
        by_window.sort_by_key(|(w, _, _)| *w);
        for (window, cohort, next) in by_window {
            println!(
                "    window {:<3} cohort {:>4}, loaned by the next window {:>4} ({:.0}%)",
                window,
                cohort,
                next,
                100.0 * next as f64 / cohort.max(1) as f64,
            );
        }
    }

    /// Whose decision killed the deal, and by how much — split loan /
    /// permanent and up / same / down, because a flat table read
    /// `WageDemand` 97 % of everything and hid the fact that a loan
    /// negotiates no wage at all.
    fn terms(census: &PlayerSideCensus) {
        let (agreed_total, refused_total) = census.terms.totals();
        let total = agreed_total + refused_total;
        if total == 0 {
            println!("  personal terms: nothing resolved yet");
            return;
        }
        println!(
            "  personal terms: {} agreed, {} refused ({:.0}% agreed)",
            agreed_total,
            refused_total,
            100.0 * agreed_total as f64 / total as f64,
        );
        let mut cells: Vec<(&(&'static str, &'static str), &TermsCell)> =
            census.terms.cells.iter().collect();
        cells.sort_by_key(|((kind, dir), _)| (*kind, *dir));
        for ((kind, dir), cell) in cells {
            let refused: usize = cell.refused.values().sum();
            let resolved = cell.agreed + refused;
            if resolved == 0 {
                continue;
            }
            let mut causes: Vec<(&&str, &usize)> = cell.refused.iter().collect();
            causes.sort_by(|a, b| b.1.cmp(a.1));
            let top: Vec<String> = causes
                .iter()
                .take(3)
                .map(|(cause, count)| {
                    format!(
                        "{cause} {:.0}%",
                        100.0 * **count as f64 / refused.max(1) as f64
                    )
                })
                .collect();
            let mut demand = cell.demand_ratios.clone();
            let mut over_level = cell.reservation_over_level.clone();
            println!(
                "    {:<5} {:<5} {:>6} resolved, {:>3.0}% agreed | demand÷offered {:>5.2}x, \
                 reservation÷level {:>5.2}x | {}",
                kind,
                dir,
                resolved,
                100.0 * cell.agreed as f64 / resolved as f64,
                CensusFacts::median(&mut demand),
                CensusFacts::median(&mut over_level),
                top.join(", "),
            );
        }
    }
}

// ---------------------------------------------------------------------
// Loan asset census (WI-0b)
// ---------------------------------------------------------------------

/// One live loan, priced the way the guard prices it.
///
/// The loan volume counters and the who-lends-to-whom matrix could both
/// look perfectly healthy while the market lent a nine-figure teenager to
/// a second-division club for nothing: neither of them reads the ASSET.
/// These columns do — what the loanee is worth against the borrower's
/// year, what his wage is against its payroll, and how far above the
/// borrower's own best he sits.
#[derive(Debug, Clone)]
struct LoanAssetRow {
    season: u16,
    player_name: String,
    age: u8,
    ability: u8,
    value: f64,
    label: &'static str,
    parent_name: String,
    parent_tier: &'static str,
    parent_band: &'static str,
    /// Loanee CA minus his parent club's key-player floor in his group —
    /// positive means the parent reads him as a key man. `None` when the
    /// parent is outside the simulated world: a
    /// zero there would read as "exactly at the key floor" and quietly
    /// inflate every count built on it.
    over_parent_key_floor: Option<i16>,
    /// The parent's own first choice in that shirt, and whether the
    /// player himself asked to go — the pair the acceptance target
    /// "loans of first-choice players without `Req` from Continental+
    /// parents → 0" is counted on. `None` for an unreachable parent.
    parent_first_choice: Option<bool>,
    player_requested: bool,
    /// He is genuinely below his parent's own regular floor — the
    /// development pathway the guard must not close.
    below_parent_regular: Option<bool>,
    borrower_name: String,
    borrower_tier: &'static str,
    borrower_band: &'static str,
    borrower_income: i64,
    borrower_wage_bill: i64,
    /// Value ÷ the borrower's annualised income. Above 1.0 the club is
    /// borrowing an asset worth more than everything it earns in a year.
    weight: f64,
    /// The borrower's share of his wage ÷ its whole wage bill.
    wage_share: f64,
    /// Loanee CA minus the borrower's best in his group.
    over_borrower_best: i16,
    /// Senior caps, and the division the borrower plays in (1 = top
    /// flight, 0 = no senior league) — what the level floor is read on.
    caps: u16,
    borrower_division: u8,
}

/// A youth-registered player whose observable level clears the first
/// team's own promotion floor by the margin — the trap the placement and
/// promotion guards exist to empty.
#[derive(Debug, Clone)]
struct TrapRow {
    player_name: String,
    club_name: String,
    squad: String,
    level: u8,
    floor: u8,
    days_clear: u32,
    /// The gates `rebalance_squads` reads on the promotion branch. `Lst`
    /// closes it outright; `Loa` only closes it when the margin is not
    /// cleared, which by this census's own definition it always is. Held
    /// here so the census says WHICH gate held each man rather than
    /// leaving it to be re-derived from file:line.
    listed: bool,
    loan_intent: bool,
    age: u8,
}

#[derive(Debug, Default)]
struct LoanAssetCensus {
    /// Every loan seen at least once, profiled on the first tick it is
    /// live. Keyed so a loan is never counted twice as it runs.
    rows: Vec<LoanAssetRow>,
    seen: HashSet<(u32, u32, u32, Option<NaiveDate>)>,
    /// player_id → the day his level first cleared the promotion floor by
    /// the margin while registered below the first team.
    trap_since: HashMap<u32, u32>,
    /// The trap census as of the latest observation.
    trap: Vec<TrapRow>,
}

impl LoanAssetCensus {
    /// Observable level over the first team's promotion floor at which a
    /// youth registration is a TRAP rather than a judgement call. Mirrors
    /// `squad.rs`'s `PROMOTION_CLEAR_MARGIN`.
    const TRAP_MARGIN: u8 = 8;
    /// The floor `rebalance_squads` uses for a group the first team is
    /// SHORT at — mirrored from `squad.rs`'s `DEPTH_GAP_FLOOR`.
    const DEPTH_GAP_FLOOR: u8 = 60;

    /// Below this many first-team players a group is short — mirrored
    /// from `squad.rs`'s `MIN_MAIN_DEPTH`.
    fn min_main_depth(group: PlayerFieldPositionGroup) -> usize {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => 2,
            PlayerFieldPositionGroup::Defender => 6,
            PlayerFieldPositionGroup::Midfielder => 6,
            PlayerFieldPositionGroup::Forward => 4,
        }
    }

    fn observe(&mut self, data: &SimulatorData, day: u32) {
        let date = data.date.date();
        // Calendar year of the tick — enough to split the census by
        // season without re-deriving a country's own calendar.
        let season = date.format("%Y").to_string().parse::<u16>().unwrap_or(0);
        let mut trap = Vec::new();

        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    // A club with NO first team has no promotion to be
                    // trapped out of — `rebalance_squads` returns on the
                    // spot for it. Falling back to `teams.first()` here
                    // made the youth squad its own promotion bar and
                    // flagged every boy in it against his own team-mates.
                    let first_team = club.teams.main();
                    let main = match first_team.or_else(|| club.teams.teams.first()) {
                        Some(t) => t,
                        None => continue,
                    };
                    let borrower_league = main
                        .league_id
                        .and_then(|lid| country.leagues.leagues.iter().find(|l| l.id == lid));
                    let borrower_league_rep = borrower_league.map(|l| l.reputation).unwrap_or(0);
                    let borrower_division = borrower_league.map(|l| l.settings.tier).unwrap_or(0);

                    // ---- the trap census ------------------------------
                    //
                    // The bar has to be the promoter's own, or the census
                    // measures a trap that is not there: `rebalance_squads`
                    // does NOT promote into a group the first team is short
                    // at on "better than the worst man here" — it demands
                    // `DEPTH_GAP_FLOOR`, because a short group has no
                    // depth chart to be better than. Reading `worst + 1`
                    // for those groups flags every academy boy at every
                    // small club.
                    let floors: Vec<(PlayerFieldPositionGroup, u8)> = first_team
                        .into_iter()
                        .flat_map(|first_team| {
                            PlayerFieldPositionGroup::ALL.iter().map(move |&group| {
                                let levels: Vec<u8> = first_team
                                    .players
                                    .iter()
                                    .filter(|p| p.position().position_group() == group)
                                    .map(AbilityEstimator::observable_level)
                                    .collect();
                                if levels.len() < Self::min_main_depth(group) {
                                    return (group, Self::DEPTH_GAP_FLOOR);
                                }
                                let worst = levels.iter().copied().min().unwrap_or(0);
                                (group, worst.saturating_add(1))
                            })
                        })
                        .collect();
                    for team in &club.teams.teams {
                        if !team.team_type.is_youth() {
                            continue;
                        }
                        for player in team.players.iter() {
                            if player.is_on_loan() || player.contract.is_none() {
                                continue;
                            }
                            let group = player.position().position_group();
                            // No first team, no floor — nothing to be
                            // trapped out of.
                            let Some(floor) =
                                floors.iter().find(|(g, _)| *g == group).map(|(_, f)| *f)
                            else {
                                continue;
                            };
                            let level = AbilityEstimator::observable_level(player);
                            if level < floor.saturating_add(Self::TRAP_MARGIN) {
                                self.trap_since.remove(&player.id);
                                continue;
                            }
                            let since = *self.trap_since.entry(player.id).or_insert(day);
                            trap.push(TrapRow {
                                player_name: player.full_name.to_string(),
                                club_name: club.name.clone(),
                                squad: format!("{:?}", team.team_type),
                                listed: player.statuses.has(PlayerStatusType::Lst),
                                loan_intent: player.statuses.has(PlayerStatusType::Loa),
                                age: player.age(date),
                                level,
                                floor,
                                days_clear: day.saturating_sub(since),
                            });
                        }
                    }

                    // ---- the live-loan profile ------------------------
                    let borrower_income = club.finance.estimated_annual_income(date);
                    let borrower_wage_bill: i64 = club
                        .teams
                        .iter()
                        .map(|t| t.get_annual_salary() as i64)
                        .sum();
                    for team in &club.teams.teams {
                        for player in team.players.iter() {
                            let Some(loan) = player.contract_loan.as_ref() else {
                                continue;
                            };
                            let Some(parent_id) = loan.loan_from_club_id else {
                                continue;
                            };
                            if !self
                                .seen
                                .insert((player.id, parent_id, club.id, loan.started))
                            {
                                continue;
                            }
                            // Day zero is the world as the source database
                            // describes it — those loans are records, not
                            // decisions the market made, and their
                            // borrowers have no finance history yet to
                            // price them against. Seed the set so they are
                            // never re-profiled later, and profile nothing.
                            if day == 0 {
                                continue;
                            }
                            let group = player.position().position_group();
                            let borrower_best = main
                                .players
                                .iter()
                                .filter(|p| {
                                    p.position().position_group() == group && !p.is_on_loan()
                                })
                                .map(|p| p.player_attributes.current_ability)
                                .max()
                                .unwrap_or(0);
                            let parent = data.club(parent_id);
                            let (parent_league_rep, parent_club_rep) = parent
                                .zip(data.country_by_club(parent_id))
                                .map(|(c, nation)| {
                                    PlayerValuationCalculator::seller_context(nation, c)
                                })
                                .unwrap_or((0, 0));
                            let parent_main = parent
                                .and_then(|c| c.teams.main().or_else(|| c.teams.teams.first()));
                            let parent_anchor = parent_main.map(|t| {
                                ClubLevelAnchor::for_reputation(t.reputation.overall_score())
                            });
                            let value = player.value(date, parent_league_rep, parent_club_rep);
                            let ability = player.player_attributes.current_ability;
                            self.rows.push(LoanAssetRow {
                                season,
                                player_name: player.full_name.to_string(),
                                age: OpeningLoans::age(player.birth_date, date),
                                ability,
                                value,
                                label: player
                                    .contract
                                    .as_ref()
                                    .map(|c| MarketCensus::squad_status_label(&c.squad_status))
                                    .unwrap_or("none"),
                                parent_name: parent
                                    .map(|c| c.name.clone())
                                    .unwrap_or_else(|| format!("#{parent_id}")),
                                parent_tier: parent_main
                                    .map(|t| Self::tier_label(t.reputation.level()))
                                    .unwrap_or("unknown"),
                                parent_band: league_band(parent_league_rep),
                                over_parent_key_floor: parent_anchor
                                    .map(|a| ability as i16 - a.key_floor(group)),
                                parent_first_choice: parent.map(|c| {
                                    let anchor = parent_anchor.expect("resolved parent has a main");
                                    // Rank across the parent's own
                                    // first-team depth chart — Main plus
                                    // the youth squads it registers its
                                    // own boys in, which is the reading
                                    // `PipelineProcessor::position_group_rank`
                                    // performs inside the engine.
                                    let better = c
                                        .teams
                                        .teams
                                        .iter()
                                        .filter(|t| {
                                            matches!(t.team_type, TeamType::Main)
                                                || t.team_type.is_youth()
                                        })
                                        .flat_map(|t| t.players.iter())
                                        .filter(|p| {
                                            p.position().position_group() == group
                                                && p.player_attributes.current_ability > ability
                                        })
                                        .count();
                                    ability as i16 >= anchor.key_floor(group)
                                        && better < group.typical_starters()
                                }),
                                player_requested: player.statuses.has(PlayerStatusType::Req),
                                below_parent_regular: parent_anchor
                                    .map(|a| (ability as i16) < a.regular_floor(group)),
                                borrower_name: club.name.clone(),
                                borrower_tier: Self::tier_label(main.reputation.level()),
                                borrower_band: league_band(borrower_league_rep),
                                borrower_income,
                                borrower_wage_bill,
                                weight: if borrower_income > 0 {
                                    value / borrower_income as f64
                                } else {
                                    0.0
                                },
                                wage_share: if borrower_wage_bill > 0 {
                                    loan.salary as f64 / borrower_wage_bill as f64
                                } else {
                                    0.0
                                },
                                over_borrower_best: ability as i16 - borrower_best as i16,
                                caps: player.player_attributes.international_apps,
                                borrower_division,
                            });
                        }
                    }
                }
            }
        }
        self.trap = trap;
    }

    fn tier_label(level: ReputationLevel) -> &'static str {
        match level {
            ReputationLevel::Elite => "elite",
            ReputationLevel::Continental => "continental",
            ReputationLevel::National => "national",
            ReputationLevel::Regional => "regional",
            ReputationLevel::Local => "local",
            ReputationLevel::Amateur => "amateur",
        }
    }
}

/// Prints the loan asset census. Separate from the collector so the
/// harness's "collect while running, print on a cadence" shape holds.
struct LoanAssetPrinter;

impl LoanAssetPrinter {
    /// Percentage share, guarding the empty-census divide.
    fn share(part: usize, whole: usize) -> f64 {
        if whole == 0 {
            0.0
        } else {
            part as f64 / whole as f64 * 100.0
        }
    }

    const TIERS: [&'static str; 6] = [
        "elite",
        "continental",
        "national",
        "regional",
        "local",
        "amateur",
    ];
    const TOP_ROWS: usize = 20;

    fn print(census: &LoanAssetCensus) {
        println!("\n================ LOAN ASSET CENSUS ================");
        println!("loans profiled: {}", census.rows.len());
        if census.rows.is_empty() {
            Self::print_trap(census);
            return;
        }
        Self::print_tier_matrix(census);
        Self::print_division_matrix(census);
        Self::print_band_matrix(census);
        Self::print_quantiles(census);
        Self::print_top_by_value(census);
        Self::print_trap(census);
    }

    fn print_tier_matrix(census: &LoanAssetCensus) {
        let mut seasons: Vec<u16> = census.rows.iter().map(|r| r.season).collect();
        seasons.sort_unstable();
        seasons.dedup();
        let per_season: Vec<String> = seasons
            .iter()
            .map(|s| {
                format!(
                    "{s}={}",
                    census.rows.iter().filter(|r| r.season == *s).count()
                )
            })
            .collect();
        println!("  loans by season: {}", per_season.join("  "));
        println!("\n-- loan matrix: parent tier → borrower tier --");
        print!("{:<14}", "parent\\borrow");
        for tier in Self::TIERS {
            print!("{:>13}", tier);
        }
        println!();
        for from in Self::TIERS {
            print!("{:<14}", from);
            for to in Self::TIERS {
                let n = census
                    .rows
                    .iter()
                    .filter(|r| r.parent_tier == from && r.borrower_tier == to)
                    .count();
                print!("{:>13}", n);
            }
            println!();
        }
    }

    /// Where loanees play, by the borrower's DIVISION — and how often a
    /// capped international is sent under the second one, the case the
    /// level floor exists to close.
    fn print_division_matrix(census: &LoanAssetCensus) {
        println!("\n-- loans by borrower division (level floor census) --");
        let line = |label: &str, min_caps: u16| {
            let rows: Vec<&LoanAssetRow> =
                census.rows.iter().filter(|r| r.caps >= min_caps).collect();
            let at = |pick: &dyn Fn(u8) -> bool| {
                rows.iter().filter(|r| pick(r.borrower_division)).count()
            };
            let below_second = at(&|d| d >= 3);
            println!(
                "  {:<12} n={:<5} d1={:<5} d2={:<5} d3={:<5} d4+={:<5} none={:<4} below d2: {:.1}%",
                label,
                rows.len(),
                at(&|d| d == 1),
                at(&|d| d == 2),
                at(&|d| d == 3),
                at(&|d| d >= 4),
                at(&|d| d == 0),
                Self::share(below_second, rows.len()),
            );
        };
        line("all loans", 0);
        line("capped 10+", 10);
        line("capped 30+", 30);
    }

    fn print_band_matrix(census: &LoanAssetCensus) {
        println!("\n-- loan matrix: parent league band → borrower league band --");
        for from in BandLadder::RUNGS {
            let out: Vec<String> = BandLadder::RUNGS
                .iter()
                .filter_map(|to| {
                    let n = census
                        .rows
                        .iter()
                        .filter(|r| r.parent_band == from && r.borrower_band == *to)
                        .count();
                    (n > 0).then(|| format!("{to}={n}"))
                })
                .collect();
            if !out.is_empty() {
                println!("  {:<20} → {}", from, out.join("  "));
            }
        }
    }

    fn print_quantiles(census: &LoanAssetCensus) {
        println!("\n-- asset profile of every loan (quantiles) --");
        Self::quantile_line(
            "value / borrower annual income",
            census.rows.iter().map(|r| r.weight).collect(),
        );
        Self::quantile_line(
            "borrower wage share / wage bill",
            census.rows.iter().map(|r| r.wage_share).collect(),
        );
        Self::quantile_line(
            "loanee CA - borrower best   ",
            census
                .rows
                .iter()
                .map(|r| r.over_borrower_best as f64)
                .collect(),
        );
        // Every reading below that needs the parent's own level is
        // restricted to loans whose parent is in the simulated world:
        // counting him as "exactly at the key floor" would invent
        // agreement out of missing data.
        let resolved: Vec<&LoanAssetRow> = census
            .rows
            .iter()
            .filter(|r| r.over_parent_key_floor.is_some())
            .collect();
        Self::quantile_line(
            "loanee CA - parent key floor",
            resolved
                .iter()
                .filter_map(|r| r.over_parent_key_floor.map(|v| v as f64))
                .collect(),
        );
        Self::quantile_line(
            "age                         ",
            census.rows.iter().map(|r| r.age as f64).collect(),
        );
        let over_weight = census.rows.iter().filter(|r| r.weight > 1.0).count();
        let over_gap = census
            .rows
            .iter()
            .filter(|r| r.over_borrower_best > 25)
            .count();
        println!(
            "  loans with weight > 1.0: {over_weight}  [target 0]   \
             CA-over-borrower-best > 25: {over_gap} ({:.1}%)   \
             parent resolvable on {} of {} rows",
            ReportPrinter::pct(over_gap, census.rows.len()),
            resolved.len(),
            census.rows.len(),
        );
        // The second named target: a club does not lend its own starter
        // unless he asked to go.
        let starters_lent = resolved
            .iter()
            .filter(|r| {
                r.parent_first_choice == Some(true)
                    && !r.player_requested
                    && matches!(r.parent_tier, "elite" | "continental")
            })
            .count();
        // …and the pathway that must survive: a genuinely below-level
        // U23 going from a big club to National football or better.
        let pathway = resolved
            .iter()
            .filter(|r| {
                r.below_parent_regular == Some(true)
                    && r.age <= 23
                    && matches!(r.parent_tier, "elite" | "continental")
                    && matches!(r.borrower_tier, "elite" | "continental" | "national")
            })
            .count();
        println!(
            "  first-choice loans without Req from a Continental+ parent: {starters_lent}  \
             [target 0]   Elite/Continental → National+ development loans: {pathway}  \
             [target >= 85% of the OFF arm]",
        );
        // Name them. A residual on this target is a path that reached a
        // loan intent without consulting the parent-side veto, and the
        // only way to find which one is to see who it moved.
        for row in resolved.iter().filter(|r| {
            r.parent_first_choice == Some(true)
                && !r.player_requested
                && matches!(r.parent_tier, "elite" | "continental")
        }) {
            println!(
                "    ! {:<24} {:>3}y ca {:>3}  {} ({}) → {} ({})  over-key {}  [{}]",
                row.player_name,
                row.age,
                row.ability,
                row.parent_name,
                row.parent_tier,
                row.borrower_name,
                row.borrower_tier,
                row.over_parent_key_floor
                    .map(|v| format!("{v:+}"))
                    .unwrap_or_else(|| "?".to_string()),
                row.label,
            );
        }
        let mut by_label: HashMap<&'static str, usize> = HashMap::new();
        for row in &census.rows {
            *by_label.entry(row.label).or_insert(0) += 1;
        }
        println!("  label at departure: {}", ReportPrinter::top(&by_label, 8));
    }

    fn quantile_line(name: &str, mut values: Vec<f64>) {
        if values.is_empty() {
            return;
        }
        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
        let at = |q: f64| values[((values.len() - 1) as f64 * q).round() as usize];
        println!(
            "  {name}  p10 {:>8.2}  p50 {:>8.2}  p90 {:>8.2}  p95 {:>8.2}  max {:>8.2}",
            at(0.10),
            at(0.50),
            at(0.90),
            at(0.95),
            at(1.0),
        );
    }

    fn print_top_by_value(census: &LoanAssetCensus) {
        let mut rows: Vec<&LoanAssetRow> = census.rows.iter().collect();
        rows.sort_by(|a, b| b.value.partial_cmp(&a.value).unwrap_or(Ordering::Equal));
        println!("\n-- top {} loans by loanee value --", Self::TOP_ROWS);
        for row in rows.into_iter().take(Self::TOP_ROWS) {
            println!(
                "  {:<24} {:>3}y ca {:>3}  {:>7.1}M  {} ({}) → {} ({}, income {:.1}M, \
                 wages {:.1}M)  weight {:.2}  wage share {:.2}  over-best {:+}  \
                 over-key {}  [{}]",
                row.player_name,
                row.age,
                row.ability,
                row.value / 1_000_000.0,
                row.parent_name,
                row.parent_tier,
                row.borrower_name,
                row.borrower_tier,
                row.borrower_income as f64 / 1_000_000.0,
                row.borrower_wage_bill as f64 / 1_000_000.0,
                row.weight,
                row.wage_share,
                row.over_borrower_best,
                row.over_parent_key_floor
                    .map(|v| format!("{v:+}"))
                    .unwrap_or_else(|| "?".to_string()),
                row.label,
            );
        }
    }

    fn print_trap(census: &LoanAssetCensus) {
        println!(
            "\n-- trap census: youth-registered above the main promotion floor + {} --",
            LoanAssetCensus::TRAP_MARGIN
        );
        println!("  players: {}  [target ~0 from day 30]", census.trap.len());
        let listed = census.trap.iter().filter(|r| r.listed).count();
        let loan = census
            .trap
            .iter()
            .filter(|r| r.loan_intent && !r.listed)
            .count();
        let clean = census.trap.len() - listed - loan;
        println!(
            "  held by Lst: {listed}  |  by Loa alone: {loan}  |  NO status gate at all:              {clean} ({:.1}%)",
            LoanAssetPrinter::share(clean, census.trap.len())
        );
        let overage = census.trap.iter().filter(|r| r.age >= 21).count();
        println!(
            "  aged 21+: {overage} ({:.1}%)",
            LoanAssetPrinter::share(overage, census.trap.len())
        );
        let mut rows: Vec<&TrapRow> = census.trap.iter().collect();
        rows.sort_by_key(|r| Reverse(r.days_clear));
        for row in rows.into_iter().take(Self::TOP_ROWS) {
            println!(
                "  {:<24} {:<22} {:<5} {:>2}y level {:>3} vs floor {:>3}  clear {:>4}d                   lst={} loa={}",
                row.player_name,
                row.club_name,
                row.squad,
                row.age,
                row.level,
                row.floor,
                row.days_clear,
                row.listed,
                row.loan_intent,
            );
        }
    }
}

/// Day-0 placement census: per ODB club, players registered in a youth
/// bucket whose current ability already clears the club's own senior bar.
///
/// The only number in this whole file that can be checked before a single
/// tick, and the one the placement fix is measured on.
struct PlacementCensus;

impl PlacementCensus {
    const TOP_ROWS: usize = 20;

    fn report(data: &SimulatorData, odb_clubs: &HashSet<u32>) {
        let date = data.date.date();
        let mut offenders: Vec<(String, String, String, u8, i16)> = Vec::new();
        let mut clubs_with_youth = 0usize;
        let mut clubs_offending = 0usize;

        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    let Some(main) = club.teams.main() else {
                        continue;
                    };
                    if !club.teams.teams.iter().any(|t| t.team_type.is_youth()) {
                        continue;
                    }
                    // ODB-backed clubs only. A club with no record in the
                    // source database has its whole squad — youth included
                    // — minted by the procedural generator, so there is no
                    // placement decision to get wrong there.
                    if !odb_clubs.contains(&club.id) {
                        continue;
                    }
                    clubs_with_youth += 1;
                    // The WI-1 definition, re-derived on the hydrated
                    // world: the club's own record where it is deep enough
                    // to state a bar, its divisional rotation band where it
                    // is not.
                    let anchor = ClubLevelAnchor::for_reputation(main.reputation.overall_score());
                    let floors: Vec<(PlayerFieldPositionGroup, i16, usize, i16)> =
                        PlayerFieldPositionGroup::ALL
                            .iter()
                            .map(|&group| {
                                let depth = group.main_depth_cap();
                                let anchor_floor = anchor.rotation_floor(group);
                                let mut established: Vec<u8> = club
                                    .teams
                                    .teams
                                    .iter()
                                    .flat_map(|t| t.players.iter())
                                    .filter(|p| {
                                        p.position().position_group() == group
                                            && date.year() - p.birth_date.year() >= 21
                                    })
                                    .map(|p| p.player_attributes.current_ability)
                                    .collect();
                                let n = established.len();
                                if n < depth {
                                    return (group, anchor_floor, n, anchor_floor);
                                }
                                established.sort_unstable_by(|a, b| b.cmp(a));
                                let measured = established[depth - 1] as i16;
                                (group, measured.min(anchor_floor), n, anchor_floor)
                            })
                            .collect();
                    let mut club_offends = false;
                    for team in &club.teams.teams {
                        if !team.team_type.is_youth() {
                            continue;
                        }
                        for player in team.players.iter() {
                            let group = player.position().position_group();
                            let (floor, seniors, anchor_floor) = floors
                                .iter()
                                .find(|(g, _, _, _)| *g == group)
                                .map(|(_, f, n, a)| (*f, *n, *a))
                                .unwrap_or((i16::MAX, 0, i16::MAX));
                            let ca = player.player_attributes.current_ability as i16;
                            if ca >= floor {
                                club_offends = true;
                                offenders.push((
                                    format!("{} #{}", player.full_name, player.id),
                                    club.name.clone(),
                                    format!(
                                        "{:?} {:?} seniors={seniors} anchor={anchor_floor}",
                                        team.team_type, group
                                    ),
                                    player.player_attributes.current_ability,
                                    floor,
                                ));
                            }
                        }
                    }
                    if club_offends {
                        clubs_offending += 1;
                    }
                }
            }
        }

        println!("\n-- day-0 placement census: first-team-calibre players in a youth bucket --");
        println!(
            "  offending players: {}   clubs: {} of {} ODB-backed clubs with a youth squad  [target 0]",
            offenders.len(),
            clubs_offending,
            clubs_with_youth,
        );
        offenders.sort_by_key(|o| Reverse(o.3));
        for (player, club, squad, ca, floor) in offenders.into_iter().take(Self::TOP_ROWS) {
            println!("  {player:<32} {club:<24} {squad:<48} ca {ca:>3} vs senior floor {floor:>3}");
        }
    }
}
// ---------------------------------------------------------------------
// Stranded listings
// ---------------------------------------------------------------------

/// A seller-listed player as he stood yesterday — the "before" his exit
/// is read against, since the contract is gone by the time he is freed.
#[derive(Debug, Clone, Copy)]
struct ListedSnapshot {
    club_id: u32,
    salary: u32,
    expiration: NaiveDate,
    listed_date: NaiveDate,
}

/// Where a man who came off the list is standing today.
#[derive(Debug, Clone, Copy)]
struct ListedPlacement {
    club_id: u32,
    contracted: bool,
    loan_parent_share: Option<u8>,
}

/// Where a transfer-listed player ends up. Running: a release clears the
/// contract a day before the pool sweep writes the history row, so an
/// exit is held until the world says which door he went through.
#[derive(Debug, Default)]
struct StrandedCensus {
    listed: HashMap<u32, ListedSnapshot>,
    /// Came off the list, not yet placed: the snapshot and the day.
    pending: HashMap<u32, (ListedSnapshot, u32)>,
    exits: BTreeMap<&'static str, usize>,
    releases_by_reason: BTreeMap<String, usize>,
    /// Wages left on the deal each released listed man walked away from.
    release_carry: Vec<f64>,
    /// Parent's share of the wage (%) on each loan a listed man left on.
    loan_parent_share: Vec<u8>,
    /// Every free-pool history row in the world, by reason.
    all_free_reasons: BTreeMap<String, usize>,
    seen_free_rows: HashSet<(u32, NaiveDate)>,
}

impl StrandedCensus {
    /// Days an unplaced exit waits for its history row before it is
    /// written off as unresolved.
    const RESOLVE_DAYS: u32 = 7;
    /// How far back a free-pool history row still counts as today's.
    const RECENT_ROW_DAYS: i64 = 3;

    fn observe(&mut self, data: &SimulatorData, day: u32) {
        let date = data.date.date();

        let mut listings: HashMap<u32, (u32, NaiveDate)> = HashMap::new();
        let mut freed: HashMap<u32, String> = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                let market = &country.transfer_market;
                for listing in &market.listings {
                    if listing.listing_type == TransferListingType::Transfer
                        && listing.origin == TransferListingOrigin::SellerListed
                        && matches!(
                            listing.status,
                            TransferListingStatus::Available | TransferListingStatus::InNegotiation
                        )
                    {
                        listings.insert(listing.player_id, (listing.club_id, listing.listed_date));
                    }
                }
                for row in &market.transfer_history {
                    if !matches!(row.transfer_type, TransferType::Free)
                        || (date - row.transfer_date).num_days() > Self::RECENT_ROW_DAYS
                    {
                        continue;
                    }
                    freed.insert(row.player_id, row.reason.key.clone());
                    if self
                        .seen_free_rows
                        .insert((row.player_id, row.transfer_date))
                    {
                        *self
                            .all_free_reasons
                            .entry(row.reason.key.clone())
                            .or_insert(0) += 1;
                    }
                }
            }
        }

        let mut today: HashMap<u32, ListedSnapshot> = HashMap::new();
        let mut placed: HashMap<u32, ListedPlacement> = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    for team in &club.teams.teams {
                        for player in team.players.players.iter() {
                            if let Some(&(club_id, listed_date)) = listings.get(&player.id)
                                && club_id == club.id
                                && !player.is_on_loan()
                                && let Some(contract) = player.contract.as_ref()
                            {
                                today.insert(
                                    player.id,
                                    ListedSnapshot {
                                        club_id,
                                        salary: contract.salary,
                                        expiration: contract.expiration,
                                        listed_date,
                                    },
                                );
                            }
                            if self.listed.contains_key(&player.id)
                                || self.pending.contains_key(&player.id)
                            {
                                placed.insert(
                                    player.id,
                                    ListedPlacement {
                                        club_id: club.id,
                                        contracted: player.contract.is_some(),
                                        loan_parent_share: player
                                            .contract_loan
                                            .as_ref()
                                            .map(|c| c.parent_wage_share_pct()),
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }

        for (id, snapshot) in std::mem::take(&mut self.listed) {
            if !today.contains_key(&id) {
                self.pending.entry(id).or_insert((snapshot, day));
            }
        }
        self.listed = today;

        let mut resolved: Vec<u32> = Vec::new();
        for (&id, &(snapshot, since)) in &self.pending {
            if self.listed.contains_key(&id) {
                resolved.push(id);
                continue;
            }
            let exit = if let Some(reason) = freed.get(&id) {
                *self.releases_by_reason.entry(reason.clone()).or_insert(0) += 1;
                let days_left = (snapshot.expiration - date).num_days().max(0) as f64;
                self.release_carry
                    .push(snapshot.salary as f64 * days_left / 365.0);
                Some("released")
            } else {
                match placed.get(&id) {
                    Some(p) if p.loan_parent_share.is_some() => {
                        self.loan_parent_share
                            .push(p.loan_parent_share.unwrap_or(0));
                        Some("loaned")
                    }
                    Some(p) if p.contracted && p.club_id != snapshot.club_id => Some("sold"),
                    Some(p) if p.contracted => Some("delisted, still at club"),
                    _ if day - since >= Self::RESOLVE_DAYS => Some("unresolved"),
                    _ => None,
                }
            };
            if let Some(exit) = exit {
                *self.exits.entry(exit).or_insert(0) += 1;
                resolved.push(id);
            }
        }
        for id in resolved {
            self.pending.remove(&id);
        }
    }
}

/// Prints the stranded-listing report.
struct StrandedPrinter;

impl StrandedPrinter {
    /// Days-listed bands for the still-listed table.
    const LISTED_BANDS: [(i64, &'static str); 4] = [
        (120, "<120d"),
        (365, "120-365d"),
        (730, "365-730d"),
        (i64::MAX, ">730d"),
    ];

    fn print(census: &StrandedCensus, data: &SimulatorData) {
        let date = data.date.date();
        println!("\n---- STRANDED LISTINGS ----");
        println!("  (where a seller-listed man goes when he comes off the list)");
        for (exit, n) in &census.exits {
            println!("  {exit:<28} {n:>6}");
        }

        println!("  released listed men, by reason:");
        for (reason, n) in &census.releases_by_reason {
            println!("    {reason:<40} {n:>6}");
        }
        if !census.release_carry.is_empty() {
            let mut carry = census.release_carry.clone();
            carry.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            println!(
                "    wages left on released deals: median {:.0}k, p90 {:.0}k",
                carry[carry.len() / 2] / 1_000.0,
                carry[(carry.len() * 9 / 10).min(carry.len() - 1)] / 1_000.0,
            );
        }

        let loans = &census.loan_parent_share;
        if loans.is_empty() {
            println!("  loans off the list: 0");
        } else {
            let paying = loans.iter().filter(|s| **s > 0).count();
            let mean = loans.iter().map(|s| *s as f64).sum::<f64>() / loans.len() as f64;
            println!(
                "  loans off the list: {}  parent pays a share on {} ({:.0}%), mean parent share {:.0}%",
                loans.len(),
                paying,
                paying as f64 * 100.0 / loans.len() as f64,
                mean,
            );
        }

        let mut bands = [0usize; 4];
        for snapshot in census.listed.values() {
            let days = (date - snapshot.listed_date).num_days();
            let band = Self::LISTED_BANDS
                .iter()
                .position(|(upper, _)| days < *upper)
                .unwrap_or(3);
            bands[band] += 1;
        }
        println!("  still listed, at their club, by days listed:");
        for (i, (_, label)) in Self::LISTED_BANDS.iter().enumerate() {
            println!("    {label:<10} {:>6}", bands[i]);
        }
        println!("    listed ≥365d, still at club: {}", bands[2] + bands[3]);
        Self::print_aged(census, data);

        println!("  every free-pool entry in the world, by reason:");
        for (reason, n) in &census.all_free_reasons {
            println!("    {reason:<40} {n:>6}");
        }
    }

    /// What holds a year-old listing where it is: the row's status, a bid
    /// still in the room, or a deal about to run out on its own.
    fn print_aged(census: &StrandedCensus, data: &SimulatorData) {
        const AGED_DAYS: i64 = 365;
        const NEAR_EXPIRY_DAYS: i64 = 180;
        let date = data.date.date();
        let (mut available, mut in_negotiation, mut stuck, mut live_bid, mut near_expiry) =
            (0usize, 0usize, 0usize, 0usize, 0usize);
        for continent in &data.continents {
            for country in &continent.countries {
                let live: HashSet<u32> = country
                    .transfer_market
                    .negotiations
                    .values()
                    .filter(|n| {
                        matches!(
                            n.status,
                            NegotiationStatus::Pending | NegotiationStatus::Countered
                        )
                    })
                    .map(|n| n.player_id)
                    .collect();
                for listing in &country.transfer_market.listings {
                    let Some(snapshot) = census.listed.get(&listing.player_id) else {
                        continue;
                    };
                    if listing.listing_type != TransferListingType::Transfer
                        || listing.origin != TransferListingOrigin::SellerListed
                        || (date - listing.listed_date).num_days() < AGED_DAYS
                    {
                        continue;
                    }
                    match listing.status {
                        TransferListingStatus::Available => available += 1,
                        TransferListingStatus::InNegotiation => {
                            in_negotiation += 1;
                            if !live.contains(&listing.player_id) {
                                stuck += 1;
                            }
                        }
                        _ => continue,
                    }
                    if live.contains(&listing.player_id) {
                        live_bid += 1;
                    }
                    if (snapshot.expiration - date).num_days() < NEAR_EXPIRY_DAYS {
                        near_expiry += 1;
                    }
                }
            }
        }
        println!(
            "    ≥365d rows: available {available}, in negotiation {in_negotiation} \
             (no live bid {stuck}), live bid {live_bid}, <180d left {near_expiry}"
        );
    }
}
// ---------------------------------------------------------------------
// Squad shape and minutes grievance
// ---------------------------------------------------------------------

/// How many men a club carries per position group, and whether the ones it
/// does not play are aggrieved about it — the two halves of a club signing
/// players it has no role for.
///
/// Running only for the pool flow. The world's own flow counters are read
/// and zeroed inside the same month-start tick that retires the long sits,
/// so the census follows the pool's membership instead.
#[derive(Debug, Default)]
struct SquadShapeCensus {
    /// Every player seen in the pool since day 0.
    ever_pooled: HashSet<u32>,
    /// Pool size on day 0 — everyone past it was released into it.
    initial_pool: Option<usize>,
    /// Transfer-history rows already read, per country.
    history_read: HashMap<u32, usize>,
    /// Free-signing goalkeepers, read the day they landed.
    keepers_arrived: usize,
    /// …of whom ranked outside their new club's top three that day.
    keepers_surplus_on_arrival: usize,
    /// Signing reason → surplus-on-arrival keepers it produced.
    surplus_by_reason: BTreeMap<String, usize>,
}

impl SquadShapeCensus {
    /// Playing-time factor at or below which the ledger reads "major concern".
    const MAJOR_CONCERN: f32 = -5.0;

    fn type_label(t: &TransferType) -> &'static str {
        match t {
            TransferType::Permanent => "perm",
            TransferType::Loan(_) => "loan",
            TransferType::Free => "free",
        }
    }

    fn observe(&mut self, data: &SimulatorData) {
        for country in data.continents.iter().flat_map(|c| c.countries.iter()) {
            let history = &country.transfer_market.transfer_history;
            let read = self.history_read.entry(country.id).or_insert(history.len());
            let fresh = history.get(*read..).unwrap_or(&[]);
            *read = history.len();
            for row in fresh {
                if !matches!(row.transfer_type, TransferType::Free) {
                    continue;
                }
                let Some(main) = country
                    .clubs
                    .iter()
                    .find(|c| c.id == row.to_club_id)
                    .and_then(|c| c.teams.main())
                else {
                    continue;
                };
                let Some(arrival) = main.players.iter().find(|p| p.id == row.player_id) else {
                    continue;
                };
                if arrival.position().position_group() != PlayerFieldPositionGroup::Goalkeeper {
                    continue;
                }
                let better = main
                    .players
                    .iter()
                    .filter(|p| {
                        p.id != arrival.id
                            && !p.is_on_loan()
                            && p.position().position_group() == PlayerFieldPositionGroup::Goalkeeper
                            && p.player_attributes.current_ability
                                > arrival.player_attributes.current_ability
                    })
                    .count();
                self.keepers_arrived += 1;
                if better >= PlayerFieldPositionGroup::Goalkeeper.main_depth_cap() {
                    self.keepers_surplus_on_arrival += 1;
                    *self
                        .surplus_by_reason
                        .entry(row.reason.key.clone())
                        .or_default() += 1;
                }
            }
        }
        self.initial_pool.get_or_insert(data.free_agents.len());
        self.ever_pooled
            .extend(data.free_agents.iter().map(|p| p.id));
    }

    fn print(&self, data: &SimulatorData) {
        // (player, club) pairs that arrived as free signings during the run.
        let free_arrivals: HashSet<(u32, u32)> = data
            .continents
            .iter()
            .flat_map(|c| c.countries.iter())
            .flat_map(|c| c.transfer_market.transfer_history.iter())
            .filter(|t| matches!(t.transfer_type, TransferType::Free))
            .map(|t| (t.player_id, t.to_club_id))
            .collect();
        let mut free_keepers = 0usize;
        let mut free_keepers_surplus = 0usize;
        let mut keeper_counts: BTreeMap<usize, usize> = BTreeMap::new();
        let mut over_cap: HashMap<PlayerFieldPositionGroup, usize> = HashMap::new();
        let mut clubs = 0usize;
        // status → (players, major-concern minutes, formally unhappy)
        let mut grievance: BTreeMap<&'static str, (usize, usize, usize)> = BTreeMap::new();

        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    let Some(main) = club.teams.main() else {
                        continue;
                    };
                    clubs += 1;
                    let mut keepers: Vec<(u8, u32)> = main
                        .players
                        .iter()
                        .filter(|p| {
                            !p.is_on_loan()
                                && p.position().position_group()
                                    == PlayerFieldPositionGroup::Goalkeeper
                        })
                        .map(|p| (p.player_attributes.current_ability, p.id))
                        .collect();
                    keepers.sort_unstable_by(|a, b| b.cmp(a));
                    let cap = PlayerFieldPositionGroup::Goalkeeper.main_depth_cap();
                    for (rank, (_, id)) in keepers.iter().enumerate() {
                        if free_arrivals.contains(&(*id, club.id)) {
                            free_keepers += 1;
                            if rank >= cap {
                                free_keepers_surplus += 1;
                            }
                        }
                    }
                    for group in PlayerFieldPositionGroup::ALL {
                        let count = main
                            .players
                            .iter()
                            .filter(|p| !p.is_on_loan() && p.position().position_group() == group)
                            .count();
                        if group == PlayerFieldPositionGroup::Goalkeeper {
                            *keeper_counts.entry(count).or_default() += 1;
                        }
                        if count > group.main_depth_cap() {
                            *over_cap.entry(group).or_default() += 1;
                        }
                    }
                    for player in main.players.iter() {
                        let Some(contract) = player.contract.as_ref() else {
                            continue;
                        };
                        let row = grievance
                            .entry(MarketCensus::squad_status_label(&contract.squad_status))
                            .or_default();
                        row.0 += 1;
                        if player.happiness.factors.playing_time <= Self::MAJOR_CONCERN {
                            row.1 += 1;
                        }
                        if player.statuses.has(PlayerStatusType::Unh) {
                            row.2 += 1;
                        }
                    }
                }
            }
        }

        println!("\n-- squad shape: main-squad goalkeepers per club ({clubs} clubs) --");
        let line: Vec<String> = keeper_counts
            .iter()
            .map(|(count, n)| format!("{count}gk={n}"))
            .collect();
        println!("  {}", line.join("  "));
        println!(
            "  free-agent keepers signed during the run: {free_keepers}, now outside their club's top {}: {free_keepers_surplus}",
            PlayerFieldPositionGroup::Goalkeeper.main_depth_cap(),
        );
        println!(
            "  free-signing keepers read on arrival day: {}, outside the top {} that day: {}",
            self.keepers_arrived,
            PlayerFieldPositionGroup::Goalkeeper.main_depth_cap(),
            self.keepers_surplus_on_arrival,
        );
        for (reason, n) in &self.surplus_by_reason {
            println!("    surplus on arrival via {reason:?}: {n}");
        }
        let mut crowded: Vec<(usize, &str, u32)> = data
            .continents
            .iter()
            .flat_map(|c| c.countries.iter())
            .flat_map(|c| c.clubs.iter())
            .filter_map(|club| {
                let main = club.teams.main()?;
                let keepers = main
                    .players
                    .iter()
                    .filter(|p| {
                        !p.is_on_loan()
                            && p.position().position_group() == PlayerFieldPositionGroup::Goalkeeper
                    })
                    .count();
                Some((keepers, club.name.as_str(), club.id))
            })
            .collect();
        crowded.sort_unstable_by_key(|row| Reverse(row.0));
        for (keepers, name, club_id) in crowded.into_iter().take(5) {
            let arrivals: Vec<String> = data
                .continents
                .iter()
                .flat_map(|c| c.countries.iter())
                .flat_map(|c| c.transfer_market.transfer_history.iter())
                .filter(|t| t.to_club_id == club_id)
                .map(|t| format!("{}:{}", Self::type_label(&t.transfer_type), t.reason.key))
                .collect();
            println!("    {keepers} keepers at {name}: arrivals {arrivals:?}");
        }
        for group in PlayerFieldPositionGroup::ALL {
            println!(
                "  over depth cap {:?} (>{}): {}",
                group,
                group.main_depth_cap(),
                over_cap.get(&group).copied().unwrap_or(0)
            );
        }

        println!("\n-- minutes grievance by squad status (main squads) --");
        println!(
            "  {:<20} {:>7} {:>14} {:>10}",
            "status", "players", "pt<=-5 %", "Unh %"
        );
        for (status, (players, major, unhappy)) in &grievance {
            println!(
                "  {:<20} {:>7} {:>13.1}% {:>9.1}%",
                status,
                players,
                ReportPrinter::pct(*major, *players),
                ReportPrinter::pct(*unhappy, *players),
            );
        }

        let retired_after_pool = data
            .continents
            .iter()
            .flat_map(|c| c.countries.iter())
            .flat_map(|c| c.retired_players.iter())
            .filter(|p| self.ever_pooled.contains(&p.id))
            .count();
        println!(
            "\n-- free-agent pool: {} now, {} released into it, {} retired after sitting in it --",
            data.free_agents.len(),
            self.ever_pooled.len() - self.initial_pool.unwrap_or(0),
            retired_after_pool,
        );
    }
}
// ---------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------

pub struct SimHarness {
    data: SimulatorData,
    pathways: CareerPathwayCensus,
    transfers: TransferCensus,
}

/// Daily transfer diagnostics which can also follow the opening of a longer career.
pub struct TransferCensus {
    /// The loan ASSET census — every live loan priced against the
    /// borrower it landed at, plus the youth-registration trap. Running,
    /// like the player-side census: a loan that has already returned
    /// leaves no state to profile at report time.
    loan_assets: LoanAssetCensus,
    recruitment: Option<recruitment::RecruitmentCensus>,
    membership: Option<membership::DivisionMembership>,
    /// Clubs the source database actually carries a squad for. A club
    /// without one is generated end to end, youth included, so the
    /// placement census has nothing to measure there.
    odb_clubs: HashSet<u32>,
    /// The player-side census is a running tracker, not a report-time
    /// walk: the transfer record carries no wage, so the only way to see a
    /// pay cut at all is to hold yesterday's number and compare.
    player_side: PlayerSideCensus,
    /// What the boards bought, and what they got for it. Running for the
    /// same reason: a mandate's seller-context value stops existing the
    /// moment the player moves, and a closed one is dropped from the
    /// board's own ledger two seasons later.
    mandates: MandateCensus,
    /// Where listed men go. Running: the contract is gone a day before
    /// the pool sweep writes the row that says why.
    stranded: StrandedCensus,
    /// Squad shape and minutes grievance; running only to fold the
    /// monthly-reset pool counters.
    squad_shape: SquadShapeCensus,
    /// Loan options by hearing outcome, loans of protected signings and
    /// fresh plans by arrival path. Running: each is an event read the day
    /// after it happened.
    arrivals: ArrivalCensus,
    /// What a club does after it sells a man it was picking. Running:
    /// his planned role and the club's budget exist only the day before.
    replacement: ReplacementCensus,
}

impl TransferCensus {
    pub fn at_opening(data: &SimulatorData, database: &DatabaseEntity) -> Self {
        let odb_clubs: HashSet<u32> = database
            .clubs
            .iter()
            .filter(|club| {
                database
                    .players_odb
                    .as_ref()
                    .map(|odb| odb.has_club(club.id))
                    .unwrap_or(false)
            })
            .map(|club| club.id)
            .collect();
        let mut harness = Self {
            loan_assets: LoanAssetCensus::default(),
            recruitment: log::log_enabled!(target: "recruitment_census", log::Level::Debug)
                .then(|| recruitment::RecruitmentCensus::at_opening(data, database)),
            membership: log::log_enabled!(target: "recruitment_census", log::Level::Debug)
                .then(|| membership::DivisionMembership::at_opening(data)),
            odb_clubs,
            player_side: PlayerSideCensus::default(),
            mandates: MandateCensus::default(),
            stranded: StrandedCensus::default(),
            squad_shape: SquadShapeCensus::default(),
            arrivals: ArrivalCensus::default(),
            replacement: ReplacementCensus::default(),
        };
        // Day zero: every player's starting wage, so the very first
        // window's moves already have a "before" to compare against.
        harness.player_side.observe(data, 0);
        harness.loan_assets.observe(data, 0);
        harness.mandates.observe(data, 0);
        harness.stranded.observe(data, 0);
        harness.arrivals.observe(data, 0);
        harness.replacement.observe(data, 0);
        harness
    }

    pub fn opening_report(&self, data: &SimulatorData) {
        let mut report = MarketCensus::collect(data);
        ReportPrinter::print(&mut report, data, 0);
        CorridorCensus::report(data, 0);
        if let Some(census) = &self.membership {
            census.report(data);
        }
        LoanLadderCensus::report(data);
        PlacementCensus::report(data, &self.odb_clubs);
    }

    pub fn observe(&mut self, data: &SimulatorData, day: u32) {
        let played = data.date.date().pred_opt().expect("played day");
        if let Some(census) = &mut self.recruitment {
            census.observe(data, played);
        }
        if let Some(census) = &mut self.membership {
            census.observe(data, played);
        }
        self.player_side.observe(data, day);
        self.loan_assets.observe(data, day);
        self.mandates.observe(data, day);
        self.stranded.observe(data, day);
        self.squad_shape.observe(data);
        self.arrivals.observe(data, day);
        self.replacement.observe(data, day);
    }

    pub fn report(&mut self, data: &SimulatorData, day: u32) {
        let mut report = MarketCensus::collect(data);
        ReportPrinter::print(&mut report, data, day);
        CorridorCensus::report(data, day);
        if let Some(census) = &self.membership {
            census.report(data);
        }
        ScoutingFunnelCensus::report(data, day);
        PursuitCensus::report(data, day);
        self.player_side.sample_idle_trail();
        PlayerSidePrinter::print(&self.player_side);
        LoanAssetPrinter::print(&self.loan_assets);
        MandatePrinter::print(&self.mandates);
        ArrivalPrinter::print(&self.arrivals);
        StrandedPrinter::print(&self.stranded, data);
        self.squad_shape.print(data);
        self.replacement.print();
    }
}

impl SimHarness {
    fn generate() -> Self {
        let database = DatabaseLoader::load();
        let data = DatabaseGenerator::generate(&database);
        OpeningLoans::report(&data, false);
        let pathways = CareerPathwayCensus::at_opening(&data);
        let transfers = TransferCensus::at_opening(&data, &database);
        Self {
            data,
            pathways,
            transfers,
        }
    }

    fn tick(&mut self) -> SimulationResult {
        Self::block_on(FootballSimulator::simulate(&mut self.data))
    }

    /// See `.dev/simulate`: the simulate future never awaits an I/O point,
    /// so a no-op waker completes it on the first poll.
    fn block_on<F: Future>(future: F) -> F::Output {
        let mut future = pin!(future);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        loop {
            if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
                return output;
            }
            std::hint::spin_loop();
        }
    }

    fn run(&mut self, days: u32, every: Option<u32>, observe_football: bool) {
        let mut guards =
            observe_football.then(|| guards::FootballGuards::at_opening(&self.data, days));
        if days == 0
            && let Some(guards) = &mut guards
        {
            guards.report_if_finished(0);
        }
        let start = Instant::now();
        for day in 1..=days {
            let date = self.data.date.date();
            let pre_match = guards.as_ref().and_then(|g| g.before_day(&self.data));
            let result = self.tick();
            if let Some(guards) = &mut guards {
                guards.observe_day(&self.data, day, pre_match, &result);
            }
            self.pathways.observe(&self.data, date, &result);
            self.transfers.observe(&self.data, day);
            if day % 25 == 0 {
                eprintln!(
                    "  … day {day}/{days}  {}  ({:.0}s elapsed)",
                    self.data.date.date(),
                    start.elapsed().as_secs_f64(),
                );
            }
            if let Some(n) = every
                && n > 0
                && day % n == 0
                && day != days
            {
                self.transfers.report(&self.data, day);
                self.pathways.report();
            }
        }
        self.pathways.report();
        if self.transfers.recruitment.is_some() {
            self.pathways.reconcile_registrations(&self.data);
        }
        CareerPathwayCensus::report_recruitment(&self.data);
        self.transfers.report(&self.data, days);
        eprintln!(
            "simulated {days} days in {:.1}s",
            start.elapsed().as_secs_f64()
        );
    }
}

/// One signing the board signed a cheque for, followed from the hearing
/// to the exit.
///
/// The census this binary could not take before: every other report here
/// measures a MOVE, and a move says nothing about whether the club got
/// what it paid for. A mandate does — it names the purpose, the money and
/// the minutes promised, so "a starter's fee for a bench purpose" is a
/// row rather than an anecdote.
#[derive(Debug, Clone)]
struct MandateRow {
    /// The name to feed `OF_TRACE_PLAYER` when a row looks wrong.
    player_id: u32,
    club: String,
    purpose: &'static str,
    fee: f64,
    /// The player's market value in his SELLER's context, snapshotted the
    /// last week before the move. Zero when the harness never saw him
    /// before he arrived (a world-creation squad, a first-window buy).
    seller_value: f64,
    /// The buying club's trailing annual income at the hearing.
    buyer_income: f64,
    /// Share of the season the mandate promised, against the share he
    /// actually had, at twelve and twenty-four months.
    promised_12: Option<(f32, f32)>,
    promised_24: Option<(f32, f32)>,
    exit: Option<&'static str>,
    /// What the club never got back, as a share of the fee.
    loss_share: Option<f64>,
}

/// Board hearings, by what the club said it was buying.
#[derive(Debug, Default, Clone, Copy)]
struct HearingCell {
    opened: u32,
    reheard: u32,
    walked: u32,
}

/// The two reports the doctrine is judged on.
#[derive(Debug, Default)]
struct MandateCensus {
    /// Live rows, keyed by player so a mandate is followed rather than
    /// re-counted every day.
    rows: HashMap<u32, MandateRow>,
    /// Closed ones, in the order the boards closed them.
    closed: Vec<MandateRow>,
    /// Seller-context market value, refreshed weekly — the denominator
    /// the acceptance band is written against, and the one number that
    /// stops existing the moment the player moves.
    seller_values: HashMap<u32, f64>,
    hearings: HashMap<&'static str, HearingCell>,
    /// Stretch decile → hearings opened at it, so the rope the doctrine
    /// grants can be read as a distribution rather than a mean.
    stretch_deciles: [u32; 11],
    /// Negotiations already counted, so a deal in flight for a fortnight
    /// is one hearing — and one re-hearing, and one walk-away. A live
    /// negotiation is re-read every day this binary ticks.
    seen: HashSet<u32>,
    seen_reheard: HashSet<u32>,
    seen_walked: HashSet<u32>,
    /// Senior players named in an age-limited squad — the eligibility
    /// gate's own acceptance band, which is zero.
    overage_registrations: u32,
}

impl MandateCensus {
    /// Days between seller-value snapshots. A market value moves slowly
    /// and the walk is the expensive part of this binary.
    const VALUE_SAMPLE_DAYS: u32 = 7;
    /// A mandate is read at these anniversaries, in whole seasons.
    const FIRST_REVIEW: u8 = 1;
    const SECOND_REVIEW: u8 = 2;

    fn purpose_label(purpose: MandatePurpose) -> &'static str {
        match purpose {
            MandatePurpose::Starter => "starter",
            MandatePurpose::Heir { .. } => "heir",
            MandatePurpose::Rotation => "rotation",
            MandatePurpose::Cover => "cover",
            MandatePurpose::Asset => "asset",
            MandatePurpose::Prospect => "prospect",
        }
    }

    fn exit_label(exit: MandateExit) -> &'static str {
        match exit {
            MandateExit::Sold(_) => "sold",
            MandateExit::Loaned => "loaned",
            MandateExit::Released => "released",
            MandateExit::Retired => "retired",
            MandateExit::Kept => "kept",
        }
    }

    fn observe(&mut self, data: &SimulatorData, day: u32) {
        let date = data.date.date();
        let sample_values = day.is_multiple_of(Self::VALUE_SAMPLE_DAYS);

        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    let income = club.finance.estimated_annual_income(date).max(0) as f64;
                    let (league_rep, club_rep) =
                        PlayerValuationCalculator::seller_context(country, club);

                    for team in &club.teams.teams {
                        for player in team.players.players.iter() {
                            if sample_values {
                                self.seller_values.insert(
                                    player.id,
                                    PlayerValuationCalculator::calculate_value(
                                        player, date, league_rep, club_rep,
                                    )
                                    .amount,
                                );
                            }
                            self.follow(player, club, income, date);
                        }
                    }

                    self.close_from(club, date);
                    self.hearings_from(country, club);
                }
            }
        }
        self.overage_registrations += Self::count_overage(data, date);
    }

    /// Open a row the first time a purchase is seen, and read it at each
    /// anniversary after that.
    fn follow(&mut self, player: &Player, club: &Club, income: f64, date: NaiveDate) {
        let Some(mandate) = player.mandate().filter(|m| m.is_purchase()) else {
            return;
        };
        let season = mandate.season_index(date);
        let (delivered, _) = player.delivered_minutes();
        let entry = self.rows.entry(player.id).or_insert_with(|| MandateRow {
            player_id: player.id,
            club: club.name.clone(),
            purpose: Self::purpose_label(mandate.purpose),
            fee: mandate.approved_fee,
            seller_value: 0.0,
            buyer_income: income,
            promised_12: None,
            promised_24: None,
            exit: None,
            loss_share: None,
        });
        if entry.seller_value == 0.0 {
            entry.seller_value = self.seller_values.get(&player.id).copied().unwrap_or(0.0);
        }
        if season >= Self::FIRST_REVIEW && entry.promised_12.is_none() {
            entry.promised_12 = Some((mandate.minutes.share(Self::FIRST_REVIEW), delivered));
        }
        if season >= Self::SECOND_REVIEW && entry.promised_24.is_none() {
            entry.promised_24 = Some((mandate.minutes.share(Self::SECOND_REVIEW), delivered));
        }
    }

    /// Drain the board's own record of the mandates it has closed.
    fn close_from(&mut self, club: &Club, _date: NaiveDate) {
        for outcome in club.board.mandate_ledger.rows() {
            let Some(mut row) = self.rows.remove(&outcome.player_id) else {
                continue;
            };
            row.exit = Some(Self::exit_label(outcome.exit));
            row.loss_share = (row.fee > 0.0).then(|| outcome.loss / row.fee);
            if row.promised_24.is_none() {
                row.promised_24 = Some((outcome.minutes_promised, outcome.minutes_delivered));
            }
            self.closed.push(row);
        }
    }

    /// Every negotiation the board has heard, counted once.
    fn hearings_from(&mut self, country: &Country, club: &Club) {
        for negotiation in country.transfer_market.negotiations.values() {
            if negotiation.buying_club_id != club.id {
                continue;
            }
            let Some(mandate) = negotiation.mandate else {
                continue;
            };
            let label = Self::purpose_label(mandate.purpose);
            let fresh = self.seen.insert(negotiation.id);
            let cell = self.hearings.entry(label).or_default();
            if fresh {
                cell.opened += 1;
                if let (Some(approved), Some(ceiling)) =
                    (negotiation.approved_fee, negotiation.buyer_ceiling_fee)
                {
                    let stretch: f64 = if approved > 0.0 {
                        ceiling / approved
                    } else {
                        1.0
                    };
                    let decile = (((stretch - 1.0) * 10.0).round().max(0.0) as usize).min(10);
                    self.stretch_deciles[decile] += 1;
                }
            }
            if negotiation.rehearings > 0 && self.seen_reheard.insert(negotiation.id) {
                cell.reheard += 1;
            }
            if matches!(
                negotiation.rejection_reason,
                Some(NegotiationRejectionReason::AskingPriceTooHigh)
            ) && self.seen_walked.insert(negotiation.id)
            {
                cell.walked += 1;
            }
        }
    }

    /// Seniors sitting on an age-limited roster. The gate is about
    /// REGISTRATION, so this counts the population it could ever name.
    fn count_overage(data: &SimulatorData, date: NaiveDate) -> u32 {
        let mut over = 0;
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    for team in &club.teams.teams {
                        let Some(cap) = team.team_type.registration_age_cap() else {
                            continue;
                        };
                        over += team
                            .players
                            .players
                            .iter()
                            .filter(|p| p.age(date) > cap)
                            .count() as u32;
                    }
                }
            }
        }
        over
    }
}

/// Prints the two reports.
struct MandatePrinter;

impl MandatePrinter {
    fn print(census: &MandateCensus) {
        println!("\n---- MANDATE LEDGER ----");
        println!("  (every signing the board signed a cheque for)");

        let mut live: Vec<&MandateRow> = census.rows.values().collect();
        live.sort_by(|a, b| {
            b.fee
                .partial_cmp(&a.fee)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.player_id.cmp(&b.player_id))
        });

        let mut by_purpose: BTreeMap<&str, (usize, f64, f64, f64)> = BTreeMap::new();
        for row in live.iter().copied().chain(census.closed.iter()) {
            let cell = by_purpose.entry(row.purpose).or_insert((0, 0.0, 0.0, 0.0));
            cell.0 += 1;
            cell.1 += row.fee;
            if row.seller_value > 0.0 {
                cell.2 += row.fee / row.seller_value;
                cell.3 += 1.0;
            }
        }
        println!(
            "  {:<10} {:>6} {:>14} {:>12}",
            "purpose", "n", "mean fee", "fee ÷ value"
        );
        for (purpose, (n, fee, ratio, rated)) in &by_purpose {
            println!(
                "  {:<10} {:>6} {:>14} {:>12}",
                purpose,
                n,
                format!("{:.1}M", fee / *n as f64 / 1_000_000.0),
                if *rated > 0.0 {
                    format!("{:.2}", ratio / rated)
                } else {
                    "—".to_string()
                },
            );
        }

        Self::print_biggest(&live);
        Self::print_delivery(census);
        Self::print_exits(census);
        Self::print_hearings(census);
        println!(
            "  seniors on age-limited rosters (target 0, sampled daily): {}",
            census.overage_registrations
        );
    }

    /// The biggest cheques in the world, and what they bought. A spot
    /// check rather than a band: the Vítek shape is one row, and a report
    /// that only prints means could never show it.
    fn print_biggest(live: &[&MandateRow]) {
        println!(
            "
  biggest live mandates"
        );
        println!(
            "    {:<22} {:<10} {:>10} {:>10} {:>10} {:>9}",
            "club", "purpose", "fee", "÷ value", "÷ income", "played"
        );
        for row in live.iter().take(10) {
            let delivered = row
                .promised_24
                .or(row.promised_12)
                .map(|(_, d)| format!("{:.2}", d))
                .unwrap_or_else(|| "—".to_string());
            println!(
                "    {:<22} {:<10} {:>10} {:>10} {:>10} {:>9}  #{}",
                row.club.chars().take(22).collect::<String>(),
                row.purpose,
                format!("{:.1}M", row.fee / 1_000_000.0),
                if row.seller_value > 0.0 {
                    format!("{:.2}", row.fee / row.seller_value)
                } else {
                    "—".to_string()
                },
                if row.buyer_income > 0.0 {
                    format!("{:.2}", row.fee / row.buyer_income)
                } else {
                    "—".to_string()
                },
                delivered,
                row.player_id,
            );
        }
    }

    /// Promised against delivered, at the two anniversaries the doctrine
    /// judges a mandate on.
    fn print_delivery(census: &MandateCensus) {
        println!("\n  promised vs delivered minutes");
        for (label, pick) in [("12 months", 0usize), ("24 months", 1usize)] {
            let mut n = 0usize;
            let mut behind = 0usize;
            let mut promised_total = 0.0f32;
            let mut delivered_total = 0.0f32;
            for row in census.rows.values().chain(census.closed.iter()) {
                let read = if pick == 0 {
                    row.promised_12
                } else {
                    row.promised_24
                };
                let Some((promised, delivered)) = read else {
                    continue;
                };
                n += 1;
                promised_total += promised;
                delivered_total += delivered;
                if promised > 0.0 && delivered < promised * MandateOutcome::DELIVERED_BAR {
                    behind += 1;
                }
            }
            if n == 0 {
                println!("    {label}: no mandate has reached it yet");
                continue;
            }
            println!(
                "    {label}: n={n}  promised {:.2}  delivered {:.2}  unrealised {:.0}%",
                promised_total / n as f32,
                delivered_total / n as f32,
                behind as f32 / n as f32 * 100.0,
            );
        }
    }

    /// How the ones that ended, ended.
    fn print_exits(census: &MandateCensus) {
        if census.closed.is_empty() {
            println!("\n  exits: none closed yet");
            return;
        }
        let mut by_exit: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
        let mut unrealised = 0usize;
        let mut unrealised_loaned = 0usize;
        let mut unrealised_sold_below = 0usize;
        for row in &census.closed {
            let cell = by_exit.entry(row.exit.unwrap_or("—")).or_insert((0, 0.0));
            cell.0 += 1;
            cell.1 += row.loss_share.unwrap_or(0.0);
            if let Some((promised, delivered)) = row.promised_24
                && promised > 0.0
                && delivered < promised * MandateOutcome::DELIVERED_BAR
            {
                unrealised += 1;
                match row.exit {
                    Some("loaned") => unrealised_loaned += 1,
                    Some("sold") if row.loss_share.unwrap_or(0.0) > 0.5 => {
                        unrealised_sold_below += 1
                    }
                    _ => {}
                }
            }
        }
        println!("\n  exits");
        for (exit, (n, loss)) in &by_exit {
            println!(
                "    {:<9} n={:<5} mean loss {:.0}% of fee",
                exit,
                n,
                loss / *n as f64 * 100.0
            );
        }
        if unrealised > 0 {
            println!(
                "    unrealised mandates: n={unrealised}  resolved by loan {:.0}%  sold at a \
                 heavy loss {:.0}%",
                unrealised_loaned as f32 / unrealised as f32 * 100.0,
                unrealised_sold_below as f32 / unrealised as f32 * 100.0,
            );
        }
    }

    /// What the boardroom did, by purpose and by the rope it granted.
    fn print_hearings(census: &MandateCensus) {
        println!("\n---- BOARD HEARINGS ----");
        if census.hearings.is_empty() {
            println!("  no hearing carried a mandate yet");
            return;
        }
        println!(
            "  {:<10} {:>8} {:>10} {:>10}",
            "purpose", "opened", "re-heard", "walked"
        );
        let ordered: BTreeMap<&str, HearingCell> =
            census.hearings.iter().map(|(k, v)| (*k, *v)).collect();
        for (purpose, cell) in &ordered {
            println!(
                "  {:<10} {:>8} {:>10} {:>10}",
                purpose, cell.opened, cell.reheard, cell.walked
            );
        }
        println!("  stretch over the walk-away, by decile");
        for (decile, n) in census.stretch_deciles.iter().enumerate() {
            if *n == 0 {
                continue;
            }
            println!("    ×{:.1}  {:>6}", 1.0 + decile as f32 / 10.0, n);
        }
    }
}

/// Purchases nobody negotiated, followed from the decision to the plan.
///
/// Three questions. What a borrower's board does with an option to buy,
/// now that an option is a purchase it hears. Whether a club ever stages a
/// loan for a man it signed and is still inside its own plan window with.
/// And whether every arrival walks in on a plan dated the day he arrived —
/// a move that carries the seller's plan, or one backfilled years back,
/// leaves him unprotected from his first day.
///
/// Running, because each answer is an event: a row on a player's decision
/// record or a stage change on his plan, read the day after it happened.
#[derive(Debug, Default)]
struct ArrivalCensus {
    /// Players on a loan that carries a future fee, and whether it binds —
    /// the only record of which kind of buyout a `dec_loan_buyout` row
    /// closed, once the loan contract is gone.
    future_fees: HashMap<u32, bool>,
    options_signed: u32,
    options_refused_by_player: u32,
    /// Concern key → options the board turned down for it.
    options_vetoed: BTreeMap<String, u32>,
    obligations: u32,
    /// Players on a loan carrying a future fee at the last read.
    live_future_fees: HashSet<u32>,
    /// Future-fee loans that ended with no buyout, refusal or turn-down on
    /// the player's record: (options, obligations). Where an option that
    /// lapsed without a hearing shows up.
    ended_unrecorded: (u32, u32),
    /// Loan purpose → (staged inside the plan window, staged), for men
    /// signed during the run and still on the plan they arrived on.
    staged: BTreeMap<String, (u32, u32)>,
    /// Arrival path → (plan started on the arrival day, arrivals).
    arrivals: BTreeMap<&'static str, (u32, u32)>,
    /// The day each man signed during the run.
    arrived: HashMap<u32, NaiveDate>,
    /// Each man's pathway stage when last read, so a loan is counted when
    /// he is staged for one rather than every time a sweep restates it.
    last_stage: HashMap<u32, PathwayStage>,
    seen_rows: HashSet<(u32, NaiveDate, &'static str)>,
}

impl ArrivalCensus {
    /// Days back a decision row is still read as news: the tick stamps a
    /// row with the day it ran, which the world's clock has left by the
    /// time this pass reads it.
    const ROW_LOOKBACK_DAYS: i64 = 2;
    /// The one loan purpose allowed past a fresh signing's protection.
    const PATHWAY_PURPOSE: &'static str = "DevelopmentPathway";

    fn arrival_path(decision: &str) -> Option<&'static str> {
        match decision {
            "dec_transfer_completed" => Some("negotiated"),
            "dec_free_transfer_completed" | "dec_free_agent_signed" => Some("free"),
            "dec_loan_buyout" => Some("buyout"),
            _ => None,
        }
    }

    /// Day 0 marks what the generated world already carries as seen
    /// without counting it.
    fn observe(&mut self, data: &SimulatorData, day: u32) {
        let date = data.date.date();
        let since = date - Duration::days(Self::ROW_LOOKBACK_DAYS);
        let counting = day > 0;
        let mut live = HashSet::new();
        let mut decided = HashSet::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    for team in &club.teams.teams {
                        for player in team.players.players.iter() {
                            if let Some(loan) = player.contract_loan.as_ref()
                                && loan.loan_future_fee.is_some()
                            {
                                live.insert(player.id);
                                self.future_fees
                                    .insert(player.id, loan.loan_future_fee_obligation);
                            }
                            if self.read_decisions(player, since, counting) {
                                decided.insert(player.id);
                            }
                            self.read_staging(player, date, counting);
                        }
                    }
                }
            }
        }
        if counting {
            for id in self.live_future_fees.difference(&live) {
                if decided.contains(id) {
                    continue;
                }
                if self.future_fees.get(id).copied().unwrap_or(false) {
                    self.ended_unrecorded.1 += 1;
                } else {
                    self.ended_unrecorded.0 += 1;
                }
            }
        }
        self.live_future_fees = live;
    }

    /// Reads the recent rows of his record. True when one of them closed
    /// a future-fee loan: a buyout, his refusal, or the board's turn-down.
    fn read_decisions(&mut self, player: &Player, since: NaiveDate, counting: bool) -> bool {
        let mut decided = false;
        for row in player.decision_history.items.iter().rev() {
            if row.date < since {
                break;
            }
            if let Some(path) = Self::arrival_path(&row.decision)
                && self.seen_rows.insert((player.id, row.date, path))
                && counting
            {
                let fresh = player
                    .plan
                    .as_ref()
                    .is_some_and(|plan| plan.started == row.date);
                self.arrived.insert(player.id, row.date);
                let cell = self.arrivals.entry(path).or_default();
                cell.0 += fresh as u32;
                cell.1 += 1;
                if path == "buyout" {
                    decided = true;
                    if self.future_fees.get(&player.id).copied().unwrap_or(false) {
                        self.obligations += 1;
                    } else {
                        self.options_signed += 1;
                    }
                }
            }
            if row.movement == "dec_loan_buyout_declined"
                && self.seen_rows.insert((player.id, row.date, "declined"))
            {
                decided = true;
                if counting {
                    self.options_refused_by_player += 1;
                }
            }
            if row.movement == "dec_loan_option_turned_down"
                && self.seen_rows.insert((player.id, row.date, "turned_down"))
            {
                decided = true;
                if counting {
                    *self.options_vetoed.entry(row.decision.clone()).or_default() += 1;
                }
            }
        }
        decided
    }

    fn read_staging(&mut self, player: &Player, date: NaiveDate, counting: bool) {
        let Some(plan) = player.plan.as_ref() else {
            return;
        };
        let previous = self.last_stage.insert(player.id, plan.stage);
        if plan.stage != PathwayStage::LoanOut
            || previous == Some(PathwayStage::LoanOut)
            || !counting
            || self.arrived.get(&player.id) != Some(&plan.started)
        {
            return;
        }
        let purpose = plan
            .loan_purpose
            .map(|p| format!("{p:?}"))
            .unwrap_or_else(|| "unstated".to_string());
        let cell = self.staged.entry(purpose).or_default();
        cell.0 += player.signing_protection_active(date) as u32;
        cell.1 += 1;
    }
}

/// Prints the three rows.
struct ArrivalPrinter;

impl ArrivalPrinter {
    fn print(census: &ArrivalCensus) {
        println!("\n---- UNNEGOTIATED SIGNINGS ----");
        Self::print_options(census);
        Self::print_staged(census);
        Self::print_arrivals(census);
    }

    /// Every loan option, by what the borrower's board made of it.
    fn print_options(census: &ArrivalCensus) {
        let vetoed: u32 = census.options_vetoed.values().sum();
        let heard = census.options_signed + census.options_refused_by_player + vetoed;
        println!("  loan options heard by the borrower's board: {heard}");
        println!("    approved, signed          {:>6}", census.options_signed);
        println!(
            "    approved, he refused      {:>6}",
            census.options_refused_by_player
        );
        for (concern, n) in &census.options_vetoed {
            println!(
                "    vetoed: {:<17} {:>6}",
                concern.trim_start_matches("board_concern_"),
                n
            );
        }
        println!(
            "  obligations executed, never heard: {}",
            census.obligations
        );
        println!(
            "  future-fee loans ended with no decision on record: options {}, obligations {}",
            census.ended_unrecorded.0, census.ended_unrecorded.1
        );
    }

    /// Loans staged for men their club signed during the run, against the
    /// ones it is still inside its plan window with. Only the development
    /// pathway is meant to reach those.
    fn print_staged(census: &ArrivalCensus) {
        println!("\n  loans staged for signings, by purpose (inside the plan window / all)");
        if census.staged.is_empty() {
            println!("    none staged yet");
            return;
        }
        for (purpose, (inside, all)) in &census.staged {
            println!("    {:<24} {:>6} / {:<6}", purpose, inside, all);
        }
        let outside_pathway: u32 = census
            .staged
            .iter()
            .filter(|(purpose, _)| purpose.as_str() != ArrivalCensus::PATHWAY_PURPOSE)
            .map(|(_, (inside, _))| inside)
            .sum();
        println!(
            "    protected signings loaned outside the development pathway \
             (target 0): {outside_pathway}"
        );
    }

    /// Arrivals by path, and the share that walked in on a plan of their
    /// own. Editor moves never happen here; the web test pins that path.
    fn print_arrivals(census: &ArrivalCensus) {
        println!("\n  arrivals by path (plan dated the arrival day, target 100%)");
        if census.arrivals.is_empty() {
            println!("    no arrivals yet");
            return;
        }
        for (path, (fresh, all)) in &census.arrivals {
            println!(
                "    {:<11} {:>6} / {:<6} {:>6.1}%",
                path,
                fresh,
                all,
                *fresh as f64 / (*all).max(1) as f64 * 100.0
            );
        }
    }
}

/// What this binary takes, and which market arms are live in this run.
///
/// The arms are printed at the top of EVERY run, not just on `--help`: a
/// census file whose header does not say which side of the A/B it is
/// cannot be compared with anything a week later.
struct HarnessUsage;

impl HarnessUsage {
    /// Env switches, in the order the design's Part III runs them.
    const ARMS: [(&'static str, &'static str); 9] = [
        (
            "OF_HOME_REACH_OFF",
            "a club sees only what its own scouts cover — no compatriot reach",
        ),
        (
            "OF_COMPATRIOT_SWEEP_OFF",
            "no Elite / Continental posted-compatriot sweep",
        ),
        (
            "OF_OWNER_MONEY_OFF",
            "every owner cheque is zero: wage subsidy, tier envelopes, fee headroom",
        ),
        (
            "OF_LOAN_GUARD_OFF",
            "no loan asset guard: destinations priced as they were before the \
             Yamal campaign (placement / promotion / label fixes stay on)",
        ),
        (
            "OF_LOAN_ROUTE_OFF",
            "a loan is priced on the player's passport alone — no corridor \
             between the lending league and the borrowing one",
        ),
        (
            "OF_LOAN_AGREEMENT_OFF",
            "a loan passes the HEAD gate stack instead of being priced — \
             see `transfers/loan/legacy.rs`",
        ),
        (
            "OF_CAREER_PLAN_OFF",
            "no player carries a career arc: every want is re-derived weekly \
             from ground truth",
        ),
        (
            "OF_CORRIDOR_FLOOR_OFF",
            "a card weight replaces the derived prior instead of raising it, \
             so naming a pair can make it less of a corridor than silence",
        ),
        (
            "OF_STANDING_FIT_OFF",
            "standing fit passes everyone: a club may pursue a player whatever \
             his level, his wage or its market",
        ),
    ];

    fn print() {
        println!(
            "dev_transfers [days] [--every N] [--seed S] [--parallel] [--threads N] [--guard-observers] [--help]"
        );
        println!(
            "dev_transfers --report CAPTURE [--control CONTROL --archive ARCHIVE] [--inventory WORLD.TXT]"
        );
        println!(
            "  --report   Reconcile a completed recruitment census and write its CSV reports in CAPTURE."
        );
        println!(
            "  --guard-observers   Observe the opening 330 days of team sheets and four years of development."
        );
        println!();
        println!("  days       world ticks to simulate (default {DEFAULT_DAYS})");
        println!("  --every N  print an interim report every N days");
        println!("  --seed S   pin the simulation seed before generation");
        println!(
            "  --parallel   simulate countries concurrently with country-specific random streams (default seed 7)"
        );
        println!(
            "  --threads N  country workers with --parallel (default: available CPUs), otherwise world and match workers"
        );
        println!(
            "  OF_CENSUS_HEAP_DIR  use a temporary Windows heap file in this directory (OF_CENSUS_HEAP_GIB defaults to 64)"
        );
        println!();
        println!("A/B arms — set to 1 to DISARM the named market arm:");
        for (name, what) in Self::ARMS {
            println!("  {name:<26} {what}");
        }
        println!();
        println!("  OF_TRACE_PLAYER=<id>       one funnel line per stage, to stderr");
    }

    /// The one line every run's output must carry: which arms were live.
    fn print_arms() {
        let disarmed: Vec<&str> = Self::ARMS
            .iter()
            .filter(|(name, _)| {
                std::env::var(name)
                    .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "on" | "yes"))
                    .unwrap_or(false)
            })
            .map(|(name, _)| *name)
            .collect();
        if disarmed.is_empty() {
            println!("market arms: all live (production)");
        } else {
            println!("market arms: DISARMED {}", disarmed.join(", "));
        }
    }
}

impl SimHarness {
    pub fn from_args() {
        Self::from_arguments(args().skip(1).collect());
    }

    pub fn from_arguments(args: Vec<String>) {
        if args.first().is_some_and(|arg| arg == "--report") {
            if let Err(error) = report::TransferCensusReport::run(&args[1..]) {
                eprintln!("transfer census report failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        // Quiet by default: the world generator and the national-callup pass
        // emit a warn line per synthetic squad, which would bury the report.
        env_logger::Builder::from_env(Env::default().default_filter_or("error")).init();

        if args.iter().any(|a| a == "--help" || a == "-h") {
            HarnessUsage::print();
            return;
        }
        let run = CensusRun::parse(args.iter().cloned()).unwrap_or_else(|e| panic!("{e}"));
        let mut days = DEFAULT_DAYS;
        let mut every = None;
        let mut observe_football = false;
        let mut options = run.arguments.iter();
        while let Some(arg) = options.next() {
            match arg.as_str() {
                "--guard-observers" => observe_football = true,
                "--every" => {
                    let value = options.next().expect("--every requires days");
                    every = Some(value.parse().expect("invalid interval"));
                }
                _ => {
                    days = arg
                        .parse()
                        .expect("expected a day count or a census option")
                }
            }
        }
        run.apply();

        if observe_football {
            guards::FootballGuards::provenance(&args)
                .expect("guard observer executable provenance");
        }
        HarnessUsage::print_arms();
        eprintln!("generating world…");
        let gen_start = Instant::now();
        let mut harness = SimHarness::generate();
        run.report(harness.data.date.date());
        eprintln!(
            "world generated in {:.1}s — simulating {days} days",
            gen_start.elapsed().as_secs_f64(),
        );

        // Report the world as generated, so every later number reads against
        // its starting point rather than against zero.
        harness.transfers.opening_report(&harness.data);

        harness.run(days, every, observe_football);
    }
}

/// Silences the unused-import warning for `NaiveDate` on builds where the
/// census helpers are inlined away; the type is part of the public
/// signatures above.
#[allow(dead_code)]
fn _type_anchor(_: NaiveDate, _: SquadAssetClass) {}

/// The wage fold, on fixtures.
///
/// The census is a running tracker over a whole world, so every defect it
/// has ever had was a classification defect visible in ONE pair of
/// snapshots — a loan leg banked at ratio 1.0, a free signing banked as a
/// permanent move — and each cost a full run to find. Four `MoveKind`
/// pairs and the C1 expiry pair, asserted directly.
#[cfg(test)]
mod census_tests {
    use super::*;

    struct Fx;

    impl Fx {
        const TODAY: (i32, u32, u32) = (2027, 7, 1);

        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(Self::TODAY.0, Self::TODAY.1, Self::TODAY.2).unwrap()
        }

        /// A contracted senior at `club_id` on `wage`, with a deal that
        /// still has a year to run.
        fn snapshot(club_id: u32, wage: u32) -> PlayerSnapshot {
            PlayerSnapshot {
                club_id,
                wage,
                league_reputation: 6_000,
                country_id: 1,
                age: 26,
                availability: Availability::None,
                starter_ratio: 0.8,
                tenure_days: 400,
                nationality_country_id: 1,
                nationality_region: None,
                on_loan: false,
                owner_club_id: club_id,
                contract_expiration: Self::date() + Duration::days(365),
            }
        }

        /// A census holding `before` as yesterday's reading for player 1.
        fn census(before: PlayerSnapshot) -> PlayerSideCensus {
            let mut census = PlayerSideCensus::default();
            census.snapshots.insert(1, before);
            census
        }

        /// Fold one comparison, with the market recording a permanent
        /// move for him today unless `recorded` says otherwise.
        fn fold(census: &mut PlayerSideCensus, now: &PlayerSnapshot, recorded: bool) {
            let permanent: HashSet<u32> = if recorded {
                HashSet::from([1])
            } else {
                HashSet::new()
            };
            census.fold_move(
                1,
                now,
                &HashMap::new(),
                &HashMap::new(),
                &permanent,
                Self::date(),
            );
        }
    }

    #[test]
    fn a_permanent_move_is_the_only_pair_that_carries_a_wage() {
        let before = Fx::snapshot(10, 100_000);
        let mut census = Fx::census(before);
        let mut now = Fx::snapshot(20, 60_000);
        now.league_reputation = 4_000;
        Fx::fold(&mut census, &now, true);

        assert_eq!(census.wage_moves.len(), 1);
        let m = census.wage_moves[0];
        assert!((m.ratio - 0.6).abs() < 1e-9, "{}", m.ratio);
        assert_eq!(m.direction_label(), "down");
        assert!(m.starter, "0.8 of the starts is a starter");
        assert_eq!(census.wage_moves_dropped_free, 0);
        assert_eq!(census.wage_moves_dropped_unrecorded, 0);
    }

    #[test]
    fn a_loan_leg_is_never_a_wage_move_in_either_direction() {
        // Out: he is lent to club 20 and keeps the parent's deal.
        let before = Fx::snapshot(10, 100_000);
        let mut census = Fx::census(before);
        let mut out = Fx::snapshot(20, 100_000);
        out.on_loan = true;
        out.owner_club_id = 10;
        Fx::fold(&mut census, &out, true);
        assert!(census.wage_moves.is_empty(), "a loan out pays the parent");

        // …and back again, to the club that owns him.
        let mut census = Fx::census(out);
        let back = Fx::snapshot(10, 100_000);
        Fx::fold(&mut census, &back, true);
        assert!(census.wage_moves.is_empty(), "a loan return is not a move");
    }

    #[test]
    fn a_buyout_is_a_conversion_and_not_a_club_change() {
        let mut on_loan = Fx::snapshot(20, 100_000);
        on_loan.on_loan = true;
        on_loan.owner_club_id = 10;
        let bought = Fx::snapshot(20, 100_000);

        assert_eq!(
            MoveKind::classify(&on_loan, &bought),
            Some(MoveKind::LoanConversion),
            "the club id never changes, so only the contract can say"
        );
        let mut census = Fx::census(on_loan);
        Fx::fold(&mut census, &bought, true);
        assert!(census.wage_moves.is_empty());
    }

    /// C1 — the defect the whole cell was contaminated by. A deal expires
    /// on 30 June and the free-agent match signs him elsewhere the same
    /// tick: BOTH snapshots are contracted, the club id changed, and the
    /// pair read as a permanent move at whatever the open market paid.
    #[test]
    fn a_contract_that_had_already_expired_is_a_free_signing() {
        let mut before = Fx::snapshot(10, 100_000);
        before.contract_expiration = Fx::date();
        let mut census = Fx::census(before);
        let now = Fx::snapshot(20, 55_000);
        Fx::fold(&mut census, &now, true);

        assert!(census.wage_moves.is_empty());
        assert_eq!(census.wage_moves_dropped_free, 1);
    }

    /// …and the second, independent test: the market has to have recorded
    /// a `Permanent` move. A `Free` history row is exactly the one the
    /// wage table must never see.
    #[test]
    fn a_club_change_the_market_never_recorded_as_permanent_is_dropped() {
        let before = Fx::snapshot(10, 100_000);
        let mut census = Fx::census(before);
        let now = Fx::snapshot(20, 55_000);
        Fx::fold(&mut census, &now, false);

        assert!(census.wage_moves.is_empty());
        assert_eq!(census.wage_moves_dropped_unrecorded, 1);
    }

    /// C2 — the quiet rungs. "No signal" must not absorb the population
    /// that has every reason to take less money.
    #[test]
    fn the_availability_ladder_reads_loudest_first() {
        assert!(Availability::Requested.is_pushed());
        assert!(Availability::Unhappy.is_pushed());
        assert!(!Availability::NotNeeded.is_pushed());
        assert!(!Availability::None.is_pushed());
        // Every rung is printable and distinct.
        let labels: HashSet<&'static str> = Availability::ALL.iter().map(|a| a.label()).collect();
        assert_eq!(labels.len(), Availability::ALL.len());
    }

    /// C3 — a step up and a step down are different questions, and the
    /// terms table must be able to ask them separately.
    #[test]
    fn the_stage_direction_is_the_same_band_the_wage_table_uses() {
        assert_eq!(CensusFacts::stage_direction(7_000, 6_000), "up");
        assert_eq!(CensusFacts::stage_direction(6_000, 7_000), "down");
        assert_eq!(CensusFacts::stage_direction(6_000, 5_800), "same");
    }
}

// ---------------------------------------------------------------------
// Corridor census — the transfer GEOGRAPHY
// ---------------------------------------------------------------------

/// Where players actually moved, measured against where the country cards
/// say they should.
///
/// The two cases this exists for cannot be seen in any of the censuses
/// above: a Russian free agent landing at a Brazilian club and a marquee
/// signing dumped a division down five months later are both ordinary rows
/// in the move census. They are only visible as GEOGRAPHY — a corridor that
/// does not exist in football, and a cohort of signings that unwind.
///
/// Everything here is cohort-level. "Batrakov stays at Galatasaray" is not
/// a test (memory `feedback_balance_system_not_cases`).
struct CorridorCensus;

/// One cross-border move, reduced to its geography.
struct CorridorMove {
    nationality: u32,
    from_country: u32,
    to_country: u32,
    /// Both ends as CLUBS. A loan's geography is a deal between two of
    /// them — who lent him and where he landed — and the country pair
    /// alone cannot answer either the quota row or the lender
    /// concentration row.
    from_club: u32,
    to_club: u32,
    kind: MoveGeographyKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MoveGeographyKind {
    Permanent,
    Loan,
    Free,
}

/// Facts about one country the census reads repeatedly.
struct CensusCountry {
    code: String,
    continent_id: u32,
    region: ScoutingRegion,
}

impl CorridorCensus {
    /// Nationalities reported individually, by cross-border move volume.
    const TOP_EXPORTERS: usize = 25;
    /// Destinations listed per nationality.
    const TOP_DESTINATIONS: usize = 6;
    /// Card entries an actual move has to land inside to count toward
    /// `corridor_overlap`.
    const CARD_TOP_N: usize = 8;
    /// Import capacity below which a league is not one that signs names
    /// from another continent.
    const LOW_CAPACITY: f32 = 0.2;
    /// Corridor bands a cross-border loan's ROUTE falls into, strongest
    /// first. Set from the shipped cards rather than picked: Argentina →
    /// Spain and Brazil → Portugal read 1.000, Russia → Turkey 0.408, Spain →
    /// Portugal 0.245, England → the Eredivisie 0.183, Italy → Romania 0.067
    /// — the weakest route real loans actually use. Below that last figure
    /// are the pairs no loan should join: Russia → Japan 0.085, Argentina →
    /// Indonesia 0.082, Turkey → Japan 0.037, England → Japan 0.023.
    const ROUTE_BANDS: [f32; 3] = [0.30, 0.15, 0.06];
    const ROUTE_BAND_LABELS: [&'static str; 4] = [
        ">= 0.30  worked route",
        "0.15-0.30  known",
        "0.06-0.15  thin",
        "<  0.06  no business",
    ];
    /// Corridor below which a route is worth naming in the census by volume.
    /// The band boundary, so the table and the bands cannot disagree.
    const THIN_LOAN_ROUTE: f32 = Self::ROUTE_BANDS[2];
    /// Reputation step up that makes a signing a "step up", and the step
    /// down that makes the exit a dump.
    const STEP_UP: i32 = 1500;
    const DUMP_DOWN: i32 = 2000;

    fn report(data: &SimulatorData, day: u32) {
        let countries = Self::country_index(data);
        let clubs = Self::club_index(data);
        let nationality = Self::nationality_index(data);
        let moves = Self::collect_moves(data, &clubs, &nationality);

        println!("\n== corridor census (day {day}) ==");
        Self::print_matrix(data, &moves, &countries);
        Self::print_kind_matrix(data, &moves, &countries);
        Self::print_loan_routes(data, &moves, &countries);
        Self::print_loan_geography(data, &moves, &countries, day);
        Self::print_returning_flow(&moves, &countries);
        Self::print_implausible(data, &moves, &countries);
        Self::print_import_capacity(data, &countries);
        Self::print_free_agent_visibility(data, data.date.date());
        Self::print_foreign_share(data, &clubs, &countries);
        Self::print_step_up_then_dumped(data);
        Self::print_knowledge(data);
    }

    fn country_index(data: &SimulatorData) -> HashMap<u32, CensusCountry> {
        data.country_info
            .values()
            .map(|info| {
                (
                    info.id,
                    CensusCountry {
                        code: info.code.clone(),
                        continent_id: info.continent_id,
                        region: ScoutingRegion::from_country(info.continent_id, &info.code),
                    },
                )
            })
            .collect()
    }

    /// club (and team) id -> (country id, plays in the top division).
    fn club_index(data: &SimulatorData) -> HashMap<u32, (u32, bool)> {
        let mut out = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                let top_league = country.leagues.leagues.iter().max_by_key(|l| l.reputation);
                for club in &country.clubs {
                    let in_top = match (club.teams.main().and_then(|t| t.league_id), top_league) {
                        (Some(id), Some(league)) => id == league.id,
                        _ => false,
                    };
                    out.insert(club.id, (country.id, in_top));
                    for team in &club.teams.teams {
                        out.entry(team.id).or_insert((country.id, false));
                    }
                }
            }
        }
        out
    }

    fn nationality_index(data: &SimulatorData) -> HashMap<u32, u32> {
        let mut out = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    for team in &club.teams.teams {
                        for player in &team.players.players {
                            out.insert(player.id, player.country_id);
                        }
                    }
                }
                for player in &country.retired_players {
                    out.insert(player.id, player.country_id);
                }
            }
        }
        for player in &data.free_agents {
            out.insert(player.id, player.country_id);
        }
        out
    }

    /// Every completed CROSS-BORDER move in the world's history, once.
    fn collect_moves(
        data: &SimulatorData,
        clubs: &HashMap<u32, (u32, bool)>,
        nationality: &HashMap<u32, u32>,
    ) -> Vec<CorridorMove> {
        let mut seen: HashSet<(u32, NaiveDate, u32)> = HashSet::new();
        let mut out = Vec::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for t in &country.transfer_market.transfer_history {
                    if !seen.insert((t.player_id, t.transfer_date, t.to_club_id)) {
                        continue;
                    }
                    let Some((to_country, _)) = clubs.get(&t.to_club_id) else {
                        continue;
                    };
                    // The ORIGIN first, the club index only as a fallback.
                    //
                    // A free signing is written with `from_club_id: 0` —
                    // the pool has no club — so resolving the origin through
                    // the club index alone dropped every `TransferType::Free`
                    // row on the floor. That is the whole free-agent half of
                    // the geography, and it is why the first run of this
                    // census reported "cross-continent FREE signings: 0 of 0"
                    // and "Europe → South America: 0 moves": most such moves
                    // are free, and none of them could be seen.
                    let from_country = match t.origin_country_id {
                        0 => match clubs.get(&t.from_club_id) {
                            Some((country, _)) => *country,
                            None => continue,
                        },
                        origin => origin,
                    };
                    if from_country == *to_country {
                        continue;
                    }
                    let Some(nat) = nationality.get(&t.player_id) else {
                        continue;
                    };
                    out.push(CorridorMove {
                        nationality: *nat,
                        from_country,
                        to_country: *to_country,
                        from_club: t.from_club_id,
                        to_club: t.to_club_id,
                        kind: match t.transfer_type {
                            TransferType::Permanent => MoveGeographyKind::Permanent,
                            TransferType::Loan(_) => MoveGeographyKind::Loan,
                            TransferType::Free => MoveGeographyKind::Free,
                        },
                    });
                }
            }
        }
        out
    }

    /// Top destinations per exporting nationality, and how much of each
    /// nationality's traffic lands inside its card's own top-8 export list.
    fn print_matrix(
        data: &SimulatorData,
        moves: &[CorridorMove],
        countries: &HashMap<u32, CensusCountry>,
    ) {
        let mut by_nationality: HashMap<u32, HashMap<u32, usize>> = HashMap::new();
        for m in moves {
            *by_nationality
                .entry(m.nationality)
                .or_default()
                .entry(m.to_country)
                .or_insert(0) += 1;
        }
        let mut ranked: Vec<(u32, usize)> = by_nationality
            .iter()
            .map(|(nat, dests)| (*nat, dests.values().sum()))
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate(Self::TOP_EXPORTERS);

        println!(
            "\n-- corridors: top {} exporting nationalities --",
            Self::TOP_EXPORTERS
        );
        let mut overlap_hits = 0usize;
        let mut full_hits = 0usize;
        let mut overlap_total = 0usize;
        for (nat, volume) in &ranked {
            // The card's own head. Already normalised and sorted by weight
            // at load, so the first N entries are the top N corridors.
            let full_card: Vec<u32> = data
                .market_map
                .profile(*nat)
                .export
                .iter()
                .map(|c| c.country_id)
                .collect();
            let card: Vec<u32> = full_card.iter().copied().take(Self::CARD_TOP_N).collect();

            let dests = &by_nationality[nat];
            let mut top: Vec<(&u32, &usize)> = dests.iter().collect();
            top.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
            let listed: Vec<String> = top
                .iter()
                .take(Self::TOP_DESTINATIONS)
                .map(|(id, count)| {
                    let marker = if card.contains(id) || **id == *nat {
                        ""
                    } else {
                        "*"
                    };
                    format!("{}{marker}:{count}", Self::code(countries, **id))
                })
                .collect();

            // Going HOME is always a plausible move — it is the one case
            // `MarketAffinity` returns 1.0 for unconditionally — so a
            // national returning to his own country is a corridor hit, not
            // a miss. Counting it as a miss (the first cut of this metric
            // did) charges the model for the single most defensible move
            // in football.
            let inside: usize = dests
                .iter()
                .filter(|(id, _)| card.contains(id) || **id == *nat)
                .map(|(_, count)| *count)
                .sum();
            // The same reading against the WHOLE card, so the top-8 window
            // can be told apart from genuine off-corridor movement: a
            // nationality whose card names a destination at rank nine
            // scores a miss on the tight metric and a hit on this one.
            let inside_full: usize = dests
                .iter()
                .filter(|(id, _)| full_card.contains(id) || **id == *nat)
                .map(|(_, count)| *count)
                .sum();
            full_hits += inside_full;
            overlap_hits += inside;
            overlap_total += volume;

            println!(
                "  {:>3} {:>4} moves  overlap {:>5.1}%  [{}]",
                Self::code(countries, *nat),
                volume,
                Self::share(inside, *volume) * 100.0,
                listed.join(" "),
            );
        }
        println!(
            "  corridor_overlap (all top-{} exporters): {:.2}   [target >= 0.70]   \
             (* = destination outside the nationality card's top-{})",
            Self::TOP_EXPORTERS,
            Self::share(overlap_hits, overlap_total),
            Self::CARD_TOP_N,
        );
        println!(
            "  corridor_overlap against the WHOLE card: {:.2}   \
             (separates the top-{} window from genuine off-corridor movement)",
            Self::share(full_hits, overlap_total),
            Self::CARD_TOP_N,
        );
    }

    /// Permanent / loan / FREE, per exporting nationality, with each kind's
    /// own corridor overlap.
    ///
    /// In real football the free-agent corridor is TIGHTER than the transfer
    /// one — a released player signs where he is known, because nobody is
    /// paying a fee to find out about him — so `free` overlapping BELOW
    /// `permanent` is a finding, not noise. Before the origin fix this table
    /// could not exist at all: every free row was dropped by the collector.
    fn print_kind_matrix(
        data: &SimulatorData,
        moves: &[CorridorMove],
        countries: &HashMap<u32, CensusCountry>,
    ) {
        #[derive(Default, Clone, Copy)]
        struct KindCounts {
            total: [usize; 3],
            on_card: [usize; 3],
        }
        const KIND_LABELS: [&str; 3] = ["perm", "loan", "free"];
        let index = |kind: MoveGeographyKind| match kind {
            MoveGeographyKind::Permanent => 0,
            MoveGeographyKind::Loan => 1,
            MoveGeographyKind::Free => 2,
        };

        let mut by_nationality: HashMap<u32, KindCounts> = HashMap::new();
        let mut world = KindCounts::default();
        for m in moves {
            let slot = index(m.kind);
            let card: Vec<u32> = data
                .market_map
                .profile(m.nationality)
                .export
                .iter()
                .map(|c| c.country_id)
                .collect();
            let on_card = card.contains(&m.to_country) || m.to_country == m.nationality;
            let entry = by_nationality.entry(m.nationality).or_default();
            entry.total[slot] += 1;
            world.total[slot] += 1;
            if on_card {
                entry.on_card[slot] += 1;
                world.on_card[slot] += 1;
            }
        }

        let mut ranked: Vec<(u32, usize)> = by_nationality
            .iter()
            .map(|(nat, counts)| (*nat, counts.total.iter().sum()))
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate(Self::TOP_EXPORTERS);

        println!("\n-- corridors by MOVE KIND (overlap against the whole export card) --");
        println!("  nat    perm  ov     loan  ov     free  ov");
        for (nat, _) in &ranked {
            let counts = by_nationality[nat];
            println!(
                "  {:>3}  {:>6} {:>5.2}  {:>6} {:>5.2}  {:>6} {:>5.2}",
                Self::code(countries, *nat),
                counts.total[0],
                Self::share(counts.on_card[0], counts.total[0]),
                counts.total[1],
                Self::share(counts.on_card[1], counts.total[1]),
                counts.total[2],
                Self::share(counts.on_card[2], counts.total[2]),
            );
        }
        let world_line: Vec<String> = (0..3)
            .map(|slot| {
                format!(
                    "{}={} ({:.2})",
                    KIND_LABELS[slot],
                    world.total[slot],
                    Self::share(world.on_card[slot], world.total[slot]),
                )
            })
            .collect();
        println!(
            "  WORLD cross-border moves: {}   [free overlap should sit AT OR ABOVE permanent]",
            world_line.join("  "),
        );
    }

    /// Where a borrowed player's PARENT club plays.
    ///
    /// Every table above this one reads a move as `nationality → destination`,
    /// and for a purchase that is the whole geography. A LOAN is business
    /// between two clubs that outlives the signature, so the route the passport
    /// cannot see — which league lent him — is the half that decides whether it
    /// happened. Read on the passport alone, a Brazilian borrowed from Zenit
    /// and a Brazilian borrowed from Flamengo are the same row on Japan's card,
    /// and a J-League side taking a season-long loan from the RPL registers as
    /// textbook geography. This is the view that tells them apart.
    fn print_loan_routes(
        data: &SimulatorData,
        moves: &[CorridorMove],
        countries: &HashMap<u32, CensusCountry>,
    ) {
        let mut routes: HashMap<(u32, u32), usize> = HashMap::new();
        let mut bands = [0usize; Self::ROUTE_BANDS.len() + 1];
        let mut third_bands = [0usize; Self::ROUTE_BANDS.len() + 1];
        let mut total = 0usize;
        let mut going_home = 0usize;
        let mut third_country = 0usize;
        for m in moves.iter().filter(|m| m.kind == MoveGeographyKind::Loan) {
            if !countries.contains_key(&m.from_country) || !countries.contains_key(&m.to_country) {
                continue;
            }
            total += 1;
            *routes.entry((m.from_country, m.to_country)).or_default() += 1;
            // Home is the one cross-border loan route that answers to the
            // player rather than to the two leagues, so it is never off-route
            // however little business the two do — and counting it in the
            // bands below would read a Brazilian leaving Russia for Brazil as
            // the Russia → Brazil corridor, which is not what happened.
            if m.nationality == m.to_country {
                going_home += 1;
                continue;
            }
            let route =
                MarketAffinity::corridor_strength(&data.market_map, m.from_country, m.to_country);
            let band = Self::ROUTE_BANDS
                .iter()
                .position(|bar| route >= *bar)
                .unwrap_or(Self::ROUTE_BANDS.len());
            bands[band] += 1;
            // The THIRD-COUNTRY cohort: he is not from the league lending him
            // and not going home, so the lender's own corridor is the only
            // thing that put these two clubs in a room. An Argentine leaving
            // Argentina is his own country's export whatever the destination;
            // a Brazilian leaving RUSSIA is Russia's business with the
            // destination, and nothing about his passport says the two
            // leagues have ever spoken. The aggregate above is dominated by
            // the first kind and hides the second entirely.
            if m.nationality != m.from_country {
                third_country += 1;
                third_bands[band] += 1;
            }
        }

        println!("\n-- LOAN routes: the league that LENT him, not his passport --");
        println!(
            "  cross-border loans: {total}   of them going home: {going_home} ({:.1}%)",
            Self::share(going_home, total) * 100.0,
        );
        // Continents are the WRONG axis here and the first cut of this table
        // used them: Argentina → Spain and Brazil → Portugal are both
        // cross-continent and both the most ordinary loans in football. The
        // corridor is the axis, and the bottom band is the finding.
        println!("  the rest, by the corridor between the two leagues:");
        for (i, label) in Self::ROUTE_BAND_LABELS.iter().enumerate() {
            println!(
                "    {label:<28} {:>5} ({:.1}%)",
                bands[i],
                Self::share(bands[i], total - going_home) * 100.0,
            );
        }
        println!(
            "  of those, THIRD-COUNTRY (lent by a league he is not from):              {third_country} ({:.1}%)",
            Self::share(third_country, total - going_home) * 100.0,
        );
        for (i, label) in Self::ROUTE_BAND_LABELS.iter().enumerate() {
            println!(
                "    {label:<28} {:>5} ({:.1}%)",
                third_bands[i],
                Self::share(third_bands[i], third_country) * 100.0,
            );
        }
        println!("    [this cohort is what OF_LOAN_ROUTE_OFF moves]");

        let mut ranked: Vec<((u32, u32), usize)> = routes.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let line = |(from, to): &(u32, u32), count: &usize| {
            println!(
                "    {:>3} -> {:<3} {count:>5} loans   corridor {:.3}",
                Self::code(countries, *from),
                Self::code(countries, *to),
                MarketAffinity::corridor_strength(&data.market_map, *from, *to),
            );
        };
        println!("  busiest routes:");
        for (pair, count) in ranked.iter().take(Self::TOP_DESTINATIONS) {
            line(pair, count);
        }
        println!("  busiest routes the two leagues do not work:");
        for (pair, count) in ranked
            .iter()
            .filter(|(pair, _)| {
                MarketAffinity::corridor_strength(&data.market_map, pair.0, pair.1)
                    < Self::THIN_LOAN_ROUTE
            })
            .take(Self::TOP_DESTINATIONS)
        {
            line(pair, count);
        }
    }

    /// The shipped world's own loans-in per club, by borrower country —
    /// the ruler every volume row below is read against.
    ///
    /// Counted directly off `players[].loan` in the shipped database: 3,226
    /// loans that resolve to two clubs, 1,056 of them cross-border. These
    /// are FACTS about the 2026 world rather than targets, so they are
    /// written here once and never derived from anything the model moves.
    const SHIPPED_LOANS_IN_PER_CLUB: [(&'static str, f32); 12] = [
        ("gr", 2.64),
        ("py", 2.17),
        ("pt", 1.97),
        ("nl", 1.89),
        ("es", 1.83),
        ("cl", 1.75),
        ("us", 1.10),
        ("ae", 0.79),
        ("sa", 0.37),
        ("ua", 0.25),
        ("ru", 0.10),
        ("ir", 0.00),
    ];
    /// The same world's lender concentration: over parents with three or
    /// more cross-border loans, the mean number of distinct destination
    /// countries and the mean share taken by the top one.
    const SHIPPED_LENDER_COUNTRIES: f32 = 3.6;
    const SHIPPED_LENDER_TOP_SHARE: f32 = 0.40;
    /// Cross-border loans a lender needs before its spread means anything.
    const CONCENTRATION_MIN_LOANS: usize = 3;

    /// The four rows the loan-geography model is judged on: where loans
    /// land, whether they land inside the registration rules, who lends
    /// them, and whether the pairs are ones any card names.
    ///
    /// Read per destination and on the third-country cohort, never on the
    /// aggregate — the aggregate is dominated by nationals going home and
    /// hides every defect these rows exist to show.
    fn print_loan_geography(
        data: &SimulatorData,
        moves: &[CorridorMove],
        countries: &HashMap<u32, CensusCountry>,
        day: u32,
    ) {
        let seasons = (day as f32 / 365.0).max(0.01);
        let quotas = Self::quota_index(data);
        let clubs_per_country = Self::clubs_per_country(data);

        let loans: Vec<&CorridorMove> = moves
            .iter()
            .filter(|m| m.kind == MoveGeographyKind::Loan)
            .filter(|m| {
                countries.contains_key(&m.from_country) && countries.contains_key(&m.to_country)
            })
            .collect();

        Self::print_loans_in_per_club(&loans, countries, &clubs_per_country, seasons);
        Self::print_quota_landings(&loans, &quotas);
        Self::print_lender_concentration(&loans);
        Self::print_derived_only_loans(data, &loans, countries);
    }

    /// club -> (country, foreigner quota, foreigners registered) for every
    /// club in the executed world.
    fn quota_index(data: &SimulatorData) -> HashMap<u32, (u32, Option<u8>, usize)> {
        let mut out = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                let limit = country.regulations.foreign_player_limit;
                for club in &country.clubs {
                    let foreigners = club
                        .teams
                        .main()
                        .map(|team| {
                            team.players
                                .iter()
                                .filter(|p| p.country_id != country.id)
                                .count()
                        })
                        .unwrap_or(0);
                    out.insert(club.id, (country.id, limit, foreigners));
                }
            }
        }
        out
    }

    fn clubs_per_country(data: &SimulatorData) -> HashMap<u32, usize> {
        let mut out: HashMap<u32, usize> = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                out.insert(country.id, country.clubs.len());
            }
        }
        out
    }

    /// Row 1 — cross-border loans IN per club per season, beside the
    /// shipped world's own figure for the same country.
    fn print_loans_in_per_club(
        loans: &[&CorridorMove],
        countries: &HashMap<u32, CensusCountry>,
        clubs_per_country: &HashMap<u32, usize>,
        seasons: f32,
    ) {
        let mut by_destination: HashMap<u32, usize> = HashMap::new();
        for m in loans {
            *by_destination.entry(m.to_country).or_insert(0) += 1;
        }

        println!("\n-- LOANS IN per club per season, against the shipped world --");
        println!(
            "  {:>4} {:>8} {:>10} {:>10}   [target: within 2x shipped; a shipped 0 reads <= 0.5]",
            "cc", "loans", "per club", "shipped",
        );
        for (code, shipped) in Self::SHIPPED_LOANS_IN_PER_CLUB {
            let Some((id, _)) = countries.iter().find(|(_, c)| c.code == code) else {
                continue;
            };
            let count = by_destination.get(id).copied().unwrap_or(0);
            let clubs = clubs_per_country.get(id).copied().unwrap_or(0).max(1);
            println!(
                "  {code:>4} {count:>8} {:>10.2} {shipped:>10.2}",
                count as f32 / clubs as f32 / seasons,
            );
        }
    }

    /// Row 2 — loans landing at a club that is at or over its league's
    /// foreigner quota once the signing is counted. The model's answer has
    /// to be zero: a slot nobody holds cannot be spent.
    fn print_quota_landings(
        loans: &[&CorridorMove],
        quotas: &HashMap<u32, (u32, Option<u8>, usize)>,
    ) {
        let mut into_quota_leagues = 0usize;
        let mut over_quota = 0usize;
        for m in loans {
            let Some((country_id, Some(limit), foreigners)) = quotas.get(&m.to_club) else {
                continue;
            };
            if m.nationality == *country_id {
                continue;
            }
            into_quota_leagues += 1;
            if *foreigners > *limit as usize {
                over_quota += 1;
            }
        }
        println!("\n-- LOANS into leagues that count passports --");
        println!(
            "  foreign-passport loans into a quota league: {into_quota_leagues}   \
             of them at a club now OVER quota: {over_quota} ({:.1}%)   [target 0]",
            Self::share(over_quota, into_quota_leagues) * 100.0,
        );
    }

    /// Row 3 — lender concentration. A club that lends abroad lends to the
    /// same two or three places; the shipped world says 3.6 distinct
    /// destinations and 40% of the traffic on the top one.
    fn print_lender_concentration(loans: &[&CorridorMove]) {
        let mut by_lender: HashMap<u32, HashMap<u32, usize>> = HashMap::new();
        for m in loans {
            *by_lender
                .entry(m.from_club)
                .or_default()
                .entry(m.to_country)
                .or_insert(0) += 1;
        }
        let busy: Vec<&HashMap<u32, usize>> = by_lender
            .values()
            .filter(|dests| dests.values().sum::<usize>() >= Self::CONCENTRATION_MIN_LOANS)
            .collect();
        let lenders = busy.len();
        let mean_countries = if lenders == 0 {
            0.0
        } else {
            busy.iter().map(|d| d.len()).sum::<usize>() as f32 / lenders as f32
        };
        let mean_top_share = if lenders == 0 {
            0.0
        } else {
            busy.iter()
                .map(|d| {
                    let total: usize = d.values().sum();
                    d.values().copied().max().unwrap_or(0) as f32 / total.max(1) as f32
                })
                .sum::<f32>()
                / lenders as f32
        };
        println!("\n-- LENDER concentration (parents with >= 3 cross-border loans) --");
        println!(
            "  lenders: {lenders}   mean distinct destinations: {mean_countries:.2} \
             [shipped {:.1}]   mean top-country share: {mean_top_share:.2} [shipped {:.2}]",
            Self::SHIPPED_LENDER_COUNTRIES,
            Self::SHIPPED_LENDER_TOP_SHARE,
        );
    }

    /// Row 4 — loans on a pair NO card names, split by whether the
    /// destination is a league that imports at all.
    ///
    /// The derived prior hands every country in a region the whole
    /// region's corridor table, so a league that imports nothing inherits
    /// the reach of the one in its region that does. If this row stays
    /// populated below `LOW_CAPACITY` after the three parties are priced,
    /// the prior is where the rest of it lives.
    fn print_derived_only_loans(
        data: &SimulatorData,
        loans: &[&CorridorMove],
        countries: &HashMap<u32, CensusCountry>,
    ) {
        let mut derived_low = 0usize;
        let mut derived_high = 0usize;
        let mut total = 0usize;
        let mut worst: HashMap<(u32, u32), usize> = HashMap::new();
        for m in loans {
            if m.nationality == m.to_country {
                continue;
            }
            total += 1;
            let reading = data.market_map.corridor(m.from_country, m.to_country);
            if reading.data_import.is_some() || reading.data_export.is_some() {
                continue;
            }
            if data.market_map.import_capacity(m.to_country) < Self::LOW_CAPACITY {
                derived_low += 1;
                *worst.entry((m.from_country, m.to_country)).or_insert(0) += 1;
            } else {
                derived_high += 1;
            }
        }
        println!("\n-- LOANS on a pair no card names --");
        println!(
            "  into a league that imports (capacity >= {:.1}): {derived_high} ({:.1}%)",
            Self::LOW_CAPACITY,
            Self::share(derived_high, total) * 100.0,
        );
        println!(
            "  into one that does not     (capacity <  {:.1}): {derived_low} ({:.1}%)   \
             [target <= 1.0%]",
            Self::LOW_CAPACITY,
            Self::share(derived_low, total) * 100.0,
        );
        let mut ranked: Vec<((u32, u32), usize)> = worst.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for ((from, to), count) in ranked.iter().take(Self::TOP_DESTINATIONS) {
            println!(
                "    {:>3} -> {:<3} {count:>5} loans   capacity {:.2}",
                Self::code(countries, *from),
                Self::code(countries, *to),
                data.market_map.import_capacity(*to),
            );
        }
    }

    /// How readily each country's clubs sign names from outside their own
    /// corridors, and what the two axes behind it read.
    ///
    /// Everything that keys on `import_capacity` — the free-agent reach
    /// floor, the cross-continent gate's standing relief, the money floor —
    /// is only as sound as this number. If the shipped Gulf wages are
    /// modest, the Gulf reads mid rather than high and every one of those is
    /// quietly weaker than designed, with nothing in any other table saying
    /// so.
    fn print_import_capacity(data: &SimulatorData, countries: &HashMap<u32, CensusCountry>) {
        let mut rows: Vec<(u32, f32, f32, u32)> = Vec::new();
        for id in countries.keys() {
            let capacity = data.market_map.import_capacity(*id);
            if capacity <= 0.0 {
                continue;
            }
            let profile = data.market_map.profile(*id);
            let wage = data
                .market_map
                .facts(*id)
                .map(|f| f.median_top_flight_wage)
                .unwrap_or(0);
            rows.push((*id, capacity, profile.foreign_share, wage));
        }
        if rows.is_empty() {
            println!("\n-- import_capacity: no country cards loaded --");
            return;
        }
        rows.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        println!(
            "\n-- import_capacity (n={}): 0.5 x foreign-share axis + 0.5 x wage axis --",
            rows.len()
        );
        println!("  rank  cc   capacity  foreign_share  median_top_flight_wage");
        let show = |label: &str, row: &(u32, f32, f32, u32)| {
            println!(
                "  {label:>4}  {:>3}  {:>8.3}  {:>13.2}  {:>22}",
                Self::code(countries, row.0),
                row.1,
                row.2,
                row.3,
            );
        };
        for (rank, row) in rows.iter().take(15).enumerate() {
            show(&format!("{}", rank + 1), row);
        }
        println!("  ...");
        let tail_start = rows.len().saturating_sub(5);
        for (offset, row) in rows.iter().skip(tail_start).enumerate() {
            show(&format!("{}", tail_start + offset + 1), row);
        }
        // The countries the money corridor is ABOUT, named explicitly.
        // Everything that keys on capacity — the standing relief, the
        // name term, the money floor — was designed around the Gulf and
        // MLS reading HIGH, and a top-15 list cannot say whether they do.
        println!("  -- money-corridor references --");
        for code in ["sa", "ae", "qa", "us", "cn", "jp", "tr", "ru", "br", "cm"] {
            let Some((rank, row)) = rows
                .iter()
                .enumerate()
                .find(|(_, row)| Self::code(countries, row.0) == code)
            else {
                continue;
            };
            show(&format!("{}", rank + 1), row);
        }
    }

    /// The free-agent visibility layer, read directly off the live pool.
    ///
    /// The calibration instrument for the market bars. For every pool
    /// player it asks how many countries can see him at his CURRENT stage,
    /// and splits the answer by whether the world's cards name his
    /// nationality as an import market anywhere at all.
    ///
    /// An ON-card nationality with nobody able to see him is the failure the
    /// first cut of the bars produced (a released Brazilian read 0.26
    /// against a Fresh bar of 0.35 — the strongest free corridor in the data
    /// refused). An OFF-card nationality visible to half the planet is the
    /// opposite failure. Both are here, on one line each.
    ///
    /// Note what this does NOT claim: `last_block` records one reason from
    /// one buyer with the buyer discarded, so the block histogram below is
    /// split by the PLAYER's card standing, not by the pair. It answers
    /// "does market_unfamiliar concentrate on the men no card describes?",
    /// which is the § B5 question.
    fn print_free_agent_visibility(data: &SimulatorData, date: NaiveDate) {
        // Which nationalities the world's cards name as import markets.
        let mut on_card: HashSet<u32> = HashSet::new();
        for country_id in data.country_info.keys() {
            for corridor in &data.market_map.profile(*country_id).import {
                on_card.insert(corridor.country_id);
            }
        }
        // Buying countries, sampled by the ones that actually run a league.
        let buyers: Vec<u32> = data
            .country_info
            .keys()
            .copied()
            .filter(|id| {
                data.market_map
                    .facts(*id)
                    .map(|f| f.top_flight_reputation > 0)
                    .unwrap_or(false)
            })
            .collect();
        if buyers.is_empty() || data.free_agents.is_empty() {
            println!("\n-- free-agent visibility: no pool or no leagues --");
            return;
        }

        // [on_card][stage] -> (players, sum of countries that can see him)
        let mut cells = [[(0usize, 0usize); 5]; 2];
        let mut blocks: [HashMap<&'static str, usize>; 2] = [HashMap::new(), HashMap::new()];
        for player in &data.free_agents {
            // A shipped pool player carries no market state until the first
            // release sweep stamps one, so reading only the players who have
            // one made this table EMPTY on day 0 — which is the day the
            // calibration most wants to read. A man with no state has been
            // available for no modelled time and is known where he is from.
            let state = player.free_agent_state();
            let days_free = state
                .map(|s| (date - s.free_since).num_days().max(0))
                .unwrap_or(0);
            let stage = MarketStage::from_days_free(days_free);
            let bar = FreeAgentMarketCalculator::visibility_bar(stage);
            let nationality = player.country_id;
            let last_country = state.and_then(|s| s.last_country_id).unwrap_or(nationality);
            let side = usize::from(on_card.contains(&nationality));
            let name_reach = FreeAgentMarketCalculator::name_reach(
                player.reference_reputation(
                    data.country_info
                        .get(&nationality)
                        .map(|info| info.reputation)
                        .unwrap_or(0),
                ),
            );
            let visible = buyers
                .iter()
                .filter(|buyer| **buyer != nationality && **buyer != last_country)
                .filter(|buyer| {
                    let capacity = data.market_map.import_capacity(**buyer);
                    let profile = data.market_map.profile(**buyer);
                    let affinity = MarketAffinity::affinity(
                        &data.market_map,
                        MarketAffinityInputs {
                            buyer_country_id: **buyer,
                            nationality_country_id: nationality,
                            current_country_id: last_country,
                            kind: GeographyMoveKind::Talent,
                            benefactor: 0.0,
                        },
                    )
                    .max(
                        0.5 * data
                            .market_map
                            .profile(nationality)
                            .export_weight(**buyer)
                            .unwrap_or(0.0),
                    );
                    let reach = (0.5 * profile.import_weight(nationality).unwrap_or(0.0))
                        .max(0.5 * profile.import_weight(last_country).unwrap_or(0.0))
                        .max(0.6 * capacity)
                        .max(0.15);
                    FreeAgentMarketCalculator::visibility(
                        affinity, reach, days_free, name_reach, capacity,
                    ) >= bar
                })
                .count();
            let stage_index = match stage {
                MarketStage::Fresh => 0,
                MarketStage::Open => 1,
                MarketStage::Flexible => 2,
                MarketStage::Desperate => 3,
                MarketStage::LastChance => 4,
            };
            cells[side][stage_index].0 += 1;
            cells[side][stage_index].1 += visible;
            if let Some((_, reason)) = state.and_then(|s| s.last_block) {
                *blocks[side].entry(reason.label()).or_insert(0) += 1;
            }
        }

        const STAGE_LABELS: [&str; 5] = ["Fresh", "Open", "Flexible", "Desperate", "LastChance"];
        println!(
            "\n-- free-agent visibility: foreign markets that can see each pool player, \
             by stage (n countries={}) --",
            buyers.len()
        );
        for side in [1usize, 0] {
            let label = if side == 1 {
                "nationality ON some card "
            } else {
                "nationality on NO card  "
            };
            let cells_text: Vec<String> = (0..5)
                .map(|stage| {
                    let (players, seen) = cells[side][stage];
                    format!(
                        "{}: n={} mean={:.1}",
                        STAGE_LABELS[stage],
                        players,
                        Self::share(seen, players),
                    )
                })
                .collect();
            println!("  {label} {}", cells_text.join("  "));
        }
        println!("  [target: ON-card visible at Fresh; OFF-card near zero at every stage]");

        println!("\n-- free-agent block reasons (last recorded per pool player) --");
        for side in [1usize, 0] {
            let label = if side == 1 {
                "nationality ON some card "
            } else {
                "nationality on NO card  "
            };
            let total: usize = blocks[side].values().sum();
            let mut ranked: Vec<(&&str, &usize)> = blocks[side].iter().collect();
            ranked.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
            let listed: Vec<String> = ranked
                .iter()
                .take(6)
                .map(|(reason, count)| {
                    format!(
                        "{reason}={count} ({:.0}%)",
                        Self::share(**count, total) * 100.0
                    )
                })
                .collect();
            println!("  {label} n={total}  {}", listed.join("  "));
        }
        println!(
            "  [target: market_unfamiliar DOMINATES the off-card row and is rare on the on-card one]"
        );
    }

    /// Europe to South America should be ~entirely nationals going home.
    fn print_returning_flow(moves: &[CorridorMove], countries: &HashMap<u32, CensusCountry>) {
        const EUROPE: u32 = 1;
        const SOUTH_AMERICA: u32 = 3;
        let mut total = 0usize;
        let mut returning = 0usize;
        for m in moves {
            let (Some(from), Some(to)) =
                (countries.get(&m.from_country), countries.get(&m.to_country))
            else {
                continue;
            };
            if from.continent_id != EUROPE || to.continent_id != SOUTH_AMERICA {
                continue;
            }
            total += 1;
            if m.nationality == m.to_country {
                returning += 1;
            }
        }
        println!(
            "\n-- Europe -> South America: {total} moves, {:.2} are nationals returning \
             [target >= 0.90]",
            Self::share(returning, total),
        );
    }

    /// The two moves nobody in football makes.
    fn print_implausible(
        data: &SimulatorData,
        moves: &[CorridorMove],
        countries: &HashMap<u32, CensusCountry>,
    ) {
        let mut free_total = 0usize;
        let mut free_into_poor = 0usize;
        let mut cis_to_africa = 0usize;
        for m in moves {
            let (Some(from), Some(to)) =
                (countries.get(&m.from_country), countries.get(&m.to_country))
            else {
                continue;
            };
            if m.kind == MoveGeographyKind::Free {
                free_total += 1;
                if from.continent_id != to.continent_id
                    && data.market_map.import_capacity(m.to_country) < Self::LOW_CAPACITY
                {
                    free_into_poor += 1;
                }
            }
            let cis_national = countries
                .get(&m.nationality)
                .map(|nat| {
                    matches!(
                        nat.region,
                        ScoutingRegion::EasternEurope | ScoutingRegion::MiddleEastEurope
                    )
                })
                .unwrap_or(false);
            let sub_saharan = matches!(
                to.region,
                ScoutingRegion::WestAfrica | ScoutingRegion::EastSouthAfrica
            );
            if cis_national && sub_saharan {
                cis_to_africa += 1;
            }
        }
        println!(
            "-- cross-continent FREE signings into import_capacity < {:.1}: {free_into_poor} \
             of {free_total} ({:.2}%)  [target < 1%]",
            Self::LOW_CAPACITY,
            Self::share(free_into_poor, free_total) * 100.0,
        );
        println!(
            "-- E.Europe / CIS nationals moving to sub-Saharan Africa (any kind): \
             {cis_to_africa}  [target ~ 0]"
        );
    }

    /// Does each top division carry roughly the foreign share its card
    /// claims?
    fn print_foreign_share(
        data: &SimulatorData,
        clubs: &HashMap<u32, (u32, bool)>,
        countries: &HashMap<u32, CensusCountry>,
    ) {
        let mut rows: Vec<(u32, f32, f32)> = Vec::new();
        for continent in &data.continents {
            for country in &continent.countries {
                let mut foreign = 0usize;
                let mut total = 0usize;
                for club in &country.clubs {
                    if !clubs.get(&club.id).map(|(_, top)| *top).unwrap_or(false) {
                        continue;
                    }
                    let Some(team) = club.teams.main() else {
                        continue;
                    };
                    for player in &team.players.players {
                        total += 1;
                        if player.country_id != country.id {
                            foreign += 1;
                        }
                    }
                }
                if total == 0 {
                    continue;
                }
                let actual = foreign as f32 / total as f32;
                let card = data.market_map.profile(country.id).foreign_share;
                if card <= 0.0 {
                    continue;
                }
                rows.push((country.id, actual, card));
            }
        }
        rows.sort_by(|a, b| {
            (b.1 - b.2)
                .abs()
                .partial_cmp(&(a.1 - a.2).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let within: usize = rows
            .iter()
            .filter(|(_, a, c)| (a - c).abs() <= 0.10)
            .count();
        println!(
            "\n-- top-division foreign share vs card: {within}/{} within +/-10 pts \
             (worst offenders first)",
            rows.len()
        );
        for (country_id, actual, card) in rows.iter().take(8) {
            println!(
                "  {:>3} actual {:.2} card {:.2} ({:+.2})",
                Self::code(countries, *country_id),
                actual,
                card,
                actual - card,
            );
        }
    }

    /// Signings that went badly wrong: bought at a big step UP, sold at a
    /// big step DOWN inside a year. The Galatasaray to Gaziantep shape.
    fn print_step_up_then_dumped(data: &SimulatorData) {
        let mut reputations: HashMap<u32, i32> = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    let rep = club
                        .teams
                        .main()
                        .map(|t| t.reputation.world as i32)
                        .unwrap_or(0);
                    reputations.insert(club.id, rep);
                }
            }
        }

        // One ordered move list per player.
        let mut seen: HashSet<(u32, NaiveDate, u32)> = HashSet::new();
        let mut by_player: HashMap<u32, Vec<(NaiveDate, u32, u32, bool)>> = HashMap::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for t in &country.transfer_market.transfer_history {
                    if !seen.insert((t.player_id, t.transfer_date, t.to_club_id)) {
                        continue;
                    }
                    let permanent = matches!(t.transfer_type, TransferType::Permanent);
                    by_player.entry(t.player_id).or_default().push((
                        t.transfer_date,
                        t.from_club_id,
                        t.to_club_id,
                        permanent,
                    ));
                }
            }
        }

        let mut step_ups = 0usize;
        let mut dumped = 0usize;
        let mut days: Vec<i64> = Vec::new();
        for history in by_player.values_mut() {
            history.sort_by_key(|(date, _, _, _)| *date);
            for i in 0..history.len() {
                let (in_date, from, to, permanent) = history[i];
                if !permanent {
                    continue;
                }
                let (Some(from_rep), Some(to_rep)) = (reputations.get(&from), reputations.get(&to))
                else {
                    continue;
                };
                if to_rep - from_rep < Self::STEP_UP {
                    continue;
                }
                step_ups += 1;
                // Did the same club sell him down again within a year?
                for (out_date, out_from, out_to, out_permanent) in history.iter().skip(i + 1) {
                    if !*out_permanent || *out_from != to {
                        continue;
                    }
                    let elapsed = (*out_date - in_date).num_days();
                    if elapsed > 365 {
                        break;
                    }
                    if let Some(next_rep) = reputations.get(out_to)
                        && to_rep - next_rep >= Self::DUMP_DOWN
                    {
                        dumped += 1;
                        days.push(elapsed);
                    }
                    break;
                }
            }
        }
        days.sort_unstable();
        let median = days.get(days.len() / 2).copied().unwrap_or(0);
        println!(
            "\n-- step-up-then-dumped: {dumped} of {step_ups} step-up signings ({:.2}%), \
             median {median} days  [target < 3%]",
            Self::share(dumped, step_ups) * 100.0,
        );
    }

    /// How many markets each club can actually work, and how many worked a
    /// market this year they had barely touched before.
    fn print_knowledge(data: &SimulatorData) {
        let today = data.date.date();
        let mut bands: Vec<(&'static str, Vec<usize>)> = vec![
            ("elite  (>=7000)", Vec::new()),
            ("strong (5000.. )", Vec::new()),
            ("mid    (3000.. )", Vec::new()),
            ("small  (<3000)  ", Vec::new()),
        ];
        let mut opened = 0usize;
        let mut clubs_total = 0usize;
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    clubs_total += 1;
                    let rep = club.teams.main().map(|t| t.reputation.world).unwrap_or(0);
                    // Invert the walk: a scout knows a handful of countries, so
                    // one pass over the department beats 224 scans of it.
                    let mut coverage: HashMap<u32, u8> = HashMap::new();
                    for staff in club.teams.iter().flat_map(|t| t.staffs.iter()) {
                        for known in &staff.staff_attributes.knowledge.known_countries {
                            let slot = coverage.entry(known.country_id).or_insert(0);
                            *slot = (*slot).max(known.level);
                        }
                    }
                    let best_scout =
                        |source: u32| -> u8 { coverage.get(&source).copied().unwrap_or(0) };
                    let known = data
                        .country_info
                        .keys()
                        .filter(|source| **source != country.id)
                        .filter(|source| {
                            ClubMarketKnowledge::knowledge(
                                &data.market_map,
                                country.id,
                                &club.market_ledger,
                                best_scout(**source),
                                **source,
                                today,
                            ) >= ClubMarketKnowledge::WORKING_KNOWLEDGE
                        })
                        .count();
                    // A market this save OPENED for itself: not on the day-0
                    // squad, worked inside the last year, and worked hard
                    // enough that the club can actually recruit there.
                    //
                    // The `WORKING_KNOWLEDGE` clause is the whole of it. One
                    // signing from a nationality the club had nobody from
                    // writes a ledger row, and reading the row alone counted
                    // that as an opened corridor — which, with 26,000 free
                    // moves in 120 days across 1,414 clubs, is almost every
                    // club almost every window. A corridor is a market the
                    // club can WORK: `knowledge` needs volume (one signing
                    // reads ~0.2 against a 0.3 bar), which is the same bar
                    // the band above this line is counted against.
                    if club.market_ledger.entries().iter().any(|entry| {
                        !entry.bootstrapped
                            && (today - entry.last_signing).num_days() <= 365
                            && club.market_ledger.knowledge(entry.country_id, today)
                                >= ClubMarketKnowledge::WORKING_KNOWLEDGE
                    }) {
                        opened += 1;
                    }
                    let slot = if rep >= 7000 {
                        0
                    } else if rep >= 5000 {
                        1
                    } else if rep >= 3000 {
                        2
                    } else {
                        3
                    };
                    bands[slot].1.push(known);
                }
            }
        }
        println!("\n-- knowledge census: markets a club can work (knowledge >= 0.3) --");
        for (label, mut counts) in bands {
            if counts.is_empty() {
                continue;
            }
            counts.sort_unstable();
            let median = counts[counts.len() / 2];
            let mean = counts.iter().sum::<usize>() as f64 / counts.len() as f64;
            println!(
                "  {label}  n={:<5} median {median:<3} mean {mean:.1}  max {}",
                counts.len(),
                counts.last().copied().unwrap_or(0),
            );
        }
        println!(
            "  clubs that worked a NEW source market in the last year: {opened} of {clubs_total} \
             ({:.1}%)  [target 3-8%]",
            Self::share(opened, clubs_total) * 100.0,
        );
    }

    fn code(countries: &HashMap<u32, CensusCountry>, country_id: u32) -> String {
        countries
            .get(&country_id)
            .map(|c| c.code.clone())
            .unwrap_or_else(|| format!("#{country_id}"))
    }

    fn share(part: usize, whole: usize) -> f64 {
        if whole == 0 {
            0.0
        } else {
            part as f64 / whole as f64
        }
    }
}

// ============================================================
// Scouting funnel census
// ============================================================

/// Where recruitment interest dies before it can become a bid.
///
/// The move census answers "how many players moved"; this answers the
/// prior question a stuck player poses — whether a club that has watched a
/// man for years is even able to put him in front of its recruitment
/// meeting. Every gate between a scout's first viewing and a shortlist
/// place is a threshold on one number, `ScoutPlayerMonitoring::confidence`,
/// and nothing in the sim reports its distribution.
///
/// The load-bearing table is [`Self::print_ladder`]: confidence against how
/// often the row has actually been watched. A file watched twenty times
/// that still reads at its opening value is a ladder with no rungs, and no
/// amount of further scouting will ever move it.
struct ScoutingFunnelCensus;

/// One club's monitoring row, reduced to the numbers the gates read.
struct MonitoringRow {
    confidence: f32,
    times_watched: u16,
    ready: bool,
    source: ScoutMonitoringSource,
    status: ScoutMonitoringStatus,
}

impl ScoutingFunnelCensus {
    /// The bar a row must clear to reach a recruitment-meeting agenda.
    const MEETING_BAR: f32 = ScoutPlayerMonitoring::MEETING_READY_CONFIDENCE;
    /// Watch-count buckets for the ladder table.
    const WATCH_BUCKETS: [u16; 5] = [1, 2, 3, 5, 10];

    fn report(data: &SimulatorData, day: u32) {
        let rows = Self::rows(data);
        println!("\n== scouting funnel census (day {day}) ==");
        Self::print_ladder(&rows);
        Self::print_by_source(&rows);
        Self::print_assignments(data);
        Self::print_meetings(data);
    }

    fn rows(data: &SimulatorData) -> Vec<MonitoringRow> {
        let mut rows = Vec::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    for m in &club.transfer_plan.scout_monitoring {
                        rows.push(MonitoringRow {
                            confidence: m.confidence,
                            times_watched: m.times_watched,
                            ready: m.is_ready_for_meeting(),
                            source: m.source,
                            status: m.status,
                        });
                    }
                }
            }
        }
        rows
    }

    /// Confidence against viewings — the rung test. If the mean confidence
    /// of rows watched ten times equals that of rows watched once, the
    /// ladder does not exist and the meeting bar is unreachable by scouting.
    fn print_ladder(rows: &[MonitoringRow]) {
        println!(
            "\n  monitoring rows: {} (meeting bar {:.2})",
            rows.len(),
            Self::MEETING_BAR
        );
        println!(
            "  {:<14} {:>8} {:>8} {:>8} {:>8} {:>10}",
            "times_watched", "rows", "mean", "max", "ready", "ready%"
        );
        for (i, floor) in Self::WATCH_BUCKETS.iter().enumerate() {
            let ceiling = Self::WATCH_BUCKETS.get(i + 1).copied().unwrap_or(u16::MAX);
            let bucket: Vec<&MonitoringRow> = rows
                .iter()
                .filter(|r| r.times_watched >= *floor && r.times_watched < ceiling)
                .collect();
            if bucket.is_empty() {
                continue;
            }
            let mean = bucket.iter().map(|r| r.confidence).sum::<f32>() / bucket.len() as f32;
            let max = bucket.iter().map(|r| r.confidence).fold(0.0_f32, f32::max);
            let ready = bucket.iter().filter(|r| r.ready).count();
            let label = if ceiling == u16::MAX {
                format!("{floor}+")
            } else if ceiling - floor == 1 {
                format!("{floor}")
            } else {
                format!("{floor}-{}", ceiling - 1)
            };
            println!(
                "  {:<14} {:>8} {:>8.3} {:>8.3} {:>8} {:>9.1}%",
                label,
                bucket.len(),
                mean,
                max,
                ready,
                Self::pct(ready, bucket.len())
            );
        }
        let ready_total = rows.iter().filter(|r| r.ready).count();
        println!(
            "  meeting-ready overall: {ready_total}/{} ({:.1}%)",
            rows.len(),
            Self::pct(ready_total, rows.len())
        );
    }

    /// Which intake wrote the row. The demand-driven pool path and the
    /// year-round breakout watch open files at different confidences, and
    /// only one of them can ever clear the bar — so the mix decides whether
    /// the meeting sees anybody at all.
    fn print_by_source(rows: &[MonitoringRow]) {
        println!(
            "\n  {:<22} {:>8} {:>8} {:>8} {:>8}",
            "source", "rows", "mean", "max", "ready"
        );
        for source in [
            ScoutMonitoringSource::TransferRequest,
            ScoutMonitoringSource::StaffRecommendation,
            ScoutMonitoringSource::MatchStandout,
            ScoutMonitoringSource::ShadowReport,
            ScoutMonitoringSource::KnownPlayerRefresh,
            ScoutMonitoringSource::ManualFollowUp,
        ] {
            let bucket: Vec<&MonitoringRow> = rows.iter().filter(|r| r.source == source).collect();
            if bucket.is_empty() {
                continue;
            }
            let mean = bucket.iter().map(|r| r.confidence).sum::<f32>() / bucket.len() as f32;
            let max = bucket.iter().map(|r| r.confidence).fold(0.0_f32, f32::max);
            println!(
                "  {:<22} {:>8} {:>8.3} {:>8.3} {:>8}",
                format!("{source:?}"),
                bucket.len(),
                mean,
                max,
                bucket.iter().filter(|r| r.ready).count()
            );
        }
        println!("\n  {:<22} {:>8}", "status", "rows");
        for status in [
            ScoutMonitoringStatus::Active,
            ScoutMonitoringStatus::Paused,
            ScoutMonitoringStatus::ReportReady,
            ScoutMonitoringStatus::Rejected,
            ScoutMonitoringStatus::PromotedToShortlist,
            ScoutMonitoringStatus::Negotiating,
            ScoutMonitoringStatus::Signed,
            ScoutMonitoringStatus::Lost,
        ] {
            let n = rows.iter().filter(|r| r.status == status).count();
            if n > 0 {
                println!("  {:<22} {n:>8}", format!("{status:?}"));
            }
        }
    }

    /// The upstream cause the ladder table can only imply: an assignment
    /// that retires after its first report never records a second viewing,
    /// so the per-assignment observation count — which is what sets the
    /// confidence — cannot leave 1.
    fn print_assignments(data: &SimulatorData) {
        let mut total = 0usize;
        let mut completed = 0usize;
        let mut reports: Vec<u32> = Vec::new();
        let mut max_obs = 0u32;
        let mut multi_obs = 0usize;
        let mut obs_total = 0usize;
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    for a in &club.transfer_plan.scouting_assignments {
                        total += 1;
                        if a.completed {
                            completed += 1;
                        }
                        reports.push(a.reports_produced);
                        for o in &a.observations {
                            obs_total += 1;
                            max_obs = max_obs.max(o.observation_count);
                            if o.observation_count > 1 {
                                multi_obs += 1;
                            }
                        }
                    }
                }
            }
        }
        println!("\n  scouting assignments: {total} ({completed} completed)");
        if !reports.is_empty() {
            let mean = reports.iter().sum::<u32>() as f64 / reports.len() as f64;
            println!("  reports produced per assignment: mean {mean:.2}");
        }
        println!(
            "  player observations: {obs_total}, max observation_count {max_obs}, \
             seen more than once {multi_obs} ({:.1}%)",
            Self::pct(multi_obs, obs_total)
        );
    }

    /// What the meetings actually decided. A promotion is the only way a
    /// monitored player who is not transfer-listed reaches a shortlist.
    fn print_meetings(data: &SimulatorData) {
        let mut meetings = 0usize;
        let mut agenda = 0usize;
        let mut promote = 0usize;
        let mut board = 0usize;
        let mut negotiate = 0usize;
        let mut keep = 0usize;
        let mut reject = 0usize;
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    for m in &club.transfer_plan.recruitment_meetings {
                        meetings += 1;
                        agenda += m.decisions.len();
                        for d in &m.decisions {
                            match d.decision {
                                RecruitmentDecisionType::PromoteToShortlist => promote += 1,
                                RecruitmentDecisionType::AskBoardApproval => board += 1,
                                RecruitmentDecisionType::StartNegotiation => negotiate += 1,
                                RecruitmentDecisionType::KeepMonitoring => keep += 1,
                                RecruitmentDecisionType::Reject => reject += 1,
                            }
                        }
                    }
                }
            }
        }
        println!(
            "\n  recruitment meetings: {meetings} holding {agenda} decisions \
             (promote {promote}, board {board}, negotiate {negotiate}, \
             keep {keep}, reject {reject})"
        );
    }

    fn pct(part: usize, whole: usize) -> f64 {
        if whole == 0 {
            0.0
        } else {
            part as f64 / whole as f64 * 100.0
        }
    }
}

// ============================================================
// Loan ladder census
// ============================================================

/// Whether a country's own divisions give a parent club anywhere to send a
/// prospect.
///
/// [`crate::core::transfers::loan`]'s destination guard refuses any borrower
/// whose league sits below `division_floor × the parent's league`. The floor
/// is continuous in readiness, but it has a FLOOR of its own: at readiness
/// zero — a completely raw teenager, the player the development loan exists
/// for — it bottoms out at `RAW_LEAGUE_FLOOR × (1 - RAW_LEAGUE_ALLOWANCE)`.
///
/// So a country whose second tier sits below that fraction of its first has
/// no reachable rung: every domestic development loan out of the top flight
/// is refused on division before money or minutes are ever read, at every
/// readiness. That is invisible in the move totals — the loans simply never
/// happen — and it is a property of the league table alone, so it reads the
/// same in a stubbed world as in a played one.
struct LoanLadderCensus;

/// One country's divisions, top-flight first.
struct LadderRow {
    country: String,
    /// League reputations, descending.
    tiers: Vec<u16>,
}

impl LoanLadderCensus {
    /// `RAW_LEAGUE_FLOOR × (1 - RAW_LEAGUE_ALLOWANCE)` — the smallest share
    /// of the parent's league a loan destination may ever be, reached only
    /// by a completely raw player. Mirrors the guard's own constants; if
    /// they move, this moves with them.
    const MIN_FLOOR: f32 = 0.45 * (1.0 - 0.25);
    /// The floor a player already pressing for the parent's first team
    /// faces, for the second column of the table.
    const READY_FLOOR: f32 = 0.85;
    /// Countries listed individually.
    const TOP_ROWS: usize = 30;

    fn report(data: &SimulatorData) {
        let rows = Self::rows(data);
        let multi: Vec<&LadderRow> = rows.iter().filter(|r| r.tiers.len() >= 2).collect();
        if multi.is_empty() {
            return;
        }

        println!("\n== loan ladder census ==");
        println!(
            "  raw-player floor {:.3} of the parent league, ready-player floor {:.3}",
            Self::MIN_FLOOR,
            Self::READY_FLOOR
        );

        let stranded: Vec<&&LadderRow> = multi
            .iter()
            .filter(|r| Self::best_ratio(r) < Self::MIN_FLOOR)
            .collect();
        println!(
            "  countries with 2+ divisions: {}  |  NO domestic rung reachable at any \
             readiness: {} ({:.1}%)",
            multi.len(),
            stranded.len(),
            Self::pct(stranded.len(), multi.len())
        );

        println!(
            "\n  {:<28} {:>8} {:>8} {:>7} {:>8}",
            "country (2+ tiers)", "top", "tier 2", "ratio", "reachable"
        );
        let mut listed: Vec<&&LadderRow> = multi.iter().collect();
        listed.sort_by(|a, b| {
            Self::best_ratio(a)
                .partial_cmp(&Self::best_ratio(b))
                .unwrap_or(Ordering::Equal)
        });
        for row in listed.iter().take(Self::TOP_ROWS) {
            let ratio = Self::best_ratio(row);
            println!(
                "  {:<28} {:>8} {:>8} {:>7.3} {:>8}",
                row.country,
                row.tiers[0],
                row.tiers[1],
                ratio,
                if ratio >= Self::READY_FLOOR {
                    "any"
                } else if ratio >= Self::MIN_FLOOR {
                    "raw only"
                } else {
                    "none"
                },
            );
        }
    }

    /// Best ratio any lower division achieves against the top flight — the
    /// most generous rung the country offers.
    fn best_ratio(row: &LadderRow) -> f32 {
        let top = row.tiers[0] as f32;
        if top <= 0.0 {
            return 0.0;
        }
        row.tiers[1..]
            .iter()
            .map(|&t| t as f32 / top)
            .fold(0.0_f32, f32::max)
    }

    fn rows(data: &SimulatorData) -> Vec<LadderRow> {
        let mut rows = Vec::new();
        for continent in &data.continents {
            for country in &continent.countries {
                let mut tiers: Vec<u16> = country
                    .leagues
                    .leagues
                    .iter()
                    .filter(|l| !l.friendly && !l.is_cup && l.reputation > 0)
                    .map(|l| l.reputation)
                    .collect();
                if tiers.is_empty() {
                    continue;
                }
                tiers.sort_unstable_by(|a, b| b.cmp(a));
                tiers.dedup();
                rows.push(LadderRow {
                    country: country.name.clone(),
                    tiers,
                });
            }
        }
        rows
    }

    fn pct(part: usize, whole: usize) -> f64 {
        if whole == 0 {
            0.0
        } else {
            part as f64 / whole as f64 * 100.0
        }
    }
}

// ============================================================
// Pursuit census
// ============================================================

/// Who keeps attention on whom: every file a club holds on another club's
/// player, by the route that opened it, against how well the club's
/// standing fits him.
///
/// Attention is what the player page shows and what feeds every later
/// stage, and it leaks where moves do not: a route with no gate of its
/// own fills a small club's files with players who would never join it.
/// The proxy columns read the three standing facts the way the census
/// could measure them before the gate owned them — his level floor
/// against the club's division at a contract-wage refusal price, the
/// club's shirt ceiling against what he earns, and corridor affinity.
struct PursuitCensus;

/// A club's side of a row: where its first team plays and what it is.
struct PursuitStage {
    club_id: u32,
    name: String,
    country: String,
    country_id: u32,
    world_rep: u16,
    division: u16,
    benefactor: f32,
    rep_score: f32,
}

/// One club's attention on one player, however it got there.
struct PursuitRow {
    route: &'static str,
    /// Seller division minus buyer division.
    gap: i32,
    seller_division: u16,
    buyer_division: u16,
    buyer_country: String,
    below: f32,
    affinity: f32,
    picked: bool,
    first_team: bool,
    surplus: bool,
    available: bool,
    cross_border: bool,
    /// The most the club could pay him is under what he earns.
    cannot_match_wage: bool,
    /// ... and under half of it.
    cannot_pay_half: bool,
    /// A division he refuses outright, at a price the club cannot pay.
    refuses_level: bool,
    /// A file held without the department's reading of the move.
    unread: bool,
    /// A file held although its stored reading stops short of what that
    /// kind of file needs.
    unfit: bool,
    line: String,
}

#[derive(Default, Clone, Copy)]
struct PursuitCell {
    rows: usize,
    down_one: usize,
    down_two: usize,
    under_floor: usize,
    refused: usize,
    thin_market: usize,
    no_market: usize,
    regular_down_one: usize,
    cannot_match_wage: usize,
    cannot_pay_half: usize,
    refuses_level: usize,
    structural: usize,
    unread: usize,
    unfit: usize,
}

impl PursuitCell {
    fn add(&mut self, r: &PursuitRow) {
        self.rows += 1;
        if r.gap >= 2000 {
            self.down_one += 1;
            if r.picked && r.first_team && !r.available {
                self.regular_down_one += 1;
            }
        }
        if r.gap >= 4000 {
            self.down_two += 1;
        }
        if r.below > 0.0 {
            self.under_floor += 1;
        }
        if r.below >= 1.0 {
            self.refused += 1;
        }
        if r.cross_border && r.affinity < 0.15 {
            self.thin_market += 1;
        }
        if r.cross_border && r.affinity < 0.05 {
            self.no_market += 1;
        }
        if r.cannot_match_wage {
            self.cannot_match_wage += 1;
        }
        if r.cannot_pay_half {
            self.cannot_pay_half += 1;
        }
        if r.refuses_level {
            self.refuses_level += 1;
        }
        if r.refuses_level || r.cannot_pay_half || (r.cross_border && r.affinity < 0.05) {
            self.structural += 1;
        }
        if r.unread {
            self.unread += 1;
        }
        if r.unfit {
            self.unfit += 1;
        }
    }
}

impl PursuitCensus {
    /// Example rows printed per route and per slice; `OF_PURSUIT_EXAMPLES`.
    fn examples() -> usize {
        std::env::var("OF_PURSUIT_EXAMPLES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(5)
    }

    fn report(data: &SimulatorData, day: u32) {
        let rows = Self::rows(data);
        let examples = Self::examples();
        println!(
            "\n== pursuit census (day {day}, {}) — {} attention rows ==",
            data.date.date(),
            rows.len()
        );
        println!(
            "  proxies: <floor / refused = his level floor against the club's division; \
             lvl-unpaid = refused at a contract-wage price the club's shirt ceiling misses; \
             wage<his / wage<half = shirt ceiling against his wage; aff<.05 = corridor; \
             ANY = lvl-unpaid | wage<half | aff<.05. Stored readings: unread = a file with no \
             reading; unfit = a file whose reading stops short of what it needs (0 the day \
             after a review, by construction)"
        );

        let mut by_route: BTreeMap<String, PursuitCell> = BTreeMap::new();
        for r in &rows {
            by_route.entry(r.route.to_string()).or_default().add(r);
        }
        Self::print_table("every row, by route", &by_route);

        let mut top: BTreeMap<String, PursuitCell> = BTreeMap::new();
        let mut top_by_buyer: BTreeMap<String, PursuitCell> = BTreeMap::new();
        for r in rows
            .iter()
            .filter(|r| r.seller_division >= 7500 && r.first_team)
        {
            top.entry(r.route.to_string()).or_default().add(r);
            top_by_buyer
                .entry(Self::band(r.buyer_division).to_string())
                .or_default()
                .add(r);
        }
        Self::print_table("first-team players in divisions 7500+, by route", &top);
        Self::print_table(
            "first-team players in divisions 7500+, by the buyer's division",
            &top_by_buyer,
        );

        let mut mid: BTreeMap<String, PursuitCell> = BTreeMap::new();
        for r in rows
            .iter()
            .filter(|r| (6000..7500).contains(&r.seller_division) && r.first_team)
        {
            mid.entry(Self::band(r.buyer_division).to_string())
                .or_default()
                .add(r);
        }
        Self::print_table(
            "first-team players in divisions 6000-7499, by the buyer's division",
            &mid,
        );

        let mut regulars: BTreeMap<String, PursuitCell> = BTreeMap::new();
        for r in rows
            .iter()
            .filter(|r| r.picked && r.first_team && !r.available && !r.surplus && r.gap >= 2000)
        {
            regulars.entry(r.route.to_string()).or_default().add(r);
        }
        Self::print_table(
            "picked, unlisted first-team regulars pursued from a division 2000+ below, by route",
            &regulars,
        );

        let mut routes: Vec<&str> = by_route.keys().map(|k| k.as_str()).collect();
        routes.sort();
        for route in routes {
            let mut worst: Vec<&PursuitRow> = rows
                .iter()
                .filter(|r| r.route == route && r.first_team && r.seller_division >= 7000)
                .collect();
            worst.sort_by_key(|row| Reverse(row.gap));
            println!("\n  -- {route}: widest gaps on first-team players in divisions 7000+");
            for r in worst.iter().take(examples) {
                println!("     {} | {}", r.gap, r.line);
            }
        }

        for route in by_route.keys() {
            let held: Vec<&PursuitRow> = rows
                .iter()
                .filter(|r| r.route == route.as_str() && (r.unfit || r.unread))
                .collect();
            if held.is_empty() {
                continue;
            }
            println!(
                "\n  -- {route}: files held against their reading ({} rows)",
                held.len()
            );
            for r in held.iter().take(examples) {
                println!("     {}", r.line);
            }
        }

        for code in ["ir", "am"] {
            let mut slice: Vec<&PursuitRow> = rows
                .iter()
                .filter(|r| r.buyer_country == code && r.seller_division >= 7000)
                .collect();
            slice.sort_by_key(|row| Reverse(row.gap));
            let mut per_route: BTreeMap<&str, usize> = BTreeMap::new();
            for r in &slice {
                *per_route.entry(r.route).or_default() += 1;
            }
            println!(
                "\n  -- buyers from '{code}' on players in divisions 7000+: {} rows {:?}",
                slice.len(),
                per_route
            );
            for r in slice.iter().take(examples) {
                println!("     {} [{}] {}", r.gap, r.route, r.line);
            }
        }

        Self::print_moves(data);
    }

    fn stage(data: &SimulatorData, club: &Club) -> PursuitStage {
        let main = club
            .teams
            .teams
            .iter()
            .find(|t| matches!(t.team_type, TeamType::Main));
        let country = data.country_by_club(club.id);
        PursuitStage {
            club_id: club.id,
            name: club.name.clone(),
            country: country.map(|c| c.code.clone()).unwrap_or_default(),
            country_id: country.map(|c| c.id).unwrap_or(0),
            world_rep: main.map(|t| t.reputation.world).unwrap_or(0),
            division: main
                .and_then(|t| t.league_id)
                .and_then(|id| data.league(id))
                .map(|l| l.reputation)
                .unwrap_or(0),
            benefactor: club.board.ownership.benefactor,
            rep_score: main.map(|t| t.reputation.overall_score()).unwrap_or(0.0),
        }
    }

    fn row(
        data: &SimulatorData,
        buyer_club: &Club,
        buyer: &PursuitStage,
        route: &'static str,
        needs: Option<PursuitAction>,
        player_id: u32,
    ) -> Option<PursuitRow> {
        let now = data.date.date();
        let reading = buyer_club.transfer_plan.file_reading(player_id);
        let in_talks = data.country_by_club(buyer.club_id).is_some_and(|c| {
            c.transfer_market
                .has_active_negotiation_for(player_id, buyer.club_id)
        });
        let (p, team) = data.player_with_team(player_id)?;
        if team.club_id == buyer.club_id {
            return None;
        }
        let seller_club = data.club(team.club_id)?;
        let seller = Self::stage(data, seller_club);
        if seller.division == 0 || buyer.division == 0 {
            return None;
        }
        let team_league = team
            .league_id
            .and_then(|id| data.league(id))
            .map(|l| l.reputation)
            .unwrap_or(0);
        let below = p.level_floor(now, team_league).below(buyer.division as f32);
        let affinity = MarketAffinity::affinity(
            &data.market_map,
            MarketAffinityInputs {
                buyer_country_id: buyer.country_id,
                nationality_country_id: p.country_id,
                current_country_id: seller.country_id,
                kind: GeographyMoveKind::Talent,
                benefactor: buyer.benefactor,
            },
        );
        let salary = p.contract.as_ref().map(|c| c.salary).unwrap_or(0);
        let available = p.statuses.has(PlayerStatusType::Lst)
            || p.statuses.has(PlayerStatusType::Loa)
            || p.statuses.has(PlayerStatusType::Req);
        let first_team = matches!(team.team_type, TeamType::Main);
        let age = p.age(now);
        let level_wage =
            BuyerLevelWage::evaluate(p, age, buyer.rep_score, buyer.division, None) as f64;
        let ceiling = WagePower::for_player(buyer_club, level_wage, BriefTier::A, 0.0).ceiling;
        let months = p
            .contract
            .as_ref()
            .map(|c| ((c.expiration - now).num_days().max(0) / 30) as i16)
            .unwrap_or(0);
        let refusal_price = PlayerOfferAppraisal::refusal_price(
            &PlayerStance::on_contract(age, months, salary),
            &AppraisalConfig::default(),
        );
        let squad_status = p.contract.as_ref().map(|c| c.squad_status.clone());
        Some(PursuitRow {
            route,
            gap: seller.division as i32 - buyer.division as i32,
            seller_division: seller.division,
            buyer_division: buyer.division,
            buyer_country: buyer.country.clone(),
            below,
            affinity,
            picked: p.is_picked(now),
            first_team,
            surplus: matches!(
                squad_status,
                Some(PlayerSquadStatus::MainBackupPlayer) | Some(PlayerSquadStatus::NotNeeded)
            ),
            available,
            cross_border: seller.country_id != buyer.country_id,
            cannot_match_wage: ceiling < salary as f64,
            cannot_pay_half: ceiling < 0.5 * salary as f64,
            refuses_level: below >= 1.0 && ceiling < refusal_price,
            unread: needs.is_some() && reading.is_none(),
            unfit: !in_talks
                && needs.is_some_and(|action| reading.is_some_and(|r| !r.allows(action))),
            line: format!(
                "{} #{} age {} {:?} ({} {} div {}{}) <- {} {} div {} wrep {} | below {:.2} \
                 affinity {:.2} picked {} avail {} wage {} ceiling {:.0} | read {:?}",
                p.full_name,
                p.id,
                age,
                squad_status.unwrap_or(PlayerSquadStatus::NotYetSet),
                seller.name,
                seller.country,
                seller.division,
                if first_team { "" } else { " youth/reserve" },
                buyer.name,
                buyer.country,
                buyer.division,
                buyer.world_rep,
                below,
                affinity,
                p.is_picked(now),
                available,
                salary,
                ceiling,
                reading.map(|r| (r.stage, r.stopped_by, r.read_on)),
            ),
        })
    }

    fn rows(data: &SimulatorData) -> Vec<PursuitRow> {
        let mut rows = Vec::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for club in &country.clubs {
                    let buyer = Self::stage(data, club);
                    let plan = &club.transfer_plan;
                    for m in &plan.scout_monitoring {
                        if matches!(m.status, ScoutMonitoringStatus::Rejected) {
                            continue;
                        }
                        let route = match m.source {
                            ScoutMonitoringSource::TransferRequest => "monitor:request-scan",
                            ScoutMonitoringSource::StaffRecommendation => "monitor:watch+staff",
                            ScoutMonitoringSource::MatchStandout => "monitor:match",
                            ScoutMonitoringSource::ShadowReport => "monitor:shadow",
                            ScoutMonitoringSource::KnownPlayerRefresh => "monitor:known",
                            _ => "monitor:other",
                        };
                        rows.extend(Self::row(
                            data,
                            club,
                            &buyer,
                            route,
                            m.is_active_interest().then_some(PursuitAction::KeepFile),
                            m.player_id,
                        ));
                    }
                    for w in &plan.watchlist {
                        rows.extend(Self::row(
                            data,
                            club,
                            &buyer,
                            "watchlist",
                            Some(PursuitAction::KeepFile),
                            w.player_id,
                        ));
                    }
                    for s in &plan.shortlists {
                        for c in &s.candidates {
                            if matches!(
                                c.status,
                                ShortlistCandidateStatus::Available
                                    | ShortlistCandidateStatus::CurrentlyPursuing
                            ) {
                                rows.extend(Self::row(
                                    data,
                                    club,
                                    &buyer,
                                    "shortlist",
                                    Some(PursuitAction::Shortlist),
                                    c.player_id,
                                ));
                            }
                        }
                    }
                    for r in &plan.staff_recommendations {
                        rows.extend(Self::row(
                            data,
                            club,
                            &buyer,
                            "staff-recommendation",
                            Some(PursuitAction::KeepFile),
                            r.player_id,
                        ));
                    }
                    for s in &plan.shadow_reports {
                        rows.extend(Self::row(
                            data,
                            club,
                            &buyer,
                            "shadow-report",
                            None,
                            s.report.player_id,
                        ));
                    }
                    for n in country.transfer_market.negotiations.values() {
                        if n.buying_club_id != club.id
                            || !matches!(
                                n.status,
                                NegotiationStatus::Pending | NegotiationStatus::Countered
                            )
                        {
                            continue;
                        }
                        let route = if n.is_loan {
                            "negotiation:loan"
                        } else {
                            "negotiation:permanent"
                        };
                        rows.extend(Self::row(data, club, &buyer, route, None, n.player_id));
                    }
                }
            }
        }
        rows
    }

    fn pct(n: usize, of: usize) -> String {
        if of == 0 {
            "-".into()
        } else {
            format!("{:.0}%", 100.0 * n as f64 / of as f64)
        }
    }

    fn print_table(title: &str, cells: &BTreeMap<String, PursuitCell>) {
        println!("\n  == {title}");
        println!(
            "  {:<26} {:>7} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10}",
            "route",
            "rows",
            "gap>=2k",
            "gap>=4k",
            "<floor",
            "refused",
            "aff<.15",
            "aff<.05",
            "reg-down",
            "wage<his",
            "wage<half",
            "lvl-unpaid",
            "ANY",
            "unread",
            "unfit"
        );
        for (k, c) in cells {
            let counts = [
                c.down_one,
                c.down_two,
                c.under_floor,
                c.refused,
                c.thin_market,
                c.no_market,
                c.regular_down_one,
                c.cannot_match_wage,
                c.cannot_pay_half,
                c.refuses_level,
                c.structural,
                c.unread,
                c.unfit,
            ];
            let mut line = format!("  {:<26} {:>7}", k, c.rows);
            for n in counts {
                let _ = write!(line, " {:>6}{:>4}", n, Self::pct(n, c.rows));
            }
            println!("{line}");
        }
    }

    fn band(division: u16) -> &'static str {
        match division {
            0..=2999 => "a <3000",
            3000..=4499 => "b 3000-4499",
            4500..=5999 => "c 4500-5999",
            6000..=7499 => "d 6000-7499",
            _ => "e 7500+",
        }
    }

    /// Completed moves between two clubs by division gap: the check that
    /// the leak is attention, and the moves themselves stay sane.
    fn print_moves(data: &SimulatorData) {
        let division = |club_id: u32| -> Option<u16> {
            let club = data.club(club_id)?;
            let main = club
                .teams
                .teams
                .iter()
                .find(|t| matches!(t.team_type, TeamType::Main))?;
            main.league_id
                .and_then(|l| data.league(l))
                .map(|l| l.reputation)
        };
        let mut cells: BTreeMap<&str, [usize; 5]> = BTreeMap::new();
        let mut worst: Vec<(i32, String)> = Vec::new();
        for continent in &data.continents {
            for country in &continent.countries {
                for t in &country.transfer_market.transfer_history {
                    let (Some(from), Some(to)) = (division(t.from_club_id), division(t.to_club_id))
                    else {
                        continue;
                    };
                    let kind = match t.transfer_type {
                        TransferType::Permanent => "permanent",
                        TransferType::Loan(_) => "loan",
                        TransferType::Free => "free",
                    };
                    let gap = from as i32 - to as i32;
                    let slot = match gap {
                        g if g >= 4000 => 4,
                        g if g >= 2000 => 3,
                        g if g > 0 => 2,
                        0 => 1,
                        _ => 0,
                    };
                    cells.entry(kind).or_default()[slot] += 1;
                    if gap >= 3000 && from >= 7000 {
                        worst.push((
                            gap,
                            format!(
                                "{kind} {} {} (div {from}) -> {} (div {to}) fee {:.0} {}",
                                t.player_name,
                                t.from_team_name,
                                t.to_team_name,
                                t.fee.amount,
                                t.transfer_date
                            ),
                        ));
                    }
                }
            }
        }
        println!("\n  == completed moves between two clubs, by division gap (seller minus buyer)");
        println!("  kind         up   level  down<2k  down2-4k  down4k+");
        for (k, c) in &cells {
            println!(
                "  {:<10} {:>5} {:>6} {:>8} {:>9} {:>8}",
                k, c[0], c[1], c[2], c[3], c[4]
            );
        }
        worst.sort_by_key(|row| Reverse(row.0));
        println!("  widest drops out of divisions 7000+:");
        for (_, line) in worst.iter().take(Self::examples()) {
            println!("    {line}");
        }
    }
}
