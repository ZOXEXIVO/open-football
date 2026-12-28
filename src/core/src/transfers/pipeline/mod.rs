//! The passes that run each tick, and the plan they write into.
//!
//! [`ClubTransferPlan`] is the club's own transfer file — its requests,
//! shortlists, watchlist, sell list, scouting reports and monitoring rows.
//! Everything else here is a pass over it: [`shortlist`] turns the brief
//! into names, [`approach`] opens negotiations, [`advice`] is what the
//! staff put forward, [`circulation`] records who is being looked at, and
//! [`trace`] is the diagnostic stream.
//!
//! The domain each pass reasons with lives in its own folder — see
//! [`crate::transfers`].

pub mod advice;
pub mod approach;
pub(super) mod circulation;
pub mod shortlist;
#[cfg(test)]
mod tests;
pub mod trace;
mod vacancy;

use crate::club::board::mandate::MandateIncumbent;
use crate::club::player::contract::PlayerSquadStatus;
#[cfg(test)]
use crate::club::player::statistics::RecruitmentExperience;
use crate::club::player::statistics::RecruitmentObservation;
use crate::club::staff::perception::{FootballObserver, RoleAssessment, RoleReading};
use crate::club::tick::DepartedPlayer;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::{
    MoveTerms, PursuitAction, TransferMoveAssessment, TransferMovePlausibility, TransferMoveStage,
    TransferPlausibilityReason,
};
use crate::transfers::loan::interest::LoanApproachMemory;
use crate::transfers::loan::{LoanEnquiry, LoanRefusal, PlacementRequest, PlacementSearch};
use crate::transfers::scouting::brief::LoanLead;
use crate::transfers::scouting::brief::{FollowUp, ScoutingJob};
use crate::transfers::scouting::config::ScoutingConfig;
use crate::transfers::scouting::recruitment::{
    RecruitmentMeeting, ScoutMonitoringSource, ScoutMonitoringStatus, ScoutPlayerMonitoring,
};
use crate::transfers::scouting::rumours::ScoutTip;
use crate::transfers::scouting::visit::LoanVisit;
use crate::transfers::scouting::watch::youth::YouthLead;
use crate::transfers::squad::ledger::SellListEntry;
use crate::transfers::squad::plan::{BriefSlot, BriefTier, RecruitmentBrief};
use crate::transfers::squad::promotion::PromotionReview;
use crate::transfers::squad::sale::PublicSale;
use crate::transfers::view::world::WorldPool;
use crate::transfers::{MarketMap, ScoutingRegion};
use crate::{
    Player, PlayerFieldPositionGroup, PlayerPositionType, PlayerPreferredFoot, ReputationLevel,
};
use chrono::NaiveDate;
use rustc_hash::{FxHashMap, FxHashSet};

pub use self::advice::StaffRecommendations;
use self::advice::report::AdviceReport;
pub use self::circulation::MarketCirculation;
pub use self::processor::{PlayerSummary, SellerPlausibilityContext};
pub use self::trace::TransferTrace;
pub use self::vacancy::{ShirtHolder, Vacancy, VacancyBrief, VacancyOutcome, VacancyReading};
use chrono::Duration;
use std::cmp::Ordering;

pub(super) mod processor {
    use super::{RoleAssessment, TacticalDuty};
    use crate::PathwayStage;
    use crate::PlayerPreferredFoot;
    use crate::club::board::mandate::ProspectDestination;
    use crate::club::player::happiness::CompletedLoanSpell;
    use crate::club::player::language::LanguageProfile;
    use crate::club::player::mind::{AnchorView, CareerPlanView};
    use crate::club::player::statistics::{RecruitmentExperience, YouthCampaign};
    use crate::club::player::transfer::LevelFloor;
    use crate::club::staff::coach::projection::LoanAccess;
    use crate::club::staff::perception::ability::PublicRoles;
    use crate::club::team::squad::SquadAssetClass;
    use crate::transfers::ScoutingRegion;
    use crate::transfers::gate::options::PlayerOptions;
    use crate::transfers::loan::guard::ParentLoanView;
    use crate::transfers::loan::{LoanSupport, PlacementRequest};
    use crate::transfers::squad::standing::CareerRecordSnapshot;
    use crate::transfers::view::player::LoanMarket;
    use crate::{
        PlayerFieldPositionGroup, PlayerPositionType, PlayerSquadStatus, PositionCoverage,
        RoleLevels,
    };
    use rustc_hash::FxHashMap;
    use std::sync::Arc;

    /// Info about a player in the squad for formation-based analysis.
    /// `estimated_potential` is the **head coach's belief** about the
    /// player's ceiling — never the biological PA. Built by
    /// `PotentialEstimator` from visible signals (skill level, age,
    /// mentals, training trend) plus the coach's judging skills, so two
    /// players with identical observable attributes look identical to
    /// the same coach regardless of their hidden PA.
    pub(crate) struct SquadPlayerInfo {
        pub player_id: u32,
        pub primary_position: PlayerPositionType,
        pub current_ability: u8,
        pub observed_ability: u8,
        pub estimated_potential: u8,
        pub potential_confidence: f32,
        pub age: u8,
        pub position_levels: FxHashMap<PlayerPositionType, u8>,
        /// League appearances this season only. Retained for the existing
        /// (calibration-sensitive) loan-out branches that read it.
        pub appearances: u16,
        /// OFFICIAL appearances this season — league + every cup
        /// (domestic + continental), friendlies excluded. The main
        /// "is he actually playing senior football" signal for the
        /// stalled-prospect / blocked-asset pathway detection.
        pub official_appearances: u16,
        pub is_injured: bool,
        pub recovery_days: u16,
        #[allow(dead_code)]
        pub injury_days: u16,
        /// Central squad-asset classification, computed once in
        /// `evaluate_single_club` against the full `Player` + club context.
        /// The loan-out / surplus sweeps read this instead of re-deriving
        /// "is he surplus?" so a key / first-team / inferred-core player is
        /// never loaned or listed automatically. See
        /// [`crate::club::team::squad::SquadAssetProtection`].
        pub asset_class: SquadAssetClass,
        /// Whole months left on the player's contract (`None` = no contract).
        /// Lets need-sizing treat an expiring starter as a replacement need
        /// instead of counting him as settled depth right up to his exit.
        pub contract_months_remaining: Option<i32>,
    }

    /// Seller-side context the staged plausibility model needs to assess a
    /// move *without* re-resolving the selling club from the buyer's country.
    /// Carried on every [`PlayerSummary`] (built once when the world player
    /// pool is assembled) so a buyer in a different country can run the same
    /// staged model against a foreign target as it does against a domestic
    /// one. Without it, cross-country candidates used to fall through every
    /// reputation/importance gate because the seller club lookup failed and
    /// the assessment returned "unknown" — read by the pipeline as "allowed".
    #[derive(Debug, Clone)]
    pub struct SellerPlausibilityContext {
        /// Selling club main-team reputation, 0.0..1.0 (`overall_score`).
        pub club_reputation_score: f32,
        /// Selling club's league reputation, 0..10000.
        pub league_reputation: u16,
        /// Selling club's league id — lets a same-country buyer detect a
        /// same-division move. `None` when the club has no registered league.
        pub league_id: Option<u32>,
        /// 0-indexed rank of the player within his position group on the
        /// seller's main team (0 = first choice). Already mapped off
        /// `u8::MAX`: a player not on the main team reads as 1 (a deputy),
        /// matching the legacy single-country builder.
        pub position_group_rank: u8,
        /// Declared squad status from the player's contract (drives the
        /// importance model). `NotYetSet` when there is no contract.
        pub squad_status: PlayerSquadStatus,
        /// Player has formally requested a transfer (`Req`).
        pub is_transfer_requested: bool,
        /// Player is flagged unhappy (`Unh`).
        pub is_unhappy: bool,
        /// Selling club is running a negative balance — a soft distress
        /// availability signal.
        pub in_debt: bool,
        /// Days the player has carried a market-availability status
        /// (`Lst`/`Req`/`Unh`/`Loa`) in the current sit; 0 when he is not
        /// on the market. Drives the market-exposure staleness curve.
        pub days_on_market: i16,
        /// Continuous 0..1 market resignation of a listed / requested /
        /// benched player ([`crate::club::player::transfer::MarketResignation`]).
        /// Snapshotted at pool-build time so foreign buyers read the same
        /// curve a domestic live lookup would.
        pub market_resignation: f32,
        /// Official matches the selling club's busiest player has featured
        /// in this season — the club's match count as
        /// [`crate::club::team::squad::SquadEvidenceContext`] measures it.
        /// Lets the importance model tell "hasn't played yet because it is
        /// August" apart from "a full season has gone by and the coach
        /// still doesn't pick him".
        pub club_matches_played: u16,
        /// How strongly this player is drawn toward a bigger competition,
        /// 0..1 — the stored
        /// [`crate::club::player::transfer::BigStagePull`] score.
        ///
        /// Most of the pull never becomes a request: it is the quiet
        /// willingness of a good player in a decent league to listen when a
        /// better one calls, and the corresponding reluctance to sign for a
        /// sideways move while he still believes the bigger stage is
        /// coming. Carrying it here is what lets the personal-terms model
        /// tell those two approaches apart instead of treating every bidder
        /// as interchangeable.
        pub big_stage_inclination: f32,
        /// The selling club's own asset ledger would answer a call about
        /// him — see [`asset_ledger::AssetLedger`]. Snapshotted at
        /// pool-build time so a foreign buyer reads the same quiet
        /// availability a domestic one does. Never a public status.
        pub is_marketed: bool,
    }

    impl PlayerSummary {
        pub fn role(&self, position: PlayerPositionType, duty: TacticalDuty) -> RoleAssessment {
            self.public_roles
                .as_ref()
                .and_then(|roles| roles.iter().find(|(g, _)| *g == position.position_group()))
                .map(|(_, readings)| readings[duty.index()])
                .unwrap_or_default()
        }
    }

    #[allow(dead_code)]
    #[derive(Clone)]
    pub struct PlayerSummary {
        pub(crate) loan_access: LoanAccess,
        pub options: PlayerOptions,
        pub listed_loan_fee: Option<f64>,
        pub placement_contacts: Option<Arc<[Option<ProspectDestination>; 3]>>,
        pub loan: Option<Arc<LoanMarket>>,
        pub experience: RecruitmentExperience,
        pub youth: Option<Arc<YouthCampaign>>,
        pub(crate) placement: Option<PlacementRequest>,
        pub completed_loans: Vec<CompletedLoanSpell>,
        pub player_id: u32,
        pub club_id: u32,
        pub country_id: u32,
        pub continent_id: u32,
        pub country_code: String,
        pub player_name: String,
        pub club_name: String,
        pub position: PlayerPositionType,
        pub position_group: PlayerFieldPositionGroup,
        pub preferred_foot: PlayerPreferredFoot,
        /// Every role this player can actually fill, not just the group his
        /// one primary label falls in. Recruitment searches on this: a
        /// player's stored position order is an arbitrary pick among equally
        /// competent roles, so asking the label alone who could lead a line
        /// hid every wide forward who plays centre-forward from the market.
        pub coverage: PositionCoverage,
        pub role_levels: RoleLevels,
        pub age: u8,
        pub estimated_value: f64,
        pub is_listed: bool,
        pub is_loan_listed: bool,
        pub public_roles: Option<PublicRoles>,
        /// Demonstrated playing level on the public record. Zero denotes an unassessed player.
        pub skill_ability: u8,
        /// Projected level from the player's dated performances.
        pub observed_ceiling: u8,
        pub recent_growth: f32,
        pub planned_share: Option<f32>,
        pub average_rating: f32,
        pub goals: u16,
        pub assists: u16,
        pub appearances: u16,
        pub negotiating_ambition: f32,
        pub current_reputation: i16,
        pub home_reputation: i16,
        pub world_reputation: i16,
        pub country_reputation: u16,
        /// World reputation of the player's current club (main team). Used
        /// by scouting to skip targets whose club tier dwarfs the buyer's
        /// — a second-tier club shouldn't be filing reports on a top-flight
        /// starter they could never realistically sign.
        pub club_world_reputation: i16,
        /// Best current ability at the player's position group on his
        /// club's main roster. Rawness anchor for the loan reputation-
        /// drop gate: a player far below his own club's best at the
        /// position is a raw development case who tolerates a much
        /// bigger step down on loan.
        pub club_best_in_group: u8,
        /// True if the player is currently injured.
        pub is_injured: bool,
        /// Months left on contract; 0 if no contract (free agent).
        pub contract_months_remaining: i16,
        pub salary: u32,
        /// Seller-side context for the staged plausibility model. Carried on
        /// the summary so cross-country buyers can assess a foreign target
        /// with the same rigour as a domestic one.
        pub seller_ctx: SellerPlausibilityContext,
        /// Home scouting region, precomputed once at pool-build time. The
        /// cross-country loan/scout filters used to re-derive this (a
        /// country-code string match) for every foreign player on every
        /// scanning country's pass.
        ///
        /// **This is his CLUB's region, not his own** — every geographic
        /// field above (`country_id`, `continent_id`, `country_code`,
        /// `region`) is stamped from where he plays. The nationality
        /// fields below are where he is FROM, and the difference is the
        /// entire loan-home pathway: a Brazilian at Arsenal reads as a
        /// Western European here and as a South American there.
        pub region: ScoutingRegion,
        /// Country of his passport.
        pub nationality_country_id: u32,
        /// Continent of his passport. `None` when his nationality has never
        /// been seeded — never a `0` sentinel, because continent 0 is
        /// Africa.
        pub nationality_continent_id: Option<u32>,
        /// Footballing region of his passport, from
        /// [`crate::Player::home_region`]. `None` when his nationality has
        /// never been seeded.
        ///
        /// It does NOT fall back to the club's region. That read — "he is
        /// from here" — paid a home-region pull to every borrower in the
        /// league he already plays in, for a man whose home nobody knows.
        /// Unknown fails closed: no home, no pull.
        pub nationality_region: Option<ScoutingRegion>,
        /// Rolling share of recent competitive matches he has started,
        /// 0..1. The one number that says whether a foreign signing has
        /// settled into the side or is watching it.
        pub starter_share: f32,
        /// How long he has actually been this club's player, in days —
        /// `StuckCareerScan::club_tenure_days`, never bare
        /// `days_since_transfer` (a loan return re-stamps that, memory
        /// `loan_pipeline`).
        pub tenure_days: u16,
        /// How badly he wants to go home, 0..1 — the mind's `GoHome`
        /// pressure, a recent `WantsReturnHome` mood, or raw cultural
        /// isolation, whichever is loudest.
        pub return_home_desire: f32,
        /// Personality on the raw 1–20 attribute scale, so a stance built
        /// from a summary can carry the same three drives the live builder
        /// reads off the mind.
        ///
        /// Without them a cross-border stance guessed: ambition came off
        /// `determination`, loyalty and adaptability sat at the neutral
        /// 0.5, and a loyalty-18 boyhood-club Brazilian read as a 0.125
        /// attachment abroad against 0.35+ at home — the appraisal
        /// disagreeing with itself about the same man across a border.
        pub ambition: u8,
        pub loyalty: u8,
        pub adaptability: u8,
        /// The mind's own restlessness and settledness, 0..1 — the MAX of
        /// `GoOutOnLoan` / `LeaveThisClub` / `PlayFirstTeamFootball`, and
        /// the stronger of `StayAtThisClub` / `BecomeAClubLegend`. Same
        /// two reads `PlayerStance::with_mind` performs live, computed
        /// once when the pool is built.
        pub leave_pressure: f32,
        pub stay_pressure: f32,
        /// What his club makes of lending him out at all, and whether a loan
        /// of him would be a DEVELOPMENT one — below his club's own level,
        /// not merely young — the arc he is living out, and what it would
        /// keep paying of his wage. Staged here because a borrowing country
        /// cannot reach into his club's squad to read any of them — the
        /// same reason `leave_pressure` travels. The parent's view is staged
        /// on the world pool while a window is open somewhere: the foreign
        /// loan scan is its one reader.
        pub parent_loan: Option<ParentLoanView>,
        /// What he looks like from outside, 1..200 — the one scale a
        /// [`LevelBand`](crate::transfers::squad::LevelBand), a readiness
        /// and a clearly-better count are all measured on. `skill_ability`
        /// is a positional skill total and is not comparable with it.
        pub observable_level: u8,
        /// Where his club's own pathway has him. Travels because a
        /// borrowing country cannot reach into his club to read it.
        pub pathway_stage: PathwayStage,
        pub career_plan: CareerPlanView,
        /// What his career has left him with. Travels because a borrowing
        /// country cannot reach his mind any more than his club's depth chart.
        pub anchors: AnchorView,
        /// All his standing request asks for is a bigger stage.
        pub asks_for_a_bigger_stage: bool,
        pub parent_subsidy: f32,
        pub loan_support: LoanSupport,
        pub registration: u32,
        /// His parent has posted him to the world as a man who would go
        /// home. Set only for LOAN candidates (see
        /// `LoanPipeline::broadcast_listed_loans`) so this never
        /// becomes a permanent-transfer discovery channel that bypasses
        /// the springboard reach model.
        pub home_return_wanted: bool,
        /// Compact snapshot of the languages the player speaks (native +
        /// learned abroad). Recruitment reads it against the buying
        /// country's language mask so clubs lean toward candidates who
        /// can communicate in the dressing room.
        pub language_profile: LanguageProfile,
        /// International appearances. The single most visible piece of
        /// evidence a scout abroad has that a player has been measured
        /// against opponents from better leagues — and one the market
        /// summary simply did not carry, so the standing read had no way
        /// to tell a fifty-cap international apart from an uncapped
        /// squad man with the same club form.
        pub international_apps: u16,
        /// Completed-season career record, read off the canonical ledger
        /// when the pool is built. A club in another country cannot walk
        /// a foreign player's history, so the one durable answer to "has
        /// he done this before, or is this one season?" has to travel on
        /// the summary. See [`CareerRecordSnapshot`].
        pub career_record: CareerRecordSnapshot,
        /// The lowest division he will play in, as a borrowing country can
        /// read it. Read when the summary is built: no club asking changes it.
        pub level_floor: LevelFloor,
        /// The wage he would ask to move, by his own appraisal of a move that
        /// changes nothing else about his football. What pushes him to leave
        /// lowers it; what holds him where he is raises it.
        pub asking_wage: f64,
        /// The wage at which money alone carries him a full refusal span
        /// under his floor.
        pub refusal_price: f64,
    }
}

// ============================================================
// Transfer Need Priority & Reason
// ============================================================

#[derive(Debug, Clone, PartialEq)]
pub enum TransferNeedPriority {
    Critical,
    Important,
    Optional,
}

impl TransferNeedPriority {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            TransferNeedPriority::Critical => "request_priority_critical",
            TransferNeedPriority::Important => "request_priority_important",
            TransferNeedPriority::Optional => "request_priority_optional",
        }
    }

    pub fn dashboard_sort_bucket(&self) -> u8 {
        match self {
            TransferNeedPriority::Critical => 0,
            TransferNeedPriority::Important => 1,
            TransferNeedPriority::Optional => 2,
        }
    }
}

/// Why the coach is requesting this position - derived from tactical analysis.
#[derive(Debug, Clone, PartialEq)]
pub enum TransferNeedReason {
    /// Formation requires this position and we have no one (e.g. 4-2-3-1 needs AMC, we have none)
    FormationGap,
    /// We have a player here but they're not good enough for our level
    QualityUpgrade,
    /// Only one player for a critical position - need backup
    DepthCover,
    /// Key player is aging, need successor within 1-2 seasons
    SuccessionPlanning,
    /// Young prospect with high potential to develop
    DevelopmentSigning,
    /// Staff (scout/DoF) proactively recommended this player
    StaffRecommendation,
    /// Small club needs a loan player to fill first-team spot they can't afford to buy for
    LoanToFillSquad,
    /// Need experienced player on loan to lead dressing room / mentor youth
    ExperiencedHead,
    /// Squad too small to compete — need bodies regardless of position specifics
    SquadPadding,
    /// Cheap short-term reinforcement (free agent, loan, minimal fee)
    CheapReinforcement,
    /// Loan-in to cover for long-term injury in the squad
    InjuryCoverLoan,
    /// Player available on loan who is clearly better than current options
    OpportunisticLoanUpgrade,
    /// The squad has no hole here — the club simply wants to own a better
    /// player, and has the money to.
    ///
    /// Every other buying motive in this list is a form of *patching*:
    /// something is missing, thin, ageing or about to be. Real elite clubs
    /// also buy to raise the ceiling and to own assets, and the model had
    /// no way to say so — `QualityUpgrade` fires only when the WEAKEST
    /// formation slot is below the tier baseline, which for a squad whose
    /// starters are all above it is never. That is why a club sitting on
    /// two billion in cash could watch one of the best midfielders in the
    /// world play seven seasons at a mid-table foreign club and never make
    /// a call: it had nothing to patch, so it raised no request, so no
    /// scout was assigned, so no shortlist existed, so no bid was made.
    SquadInvestment,
    /// A player the club was picking has left, and the shirt needs a man
    /// like him: the reference is the one who went, not the division's
    /// standard and not whoever is left.
    Replacement,
}

impl TransferNeedReason {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            TransferNeedReason::FormationGap => "request_reason_formation_gap",
            TransferNeedReason::QualityUpgrade => "request_reason_quality_upgrade",
            TransferNeedReason::DepthCover => "request_reason_depth_cover",
            TransferNeedReason::SuccessionPlanning => "request_reason_succession_planning",
            TransferNeedReason::DevelopmentSigning => "request_reason_development_signing",
            TransferNeedReason::StaffRecommendation => "request_reason_staff_recommendation",
            TransferNeedReason::LoanToFillSquad => "request_reason_loan_to_fill_squad",
            TransferNeedReason::ExperiencedHead => "request_reason_experienced_head",
            TransferNeedReason::SquadPadding => "request_reason_squad_padding",
            TransferNeedReason::CheapReinforcement => "request_reason_cheap_reinforcement",
            TransferNeedReason::InjuryCoverLoan => "request_reason_injury_cover_loan",
            TransferNeedReason::OpportunisticLoanUpgrade => {
                "request_reason_opportunistic_loan_upgrade"
            }
            TransferNeedReason::SquadInvestment => "request_reason_squad_investment",
            TransferNeedReason::Replacement => "request_reason_replacement",
        }
    }

    /// i18n key for the full sentence a completed transfer shows as its
    /// motive. [`Self::as_i18n_key`] is the short badge the request and
    /// scouting tables use; a history row has the room to say why.
    pub fn as_signing_reason_key(&self) -> &'static str {
        match self {
            TransferNeedReason::FormationGap => "signing_reason_formation_gap",
            TransferNeedReason::QualityUpgrade => "signing_reason_quality_upgrade",
            TransferNeedReason::DepthCover => "signing_reason_depth_cover",
            TransferNeedReason::SuccessionPlanning => "signing_reason_succession_planning",
            TransferNeedReason::DevelopmentSigning => "signing_reason_development_signing",
            TransferNeedReason::StaffRecommendation => "signing_reason_staff_recommendation",
            TransferNeedReason::LoanToFillSquad => "signing_reason_loan_to_fill_squad",
            TransferNeedReason::ExperiencedHead => "signing_reason_experienced_head",
            TransferNeedReason::SquadPadding => "signing_reason_squad_padding",
            TransferNeedReason::CheapReinforcement => "signing_reason_cheap_reinforcement",
            TransferNeedReason::InjuryCoverLoan => "signing_reason_injury_cover_loan",
            TransferNeedReason::OpportunisticLoanUpgrade => {
                "signing_reason_opportunistic_loan_upgrade"
            }
            TransferNeedReason::SquadInvestment => "signing_reason_squad_investment",
            TransferNeedReason::Replacement => "signing_reason_replacement",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TransferRequestStatus {
    Pending,
    ScoutingActive,
    Shortlisted,
    Negotiating,
    Fulfilled,
    Abandoned,
}

impl TransferRequestStatus {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            TransferRequestStatus::Pending => "request_status_pending",
            TransferRequestStatus::ScoutingActive => "request_status_scouting_active",
            TransferRequestStatus::Shortlisted => "request_status_shortlisted",
            TransferRequestStatus::Negotiating => "request_status_negotiating",
            TransferRequestStatus::Fulfilled => "request_status_fulfilled",
            TransferRequestStatus::Abandoned => "request_status_abandoned",
        }
    }

    pub fn dashboard_sort_bucket(&self) -> u8 {
        match self {
            TransferRequestStatus::Negotiating => 0,
            TransferRequestStatus::Shortlisted => 1,
            TransferRequestStatus::ScoutingActive => 2,
            TransferRequestStatus::Pending => 3,
            TransferRequestStatus::Fulfilled => 4,
            TransferRequestStatus::Abandoned => 5,
        }
    }
}

// ============================================================
// TransferRequest - Coach tells DoF what the squad needs
// The coach says WHAT position and WHY; the DoF decides HOW (buy/loan)
// ============================================================

/// A need the club has raised before and failed to fill.
///
/// Kept on the plan rather than on the request, because the request is the
/// thing that dies: an exhausted search stamps `Abandoned` and the next
/// evaluation raises a brand-new one with no idea that the last three went
/// the same way. Carrying the count outside the request is what lets a club
/// remember it has been shopping for a centre-forward since last summer.
#[derive(Debug, Clone)]
pub struct UnmetNeed {
    pub group: PlayerFieldPositionGroup,
    pub reason: TransferNeedReason,
    /// Searches at this position that ended with nobody signed.
    pub failures: u8,
    pub last_failed: NaiveDate,
}

/// How hard a club pushes on a need it has already failed to fill.
///
/// A recruitment department does not ask for the same centre-forward in the
/// same voice every window. The first search is a preference. The third,
/// after two windows of watching the same shirt go unfilled, is a problem the
/// board hears about — and a club that could not land its first choice widens
/// the brief rather than repeating it verbatim and losing again.
///
/// Without this every `QualityUpgrade` was raised at `Important` forever, and
/// `Important` is the tier that dies on an exhausted shortlist. A club could
/// identify the weakest position in its side, fail to fill it, and start over
/// from exactly the same brief and exactly the same handful of unreachable
/// names, window after window, with nothing anywhere recording that it had
/// ever tried.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NeedEscalation {
    failures: u8,
}

impl NeedEscalation {
    /// Failed searches after which the need is put to the board as Critical —
    /// the tier that re-opens on an exhausted shortlist rather than quietly
    /// dying, and that draws the larger share of the budget.
    const CRITICAL_AFTER: u8 = 2;
    /// Ceiling on the count. A need the market genuinely cannot serve stops
    /// compounding here: the club keeps asking at full urgency and full
    /// relief, but it does not spiral, and the retry loop inside a single
    /// window still terminates.
    const MAX_FAILURES: u8 = 4;
    /// Ability the club knocks off its asking bar per failed search. Three
    /// failed windows turn "the best centre-forward in the division" into "a
    /// centre-forward who improves us", which is how the search ends.
    const ABILITY_RELIEF: u8 = 4;
    /// Years the age band opens each side per failed search.
    const AGE_RELIEF: u8 = 1;
    /// Days after which one failure fades from the club's memory. A need that
    /// went unfilled two seasons ago is not the same live problem as one that
    /// went unfilled in January.
    const MEMORY_DAYS: i64 = 270;

    pub fn new(failures: u8) -> Self {
        NeedEscalation {
            failures: failures.min(Self::MAX_FAILURES),
        }
    }

    /// The count as the club reads it today, one failure lighter for every
    /// [`Self::MEMORY_DAYS`] since the last one.
    pub fn since(failures: u8, last_failed: NaiveDate, today: NaiveDate) -> Self {
        let elapsed = (today - last_failed).num_days().max(0);
        let faded = (elapsed / Self::MEMORY_DAYS).min(u8::MAX as i64) as u8;
        Self::new(failures.saturating_sub(faded))
    }

    pub fn failures(&self) -> u8 {
        self.failures
    }

    pub fn is_escalated(&self) -> bool {
        self.failures > 0
    }

    /// The priority the need is raised at, given how long it has gone unmet.
    pub fn priority(&self, base: TransferNeedPriority) -> TransferNeedPriority {
        if self.failures >= Self::CRITICAL_AFTER {
            TransferNeedPriority::Critical
        } else {
            base
        }
    }

    /// Does an exhausted shortlist send the club back to the market rather
    /// than closing the search? True while the club is still learning
    /// something from trying; false once the count has topped out, so the
    /// within-window retry loop always terminates and the memory carries the
    /// urgency into the next window instead.
    pub fn reopens_on_exhaustion(&self) -> bool {
        self.failures > 0 && self.failures < Self::MAX_FAILURES
    }

    pub fn relaxed_min_ability(&self, min_ability: u8) -> u8 {
        min_ability.saturating_sub(self.failures.saturating_mul(Self::ABILITY_RELIEF))
    }

    pub fn widened_age_band(&self, age_min: u8, age_max: u8) -> (u8, u8) {
        let relief = self.failures.saturating_mul(Self::AGE_RELIEF);
        (
            age_min.saturating_sub(relief).max(16),
            age_max.saturating_add(relief).min(38),
        )
    }
}

/// Where a transfer request originated. Most requests come from the
/// weekly squad evaluation (or staff recommendations) and flow through
/// the full paid pipeline. Emergency free-agent depth requests are
/// staged by the country-level emergency planner with zero budget and
/// must only ever be serviced by the free-agent matcher — the scouting,
/// market-shortlist, and loan paths skip them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRequestSource {
    /// Weekly evaluation / staff recommendation — full paid pipeline.
    Evaluation,
    YouthTeam {
        team: u32,
        coach: u32,
        max_age: u8,
    },
    /// Emergency depth shortfall routed to the free-agent market only.
    EmergencyFreeAgentDepth,
}

use crate::transfers::deal::pitch::ManagerContact;

/// A dated recruitment job survives window-local request identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handover {
    pub team_id: u32,
    pub duty: TacticalDuty,
    pub incumbent: u32,
    pub owned_since: Option<NaiveDate>,
    pub shirt: PlayerPositionType,
    pub due: NaiveDate,
}

#[derive(Debug, Clone)]
pub struct TransferRequest {
    /// Set when staff intake opened this request from a tip. The date anchors
    /// the advice case that must still support the named candidate.
    pub advice_opened: Option<NaiveDate>,
    pub duty: TacticalDuty,
    pub internal_cover: Option<u32>,
    pub(crate) contact_decisions: Vec<ManagerContact>,
    /// Shortfall to the new division's starting standard on a promoted team's brief.
    pub division_shortfall: u8,
    pub id: u32,
    pub position: PlayerPositionType,
    pub priority: TransferNeedPriority,
    pub reason: TransferNeedReason,
    pub min_ability: u8,
    pub ideal_ability: u8,
    pub preferred_age_min: u8,
    pub preferred_age_max: u8,
    pub budget_allocation: f64,
    pub status: TransferRequestStatus,
    /// Coach-specified named target — skip scouting and go straight at
    /// this player. Stamped by the board-approval pass once a shortlist
    /// candidate is the one being pursued, so the UI can name him. The board
    /// may still veto before scouting runs.
    pub named_target: Option<u32>,
    /// Tracks whether the board has rubber-stamped a named target. `None`
    /// for generic requests. `Some(true)` = approved; `Some(false)` =
    /// vetoed (also sets status to Abandoned).
    pub board_approved: Option<bool>,
    /// Which flow created the request — see [`TransferRequestSource`].
    /// `TransferRequest::new` defaults to `Evaluation`; the emergency
    /// depth planner overrides it after construction.
    pub source: TransferRequestSource,
    /// How many earlier searches for this position went unfilled. Carried on
    /// the live request so the paths that end a search — an exhausted
    /// shortlist, a board veto with nothing left on the list — can tell a
    /// first attempt from a club that has been trying for a year.
    pub escalation: NeedEscalation,
    /// True once a dead search has been folded into the club's [`UnmetNeed`]
    /// memory. The weekly evaluation counts each failure exactly once while
    /// the row itself stays where it is: an abandoned request is the club's
    /// own record of a position it shopped for and could not fill, and the
    /// recruitment page is entitled to keep showing it.
    pub escalation_recorded: bool,

    /// How transformative the club means this signing to be — and therefore
    /// what share of the window's money it may command, how big an
    /// improvement it demands, and whether it is bought or borrowed.
    ///
    /// Set by the [`planning::SquadPlanner`]; requests raised by paths that
    /// predate the brief (succession, prospects, emergency depth) default to
    /// [`BriefTier::B`], which is exactly what they always behaved as.
    pub tier: BriefTier,
    /// Smallest believed improvement over the incumbent, in observable
    /// ability points, that makes a candidate worth pursuing for this
    /// request. Zero for cover and for the paths that do not measure an
    /// incumbent at all.
    pub min_gain: i16,
    /// The role the club offers whoever fills this request. Read by the
    /// personal-terms model: a starter offered rotation says no unless the
    /// stage or the money makes up for it.
    pub promised_status: PlayerSquadStatus,
    /// The man whose shirt this search is about, when the club named one.
    /// A succession search names him, which is what turns the signing into
    /// an heir rather than a generic upgrade — see
    /// [`crate::club::board::mandate::MandatePurpose::from_request`].
    pub incumbent: Option<MandateIncumbent>,
    pub handover: Option<Handover>,
    /// The stronger foot the shirt asks for, when the search has a view.
    pub preferred_foot: Option<PlayerPreferredFoot>,
    /// How pressing the search is beside others of the same priority,
    /// 0..1: what puts a late replacement ahead of cover and of the future.
    pub urgency: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RecruitmentHorizon {
    #[default]
    Immediate,
    Development,
}

impl RecruitmentHorizon {
    pub fn for_reason(reason: &TransferNeedReason) -> Self {
        match reason {
            TransferNeedReason::DevelopmentSigning | TransferNeedReason::SuccessionPlanning => {
                Self::Development
            }
            _ => Self::Immediate,
        }
    }

    pub fn age_preference(self, age: u8, min: u8, max: u8) -> f32 {
        let distance = min.saturating_sub(age).max(age.saturating_sub(max));
        let cost = match self {
            Self::Development => 0.07,
            Self::Immediate => 0.035,
        };
        1.0 / (1.0 + cost * f32::from(distance))
    }

    pub(crate) fn assess(self, role: RoleAssessment) -> f32 {
        self.score(role.for_shirt(), role.projection())
    }

    pub(crate) fn score(
        self,
        current: Option<RoleReading>,
        projection: Option<RoleReading>,
    ) -> f32 {
        let Some(now) = current else {
            return 0.0;
        };
        let readiness = now.level - 5.0 * (1.0 - now.confidence);
        match self {
            Self::Immediate => readiness,
            Self::Development => {
                readiness
                    + projection
                        .map_or(0.0, |p| 0.6 * p.confidence * (p.level - now.level).max(0.0))
            }
        }
    }

    /// Part of the observed headroom the staff expect to use during this brief.
    pub fn expected_level(self, ability: u8, ceiling: u8, confidence: f32) -> f32 {
        let growth = match self {
            Self::Immediate => 0.0,
            Self::Development => {
                0.6 * confidence.clamp(0.0, 1.0) * f32::from(ceiling.saturating_sub(ability))
            }
        };
        f32::from(ability) + growth
    }
}

impl TransferRequest {
    pub fn new(
        id: u32,
        position: PlayerPositionType,
        priority: TransferNeedPriority,
        reason: TransferNeedReason,
        min_ability: u8,
        ideal_ability: u8,
        budget_allocation: f64,
    ) -> Self {
        // Age ranges based on the reason for the request - mirrors real-world logic
        let (age_min, age_max) = match reason {
            TransferNeedReason::FormationGap | TransferNeedReason::QualityUpgrade => {
                // Need someone ready now
                match priority {
                    TransferNeedPriority::Critical => (23, 30),
                    TransferNeedPriority::Important => (21, 29),
                    TransferNeedPriority::Optional => (20, 28),
                }
            }
            TransferNeedReason::DepthCover => (20, 32),
            // An heir is normally a prospect to groom behind the
            // incumbent. But once the incumbent is a season from the end
            // with nobody behind him, a 19-year-old project is not a
            // succession plan — the club needs someone who could take the
            // shirt now, so the band opens up with the priority.
            TransferNeedReason::SuccessionPlanning => match priority {
                TransferNeedPriority::Critical => (21, 30),
                TransferNeedPriority::Important => (19, 27),
                TransferNeedPriority::Optional => (19, 24),
            },
            TransferNeedReason::DevelopmentSigning => (16, 21),
            TransferNeedReason::StaffRecommendation => (18, 32),
            TransferNeedReason::LoanToFillSquad => (19, 33),
            TransferNeedReason::ExperiencedHead => (27, 36),
            TransferNeedReason::SquadPadding => (18, 35),
            TransferNeedReason::CheapReinforcement => (19, 34),
            TransferNeedReason::InjuryCoverLoan => (20, 33),
            TransferNeedReason::OpportunisticLoanUpgrade => (19, 32),
            // The step-up market is a young man's market: a club paying a
            // real fee for a player it does not need is buying an asset,
            // and an asset has to have resale years left in it. The band
            // is the measured age range of the real standout-abroad move
            // (18-27), not a preference.
            TransferNeedReason::SquadInvestment => (20, 27),
            // The band a vacancy's brief sets replaces this one; a man to
            // take a shirt now is what it starts from.
            TransferNeedReason::Replacement => (21, 30),
        };

        TransferRequest {
            advice_opened: None,
            duty: TacticalDuty::for_shirt(position, None),
            internal_cover: None,
            contact_decisions: Vec::new(),
            division_shortfall: 0,
            id,
            position,
            priority,
            reason,
            min_ability,
            ideal_ability,
            preferred_age_min: age_min,
            preferred_age_max: age_max,
            budget_allocation,
            status: TransferRequestStatus::Pending,
            named_target: None,
            board_approved: None,
            source: TransferRequestSource::Evaluation,
            escalation: NeedEscalation::default(),
            escalation_recorded: false,
            // An ordinary upgrade with no measured incumbent — what every
            // request in the pipeline was before the brief existed.
            tier: BriefTier::B,
            min_gain: 0,
            promised_status: PlayerSquadStatus::FirstTeamSquadRotation,
            incumbent: None,
            handover: None,
            preferred_foot: None,
            urgency: 0.0,
        }
    }

    /// Become the search `other` asks for, keeping this one's identity and
    /// what has been done under it.
    pub fn reshaped_to(&mut self, other: &TransferRequest) {
        self.duty = other.duty;
        self.internal_cover = other.internal_cover;
        self.reason = other.reason.clone();
        self.source = other.source;
        self.priority = other.priority.clone();
        self.min_ability = other.min_ability;
        self.ideal_ability = other.ideal_ability;
        self.preferred_age_min = other.preferred_age_min;
        self.preferred_age_max = other.preferred_age_max;
        self.budget_allocation = other.budget_allocation;
        self.promised_status = other.promised_status.clone();
        self.preferred_foot = other.preferred_foot;
        self.urgency = other.urgency;
        self.incumbent = other.incumbent;
        self.handover = other.handover;
    }

    /// Take the terms of a vacancy's brief: the level measured from the
    /// man who left, the club's age band, the foot his shirt asks for, the
    /// money his sale reserved and the urgency of the time left.
    pub fn for_vacancy(mut self, brief: &VacancyBrief) -> Self {
        self.reason = TransferNeedReason::Replacement;
        self.incumbent = Some(MandateIncumbent {
            player_id: brief.player_id,
            age: brief.departing_age,
        });
        self.priority = brief.priority.clone();
        self.min_ability = brief.min_level;
        self.ideal_ability = brief.level;
        self.preferred_age_min = brief.age_band.0;
        self.preferred_age_max = brief.age_band.1;
        self.budget_allocation = brief.money;
        self.promised_status = brief.promised_status.clone();
        self.preferred_foot = brief.foot;
        self.urgency = brief.urgency;
        self
    }

    /// Forget the named target and the board's verdict on him. The request
    /// keeps its job but must earn a new hearing for whoever comes next.
    pub(crate) fn release_target(&mut self) {
        self.named_target = None;
        self.board_approved = None;
    }

    /// The formation can spell a central shirt as its left or right seat.
    pub(crate) fn fits_shirt(&self, position: PlayerPositionType) -> bool {
        self.duty.fits_shirt(self.position, position)
    }

    /// Name the man whose shirt the club is shopping for.
    pub(crate) fn same_job(&self, other: &Self) -> bool {
        if self.youth_team() != other.youth_team()
            || self.position != other.position
            || self.duty != other.duty
        {
            return false;
        }
        if self.handover.is_some() || other.handover.is_some() {
            return self.handover.is_some() && self.handover == other.handover;
        }
        self.incumbent.map(|p| p.player_id) == other.incumbent.map(|p| p.player_id)
            && self.reason == other.reason
    }

    pub fn about(mut self, incumbent: MandateIncumbent) -> Self {
        self.incumbent = Some(incumbent);
        self
    }

    /// Stamp the brief's terms onto a request. Called by the planner right
    /// after [`Self::new`] so the age band, the tier and the promised role
    /// travel together into scouting, the shortlist and the negotiation.
    pub fn briefed(mut self, slot: &BriefSlot) -> Self {
        self.duty = slot.duty;
        self.internal_cover = slot.internal_cover;
        self.tier = slot.tier;
        self.min_gain = slot.min_gain;
        self.promised_status = slot.promised_status.clone();
        self.preferred_age_min = slot.age_band.0;
        self.preferred_age_max = slot.age_band.1;
        self.incumbent = slot.incumbent;
        self
    }

    /// Re-raise this need in the voice of a club that has failed to fill it
    /// before: louder to the board, and less particular about who answers.
    ///
    /// Applied after [`Self::new`] has derived the age band, so the widening
    /// stacks on whatever the base priority asked for rather than replacing
    /// it. A first-attempt escalation is the identity.
    pub fn escalated(mut self, escalation: NeedEscalation) -> Self {
        self.priority = escalation.priority(self.priority);
        self.min_ability = escalation.relaxed_min_ability(self.min_ability);
        let (age_min, age_max) =
            escalation.widened_age_band(self.preferred_age_min, self.preferred_age_max);
        self.preferred_age_min = age_min;
        self.preferred_age_max = age_max;
        self.escalation = escalation;
        self
    }

    /// The ability floor a zero-fee signing must clear. The discount lowers
    /// a floor that measures a level of play; a request carrying an
    /// improvement over the man in the shirt (`min_gain > 0`) keeps its
    /// floor whole — a free man who does not improve on the incumbent is
    /// not an upgrade at any price.
    pub fn free_agent_floor(&self, zero_fee_slack: u8) -> u8 {
        if self.min_gain > 0 {
            self.min_ability
        } else {
            self.min_ability.saturating_sub(zero_fee_slack)
        }
    }

    /// Staff favour the brief's age range, with a stronger preference for a long-term project.
    pub fn age_preference(&self, age: u8) -> f32 {
        self.horizon()
            .age_preference(age, self.preferred_age_min, self.preferred_age_max)
    }

    /// A development brief requires a playable role and observable upside. Outside the
    /// preferred band the player's own recorded progress must support the projection.
    pub(crate) fn supports_development(
        &self,
        age: u8,
        level: u8,
        ceiling: u8,
        growth: f32,
        can_play: bool,
    ) -> bool {
        if self.reason != TransferNeedReason::DevelopmentSigning {
            return true;
        }
        if let TransferRequestSource::YouthTeam { max_age, .. } = self.source
            && !(16..=max_age).contains(&age)
        {
            return false;
        }
        let in_range = (self.preferred_age_min..=self.preferred_age_max).contains(&age);
        let projected = self.horizon().expected_level(level, ceiling, 0.5);
        can_play && (growth >= 1.0 || (in_range && projected >= f32::from(level) + 1.0))
    }

    pub(crate) fn youth_team(&self) -> Option<u32> {
        match self.source {
            TransferRequestSource::YouthTeam { team, .. } => Some(team),
            _ => None,
        }
    }

    pub fn horizon(&self) -> RecruitmentHorizon {
        RecruitmentHorizon::for_reason(&self.reason)
    }

    /// Whether a free agent meets this request's own terms. His career
    /// pressure widens what he will accept; it never lowers what the club
    /// asked for.
    pub fn admits(&self, ability: u8, zero_fee_slack: u8) -> bool {
        ability >= self.free_agent_floor(zero_fee_slack)
    }

    /// True for emergency-planner depth requests that are serviced from
    /// the free-agent market only. The paid pipeline (scout assignment,
    /// market shortlists, staff-recommendation attachment, loan scans)
    /// must skip these: they carry no budget and no scouting intent,
    /// and a normal evaluated `DepthCover` request must NOT take the
    /// staged free-agent negotiation path by accident.
    pub fn is_emergency_free_agent_depth(&self) -> bool {
        self.source == TransferRequestSource::EmergencyFreeAgentDepth
    }
}

// ============================================================
// PlayerObservation - Tracks multi-day observations per player
// ============================================================

#[derive(Debug, Clone)]
pub struct PlayerObservation {
    pub current: Option<RoleReading>,
    pub projection: Option<RoleReading>,
    pub(crate) last_screen: Option<(ScoutingJob, Option<NaiveDate>)>,
    pub(crate) passed: bool,
    pub fixtures: Vec<ScoutedFixture>,
    pub player_id: u32,
    pub observation_count: u32,
    pub assessed_ability: u8,
    pub assessed_potential: u8,
    pub confidence: f32,
    pub last_observed: NaiveDate,
}

/// Scouts' individual readings of the same minutes in one fixture.
#[derive(Debug, Clone)]
pub struct ScoutedFixture {
    pub evidence: RecruitmentObservation,
    pub scouts: Vec<(u32, ScoutOpinion)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScoutOpinion {
    pub date: NaiveDate,
    pub current: Option<RoleReading>,
    pub projection: Option<RoleReading>,
    pub fixture: Option<RoleReading>,
}

impl PlayerObservation {
    pub fn first_hand_minutes(&self) -> u32 {
        self.fixtures
            .iter()
            .filter_map(|f| f.evidence.example.minutes)
            .sum()
    }

    pub(crate) fn file_view(
        &mut self,
        evidence: RecruitmentObservation,
        scout: u32,
        role: RoleAssessment,
        fixture: Option<RoleReading>,
        date: NaiveDate,
    ) {
        let opinion = ScoutOpinion {
            date,
            current: role.for_shirt(),
            projection: role.projection(),
            fixture,
        };
        if let Some(game) = self
            .fixtures
            .iter_mut()
            .find(|f| f.evidence.same_fixture(&evidence))
        {
            if game.scouts.iter().any(|r| r.0 == scout) {
                return;
            }
            game.scouts.push((scout, opinion));
            game.scouts.sort_unstable_by_key(|r| r.0);
        } else {
            self.observation_count += 1;
            self.fixtures.push(ScoutedFixture {
                evidence,
                scouts: vec![(scout, opinion)],
            });
        }
        let samples = self
            .fixtures
            .iter()
            .map(|g| Self::weight(&g.evidence))
            .sum::<f32>();
        self.confidence = samples / (samples + 2.0);
        self.last_observed = self.last_observed.max(date);
        // Every verdict already covers the dated body of work. Pool the latest
        // opinions, never count a career again for each successive visit.
        let latest = self
            .fixtures
            .iter()
            .flat_map(|f| &f.scouts)
            .filter(|(_, r)| r.date == self.last_observed);
        self.current = Self::average(latest.clone().filter_map(|(_, r)| r.current));
        self.projection = Self::average(latest.filter_map(|(_, r)| r.projection));
        self.refresh();
    }

    fn average(readings: impl Iterator<Item = RoleReading>) -> Option<RoleReading> {
        let mut sum = 0.0;
        let mut weight = 0.0;
        let mut count = 0.0;
        for r in readings {
            sum += r.level * r.confidence;
            weight += r.confidence;
            count += 1.0;
        }
        if weight > 0.0 {
            Some(RoleReading {
                level: sum / weight,
                confidence: weight / count,
            })
        } else {
            None
        }
    }

    fn refresh(&mut self) {
        self.assessed_ability = self.current.map_or(0, |r| r.level.round() as u8);
        if let (Some(now), Some(peak)) = (self.current, self.projection.as_mut()) {
            peak.level = peak.level.max(now.level);
        }
        self.assessed_potential = self.projection.map_or(0, |r| r.level.round() as u8);
    }

    pub fn new(
        player_id: u32,
        assessed_ability: u8,
        assessed_potential: u8,
        date: NaiveDate,
    ) -> Self {
        PlayerObservation {
            current: None,
            projection: None,
            last_screen: None,
            passed: false,
            fixtures: Vec::new(),
            player_id,
            observation_count: 1,
            assessed_ability,
            assessed_potential,
            confidence: 0.3,
            last_observed: date,
        }
    }

    pub(crate) fn review(&mut self, role: RoleAssessment, date: NaiveDate) {
        if date < self.last_observed {
            return;
        }
        if self
            .last_screen
            .is_some_and(|(_, last)| last != role.latest_match)
        {
            self.observation_count += 1;
        }
        self.current = role.for_shirt();
        self.projection = role.projection();
        self.confidence = self.current.map_or(0.0, |r| r.confidence);
        self.last_observed = date;
        self.refresh();
    }
}

// ============================================================
// ScoutingAssignment - DoF assigns scouts to find candidates
// ============================================================

#[derive(Debug, Clone)]
pub struct ScoutingAssignment {
    pub duty: TacticalDuty,
    pub reason: Option<TransferNeedReason>,
    pub priority: TransferNeedPriority,
    pub urgency: f32,
    pub internal_cover: Option<u32>,
    pub horizon: RecruitmentHorizon,
    pub id: u32,
    pub transfer_request_id: u32,
    pub scout_staff_id: Option<u32>,
    pub target_position: PlayerPositionType,
    pub min_ability: u8,
    pub preferred_age_min: u8,
    pub preferred_age_max: u8,
    pub max_budget: f64,
    pub observations: Vec<PlayerObservation>,
    pub reports_produced: u32,
    pub completed: bool,
}

/// Which job and which source support a scout's opinion.
#[derive(Clone, Debug)]
pub struct ReportBasis {
    pub current: Option<RoleReading>,
    pub projection: Option<RoleReading>,
    /// What was seen on the visit, independent of the career assessment.
    pub fixture: Option<RoleReading>,
    /// The staff report that put this candidate in front of the club, when
    /// the opinion came from a recommendation rather than ordinary scouting.
    pub advice: Option<AdviceReport>,
    pub confidence: f32,
    pub observer: Option<u32>,
    pub date: NaiveDate,
    pub duty: TacticalDuty,
    pub reason: Option<TransferNeedReason>,
    pub evidence: Option<RecruitmentObservation>,
    pub attended: bool,
    pub question: Option<&'static str>,
}

impl ReportBasis {
    #[cfg(test)]
    pub(crate) fn recorded(player: &Player, date: NaiveDate) -> Self {
        Self {
            current: None,
            projection: None,
            fixture: None,
            advice: None,
            confidence: 0.8,
            observer: Some(74),
            date,
            duty: TacticalDuty::for_shirt(player.position(), None),
            reason: None,
            evidence: RecruitmentExperience::read(player, date).sample().cloned(),
            attended: false,
            question: None,
        }
    }

    pub(crate) fn for_assignment(
        assignment: &ScoutingAssignment,
        observer: Option<u32>,
        date: NaiveDate,
        evidence: Option<RecruitmentObservation>,
        attended: bool,
        role: RoleAssessment,
    ) -> Self {
        let question = if role.for_shirt().is_none_or(|r| r.confidence < 0.30) {
            Some("sc_watch_minutes")
        } else if role.duty.is_none() {
            Some("sc_watch_duty")
        } else if assignment.horizon == RecruitmentHorizon::Development
            && role.projection().is_none()
        {
            Some("sc_watch_trend")
        } else {
            None
        };
        Self {
            current: role.for_shirt(),
            projection: role.projection(),
            fixture: None,
            advice: None,
            confidence: role.for_shirt().map_or(0.0, |r| r.confidence),
            observer,
            date,
            duty: assignment.duty,
            reason: assignment.reason.clone(),
            evidence,
            attended,
            question,
        }
    }
}

impl ScoutingAssignment {
    pub fn role_fit(&self, assessment: RoleAssessment) -> f32 {
        assessment.for_shirt().map_or(0.0, |r| {
            (r.level / f32::from(self.min_ability.max(1))).clamp(0.0, 1.25)
        })
    }

    pub fn age_preference(&self, age: u8) -> f32 {
        self.horizon
            .age_preference(age, self.preferred_age_min, self.preferred_age_max)
    }

    pub fn new(
        id: u32,
        transfer_request_id: u32,
        scout_staff_id: Option<u32>,
        target_position: PlayerPositionType,
        min_ability: u8,
        preferred_age_min: u8,
        preferred_age_max: u8,
        max_budget: f64,
    ) -> Self {
        ScoutingAssignment {
            duty: TacticalDuty::for_shirt(target_position, None),
            reason: None,
            priority: TransferNeedPriority::Optional,
            urgency: 0.0,
            internal_cover: None,
            horizon: RecruitmentHorizon::Immediate,
            id,
            transfer_request_id,
            scout_staff_id,
            target_position,
            min_ability,
            preferred_age_min,
            preferred_age_max,
            max_budget,
            observations: Vec::new(),
            reports_produced: 0,
            completed: false,
        }
    }

    pub fn find_observation_mut(&mut self, player_id: u32) -> Option<&mut PlayerObservation> {
        self.observations
            .iter_mut()
            .find(|o| o.player_id == player_id)
    }

    pub fn has_observation_for(&self, player_id: u32) -> bool {
        self.observations.iter().any(|o| o.player_id == player_id)
    }
}

// ============================================================
// DetailedScoutingReport - Scout's final assessment (3+ obs)
// ============================================================

#[derive(Debug, Clone)]
pub struct DetailedScoutingReport {
    pub basis: Option<ReportBasis>,
    pub player_id: u32,
    pub assignment_id: u32,
    pub assessed_ability: u8,
    pub assessed_potential: u8,
    pub confidence: f32,
    pub estimated_value: f64,
    pub recommendation: ScoutingRecommendation,
    /// How well the player fits the assignment's role profile. Computed at
    /// report time from the scout's read of technical/mental/physical averages.
    /// ~1.0 = meets profile, <1.0 = short in key buckets, >1.0 = above.
    pub role_fit: f32,
    /// Non-fatal concerns the scout flagged — fed into shortlist scoring
    /// and negotiation acceptance without hard-blocking the report.
    pub risk_flags: Vec<ReportRiskFlag>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportRiskFlag {
    /// Currently injured — bid timing risk
    CurrentlyInjured,
    /// Low determination/work_rate — character concern
    PoorAttitude,
    /// Player's reputation is far above the club's budget tier — wage risk
    WageDemands,
    /// Contract running out soon — bargain opportunity (informational)
    ContractExpiring,
    /// Player is over 30 — age risk for long-term contracts
    AgeRisk,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScoutingRecommendation {
    StrongBuy,
    Buy,
    Consider,
    Pass,
}

impl ScoutingRecommendation {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            ScoutingRecommendation::StrongBuy => "recommendation_strong_buy",
            ScoutingRecommendation::Buy => "recommendation_buy",
            ScoutingRecommendation::Consider => "recommendation_consider",
            ScoutingRecommendation::Pass => "recommendation_pass",
        }
    }

    /// Lower = higher in the dashboard reports table.
    pub fn dashboard_sort_bucket(&self) -> u8 {
        match self {
            ScoutingRecommendation::StrongBuy => 0,
            ScoutingRecommendation::Buy => 1,
            ScoutingRecommendation::Consider => 2,
            ScoutingRecommendation::Pass => 3,
        }
    }
}

impl ReportRiskFlag {
    pub fn as_i18n_key(self) -> &'static str {
        match self {
            ReportRiskFlag::CurrentlyInjured => "risk_currently_injured",
            ReportRiskFlag::PoorAttitude => "risk_poor_attitude",
            ReportRiskFlag::WageDemands => "risk_wage_demands",
            ReportRiskFlag::ContractExpiring => "risk_contract_expiring",
            ReportRiskFlag::AgeRisk => "risk_age_risk",
        }
    }
}

// ============================================================
// TransferShortlist - DoF's ranked candidate list per position
// ============================================================

#[derive(Debug, Clone, PartialEq)]
pub enum ShortlistCandidateStatus {
    Available,
    CurrentlyPursuing,
    NegotiationFailed,
    Signed,
    Unavailable,
}

/// How the DoF decided to pursue this candidate - determined at negotiation time.
#[derive(Debug, Clone, PartialEq)]
pub enum TransferApproach {
    /// Permanent transfer - club buys the player outright
    PermanentTransfer,
    /// Loan with option to buy
    LoanWithOption,
    /// Pure loan (temporary)
    Loan,
}

#[derive(Debug, Clone)]
pub struct ShortlistCandidate {
    pub basis: Option<ReportBasis>,
    pub player_id: u32,
    pub score: f32,
    pub estimated_fee: f64,
    pub status: ShortlistCandidateStatus,
}

#[derive(Debug, Clone)]
pub struct TransferShortlist {
    pub transfer_request_id: u32,
    pub candidates: Vec<ShortlistCandidate>,
    pub allocated_budget: f64,
    pub current_pursuit_index: usize,
}

impl TransferShortlist {
    pub fn new(transfer_request_id: u32, allocated_budget: f64) -> Self {
        TransferShortlist {
            transfer_request_id,
            candidates: Vec::new(),
            allocated_budget,
            current_pursuit_index: 0,
        }
    }

    /// A shortlist built whole, to be handed to the plan's door.
    pub fn with_candidates(mut self, candidates: Vec<ShortlistCandidate>) -> Self {
        self.candidates = candidates;
        self
    }

    pub fn current_candidate(&self) -> Option<&ShortlistCandidate> {
        self.candidates.get(self.current_pursuit_index)
    }

    pub fn current_candidate_mut(&mut self) -> Option<&mut ShortlistCandidate> {
        self.candidates.get_mut(self.current_pursuit_index)
    }

    pub fn advance_to_next(&mut self) -> bool {
        self.current_pursuit_index += 1;
        self.skip_closed();
        self.current_pursuit_index < self.candidates.len()
    }

    /// The cursor never rests on a place the department has closed, or the
    /// approach would wait on it for the rest of the window.
    fn skip_closed(&mut self) {
        while self
            .current_candidate()
            .is_some_and(|c| c.status == ShortlistCandidateStatus::Unavailable)
        {
            self.current_pursuit_index += 1;
        }
    }

    pub fn all_exhausted(&self) -> bool {
        self.current_pursuit_index >= self.candidates.len()
    }

    pub fn has_pursuing_candidate(&self) -> bool {
        self.candidates
            .iter()
            .any(|c| c.status == ShortlistCandidateStatus::CurrentlyPursuing)
    }
}

// ============================================================
// LoanOutCandidate - Players identified for loan out
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanOutReason {
    /// Young player needs regular first-team football to develop (elite/continental clubs)
    NeedsGameTime,
    /// Good player but blocked by better players in same position
    BlockedByBetterPlayer,
    /// Player surplus to squad requirements
    Surplus,
    /// Club needs to reduce wage bill
    FinancialRelief,
    /// Good player not getting minutes — data-driven (appearances vs expected)
    LackOfPlayingTime,
    /// Returning from long injury, needs match fitness via loan
    PostInjuryFitness,
    /// Prospect bought permanently with a development plan — the parent
    /// club sends them straight out for first-team minutes. The only
    /// reason allowed to bypass same-window loan-out protection.
    DevelopmentPathway,
    /// Development-relevant player with little/no official football who
    /// is blocked by greater depth at his position — a clearly better
    /// player (or several) sits ahead and he simply isn't getting on.
    /// Distinct from `BlockedByBetterPlayer` (an elite/continental-only,
    /// group-average-driven branch); this one fires for blocked, unused
    /// prospects at ANY tier even when their ability is near group level.
    BlockedByDepth,
    /// Promising player who needs regular senior minutes to keep
    /// developing — zero/near-zero official appearances over a meaningful
    /// period, not because he's poor but because he's stuck behind others.
    NeedsFirstTeamMinutes,
    /// Valuable, high-ceiling asset who would stagnate (and lose resale
    /// value) sitting in the stands — loaned to keep his development and
    /// market value alive rather than letting the asset rot.
    AssetValueProtection,
    /// A young foreigner who has not settled and is not playing.
    ///
    /// The one loan reason that is about **settling** rather than ceiling:
    /// it fires at every reputation tier, bypasses the potential and
    /// age-threshold gates that guard the development reasons, and reads a
    /// blend of how badly he wants to go home, how poorly he has adapted,
    /// and how little he is playing. This is the Gabigol / Vitinho / Kaio
    /// Jorge population — a prospect a season into a stronger league with a
    /// handful of starts and no language — and before it existed the
    /// parent club had no reason at all to send him anywhere.
    UnsettledAbroad,
}

/// Where a loan-out candidate would rather go.
///
/// Carried on the candidate so the parent's broadcast ranking can prefer
/// what he wants without a nationality table anywhere: "home" is
/// `Player.country_id == borrower country` and "home region" is his
/// passport's [`ScoutingRegion`], nothing else. The LEVEL gates are
/// untouched — a Ghanaian at a Premier League club still cannot be loaned
/// into a 3400-reputation league, and that is correct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoanDestinationPreference {
    /// No geography in it — send him wherever he will play.
    #[default]
    Any,
    /// He would rather be in his own country.
    HomeCountry,
    /// Failing that, his own continent.
    HomeRegion,
}

impl LoanOutReason {
    /// What the club would say the loan is FOR. Carried all the way to
    /// the squad page, because "out on loan" without a purpose is the
    /// half of the sentence nobody can act on.
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            LoanOutReason::NeedsGameTime => "loan_reason_needs_game_time",
            LoanOutReason::BlockedByBetterPlayer => "loan_reason_blocked_by_better",
            LoanOutReason::Surplus => "loan_reason_surplus",
            LoanOutReason::FinancialRelief => "loan_reason_financial_relief",
            LoanOutReason::LackOfPlayingTime => "loan_reason_lack_of_playing_time",
            LoanOutReason::PostInjuryFitness => "loan_reason_post_injury_fitness",
            LoanOutReason::DevelopmentPathway => "loan_reason_development_pathway",
            LoanOutReason::BlockedByDepth => "loan_reason_blocked_by_depth",
            LoanOutReason::NeedsFirstTeamMinutes => "loan_reason_needs_first_team_minutes",
            LoanOutReason::AssetValueProtection => "loan_reason_asset_value_protection",
            LoanOutReason::UnsettledAbroad => "loan_reason_unsettled_abroad",
        }
    }

    /// True for loan reasons whose entire point is GAME TIME. The
    /// borrower-side minutes gate runs at its stricter "development" bar
    /// for these so the player doesn't just swap one bench for another —
    /// a blocked prospect must move somewhere he will actually play.
    ///
    /// Note: this is deliberately broader than the same-window loan-out
    /// bypass, which stays `DevelopmentPathway`-only (see the country-level
    /// negotiation / execution paths). Here we only tighten the
    /// expected-minutes realism gate, never relax a protection.
    pub fn expects_guaranteed_minutes(&self) -> bool {
        matches!(
            self,
            LoanOutReason::DevelopmentPathway
                | LoanOutReason::LackOfPlayingTime
                | LoanOutReason::PostInjuryFitness
                | LoanOutReason::NeedsGameTime
                | LoanOutReason::NeedsFirstTeamMinutes
                | LoanOutReason::BlockedByDepth
                | LoanOutReason::BlockedByBetterPlayer
                | LoanOutReason::AssetValueProtection
                // The unsettled foreigner is being lent BECAUSE he is not
                // playing; a bench somewhere else answers nothing.
                | LoanOutReason::UnsettledAbroad
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoanOutStatus {
    Identified,
    Listed,
    Negotiating,
    Completed,
}

#[derive(Debug, Clone)]
pub struct LoanOutCandidate {
    pub(crate) placement: Option<PlacementRequest>,
    pub player_id: u32,
    pub reason: LoanOutReason,
    pub status: LoanOutStatus,
    /// None delegates valuation to the market. Some(0) is a public waiver.
    pub loan_fee: Option<f64>,
    /// Where he would rather go, read off his own wants at the moment the
    /// parent decided to lend him. A ranking term on the broadcast, never
    /// a gate — see [`LoanDestinationPreference`].
    pub preferred_destination: LoanDestinationPreference,
    /// The club's own pathway staged him, so the row and the stage are
    /// the same decision. A window reset that dropped one and kept the
    /// other left the man carrying `LoanOut` for ever with nobody
    /// advertising him.
    pub from_pathway: bool,
    /// The band the club means this spell to put him at, when it has a
    /// view. Read by the agreement for a man with no plan of his own, so
    /// a second loan after a steady spell is aimed at the same level and
    /// one after a peripheral spell a rung lower.
    pub band_target: Option<f32>,
}

/// Per-player state for a staged availability broadcast (the seller-side
/// "push" model). The selling club doesn't just list a player and wait —
/// its staff actively offer him to clubs, starting at the highest
/// realistic reputation tier and widening the net one rung down each time
/// the offer goes unanswered. Keyed by player id on
/// [`ClubTransferPlan::loan_broadcasts`] (loan-listed players, National+
/// parents) and [`ClubTransferPlan::transfer_broadcasts`] (permanent
/// listings gone stale); lives only while the listing is live and the
/// player isn't already in a negotiation.
#[derive(Debug, Clone)]
pub struct AvailabilityBroadcast {
    /// Reputation tier the player is currently being offered to. Starts at
    /// the parent club's own tier and steps down via
    /// [`ReputationLevel::next_lower`] on each unanswered cycle.
    pub tier: ReputationLevel,
    /// When the current tier was first offered — drives the "no answer,
    /// widen the net" cascade once it ages past the response window.
    pub since: NaiveDate,
    /// When the player was FIRST put on the market, set once when the
    /// entry is created and never touched by a widen.
    ///
    /// The loan cascade resets `since` on every widen, and the widen
    /// cadence and the home-first hold are the same fortnight — so
    /// "posted for" oscillated 0 → 7 → 0 and never once reached
    /// `HOME_FIRST_DAYS`. A `HomeCountry` candidate was held off the
    /// domestic push for ever and the domestic market never offered him.
    /// Anything measuring TIME ON THE MARKET reads this; only the tier
    /// cascade reads `since`.
    pub posted_since: NaiveDate,
}

// ============================================================
// Staff Recommendations - Proactive player identification
// ============================================================

#[derive(Debug, Clone, PartialEq)]
pub enum RecommendationSource {
    ScoutNetwork,
    ChiefScoutReport,
    DirectorOfFootball,
    /// Head coach identifies a player they want
    HeadCoach,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RecommendationType {
    /// Contract <= 6 months
    ExpiringContract,
    /// Club in debt
    FinancialDistress,
    /// Good player at lower-rep club
    ReadyForStepUp,
    /// Young + high potential gap
    HiddenGem,
    /// Loan-listed and fits squad
    LoanOpportunity,
    /// Cheap/free loan available — perfect for small clubs
    CheapLoanAvailable,
    /// Player completely out of contract, can sign for free
    FreeAgentBargain,
    /// Experienced player on loan who could mentor younger squad members
    ExperiencedLoanMentor,
    /// Player from bigger club's surplus — quality above what small club normally gets
    BigClubSurplus,
    /// Player who wants first-team football and would accept lower-level club for game time
    GameTimeSeeker,
    /// Affordable player who would improve the weakest position in the squad
    WeakSpotFix,
    /// Player stood out in a youth/reserve match observed by a scout
    YouthMatchStandout,
    /// Form outrunning his level — goals/rating drawing eyes from clubs
    /// above him, at home or abroad. The label the cross-border breakout
    /// watch files its finds under.
    PerformanceBreakout,
}

#[derive(Debug, Clone)]
pub struct StaffRecommendation {
    pub player_id: u32,
    pub recommender_staff_id: u32,
    pub source: RecommendationSource,
    pub recommendation_type: RecommendationType,
    pub assessed_ability: u8,
    pub assessed_potential: u8,
    pub confidence: f32,
    pub estimated_fee: f64,
    pub date_recommended: NaiveDate,
}

/// Persistent club-level knowledge of a player. Unlike active scouting
/// assignments, this survives transfers and loan returns, so a club can
/// remember a foreign player who spent a few months in its league.
#[derive(Debug, Clone)]
pub struct KnownPlayerMemory {
    pub projection: Option<RoleReading>,
    pub evidence: Option<RecruitmentObservation>,
    pub player_id: u32,
    pub last_known_club_id: u32,
    pub last_known_country_id: u32,
    pub position: PlayerPositionType,
    pub position_group: PlayerFieldPositionGroup,
    /// Age when last seen. The one fact about a foreign target the
    /// board otherwise has no way to read: a marquee purchase abroad
    /// never appears in the buying country's player snapshots, so the
    /// chairman was asked to approve a fee with no idea whether he was
    /// buying a 22-year-old asset or a 31-year-old two-season rental.
    pub age: u8,
    pub assessed_ability: u8,
    pub assessed_potential: u8,
    pub confidence: f32,
    pub estimated_fee: f64,
    pub last_seen: NaiveDate,
    pub official_appearances_seen: u16,
    pub friendly_appearances_seen: u16,
}

// ============================================================
// ScoutMatchAssignment - Scout assigned to watch a youth/reserve match
// ============================================================

#[derive(Debug, Clone)]
pub struct ScoutMatchAssignment {
    pub scout_staff_id: u32,
    pub target_team_id: u32,
    pub target_club_id: u32,
    pub linked_assignment_ids: Vec<u32>,
    pub last_attended: Option<NaiveDate>,
}

// ============================================================
// ClubTransferPlan - Top-level state per club
// ============================================================

#[derive(Debug, Clone)]
pub struct ClubTransferPlan {
    pub promotion: Option<PromotionReview>,
    pub total_budget: f64,
    pub spent: f64,
    pub reserved: f64,
    pub(crate) loan_commitments: u64,

    pub transfer_requests: Vec<TransferRequest>,
    pub scouting_assignments: Vec<ScoutingAssignment>,
    pub scouting_reports: Vec<DetailedScoutingReport>,
    pub shortlists: Vec<TransferShortlist>,

    pub loan_out_candidates: Vec<LoanOutCandidate>,
    /// Remains with the owner while a window closes and staff reassess the player.
    pub(crate) loan_leads: Vec<LoanLead>,
    pub(crate) loan_visits: Vec<LoanVisit>,
    pub(crate) loan_enquiries: Vec<LoanEnquiry>,
    pub(crate) recent_enquiries: Vec<LoanEnquiry>,
    /// Outgoing loans still in a foreign market at our deadline, by registration.
    pub(crate) deferred_loan_reviews: Vec<(u32, u32)>,
    pub(crate) placement_searches: FxHashMap<u32, PlacementSearch>,
    pub(crate) placement_close: Option<NaiveDate>,
    /// Last available first-choice standard and active brief for each position group.
    pub(crate) loan_vacancies: [Option<(u8, bool)>; PlayerFieldPositionGroup::COUNT],

    /// Players whose loan intent the club has just withdrawn — promoted
    /// into the first team instead. The club can strip the `Loa` badge and
    /// the candidate row itself, but the live market row belongs to the
    /// country listing pass, which drains this on its next run and pulls
    /// the listing. Without it the club has promoted a player the market
    /// is still advertising for loan.
    pub loan_withdrawals: Vec<u32>,

    /// Positions the club has shopped for and failed to fill. Survives
    /// `reset_for_window` on purpose — a need that went unanswered all summer
    /// is exactly the thing the club should walk into January still carrying.
    /// See [`NeedEscalation`].
    pub unmet_needs: Vec<UnmetNeed>,

    /// Shirts a departure has left open. Survives `reset_for_window`: a
    /// vacancy the window could not answer is carried into the next one
    /// with the money its sale reserved.
    pub vacancies: Vec<Vacancy>,
    /// Fees the club has taken in since its window opened.
    pub fees_received_this_window: f64,

    /// Staged loan-availability broadcasts, keyed by player id. Seller-side
    /// "push": a National+ club offers each loan-listed player to clubs one
    /// reputation tier at a time, top-down. Empty for clubs below the
    /// resource threshold, who fall back to passive listing.
    pub loan_broadcasts: FxHashMap<u32, AvailabilityBroadcast>,

    /// Staged availability broadcasts for STALE permanent listings, keyed
    /// by player id. Once a transfer-listed player has sat unsold past the
    /// broadcast threshold, he asks the club to find him a destination and
    /// the scouts start offering him around — the same tier-cascading push
    /// as the loan broadcast, but with no resource gate: a stranded
    /// listing is a wage problem for any club.
    pub transfer_broadcasts: FxHashMap<u32, AvailabilityBroadcast>,

    /// Players the board took off a listing nobody answered because it
    /// plays them. Club-driven listings leave them alone while it still
    /// does; each stranded review forgets the men who have gone.
    pub kept_in_the_side: FxHashSet<u32>,

    /// End of the squad-review window a just-appointed head coach gets
    /// before the club honours the old regime's exit decisions. While
    /// today is inside the window, the country listing pass creates no
    /// NEW club-driven listings — player-initiated exits (a formal
    /// request, long unhappiness) keep their course. Stamped by
    /// `Club::simulate` when the head-coach id changes.
    pub manager_review_until: Option<NaiveDate>,

    /// Permanent development signings completed during this window.
    pub prospect_buys_this_window: u8,

    /// Compatriot loan sweeps this club has run this window.
    ///
    /// An Elite or Continental club does not trawl foreign loan markets;
    /// it does sign the boy its own league produced when his club posts
    /// him. That is ONE approach per window, not a licence to run the
    /// ordinary foreign scan for as long as somebody stays posted.
    pub compatriot_sweeps_this_window: u8,

    /// Development purchases still in negotiation. Released on resolution.
    pub prospect_pursuits_active: u8,

    pub staff_recommendations: Vec<StaffRecommendation>,

    pub scout_match_assignments: Vec<ScoutMatchAssignment>,

    pub max_concurrent_negotiations: u32,
    pub active_negotiation_count: u32,

    pub next_request_id: u32,
    pub next_assignment_id: u32,

    pub last_evaluation_date: Option<NaiveDate>,
    pub initialized: bool,

    /// Players recently rejected by scouts — (player_id, until_date).
    /// Skipped during future scouting observations until `until_date`.
    /// Prevents re-scouting the same dud repeatedly in the same window.
    pub rejected_players: Vec<(u32, NaiveDate)>,

    /// Loan targets this club has already moved for, and how often.
    ///
    /// A loan approach used to leave no trace whatsoever, so the next scan
    /// re-ran the same decision against the same market and re-approached the
    /// same player — every cycle, for as long as he stayed listed. Stamped
    /// when the approach is made rather than when it fails, because that is
    /// where the calendar date is in hand and because a club that has just
    /// made its move does not reopen the file the following Monday either way.
    /// See [`LoanStandoff`] and [`LoanApproachMemory`].
    pub loan_approach_standoffs: Vec<LoanStandoff>,

    /// Where this club has recently offered players on loan —
    /// (borrower_club_id, date), one row per placement. Read by the
    /// seller-side push so a parent spreads its loanees around instead of
    /// turning the single highest-reputation club that will take them into a
    /// farm team. Pruned past
    /// [`LoanApproachMemory::PLACEMENT_MEMORY_DAYS`].
    pub loan_placements: Vec<(u32, NaiveDate)>,

    /// Reports carried over between transfer windows — a persistent shadow
    /// squad built up over time. On window start these seed new shortlists
    /// instead of forcing a cold-start scouting pass each cycle.
    pub shadow_reports: Vec<ShadowReport>,

    /// Persistent knowledge gathered from scouting and match exposure.
    pub known_players: Vec<KnownPlayerMemory>,
    /// Visits and their authors, retained separately from the player's latest whereabouts.
    pub(crate) scouting_visits: Vec<ScoutingVisit>,
    /// Dated evidence survives closing a live scouting file when a player moves.
    pub appearance_interest: FxHashMap<u32, Vec<AppearanceInterest>>,

    /// Persistent scout-by-player monitoring rows. Survives window
    /// resets when active — only signed/lost/rejected entries are
    /// archived. Drives the "who's watching whom" UI surfaces and the
    /// recruitment meeting agenda.
    pub scout_monitoring: Vec<ScoutPlayerMonitoring>,
    /// Private leads, kept outside the observation and negotiation records.
    pub(crate) scout_tips: Vec<ScoutTip>,

    /// Recruitment-meeting history. Capped at
    /// `RecruitmentMeeting::HISTORY_CAP` per club; older entries are
    /// dropped on archive so memory stays bounded.
    pub recruitment_meetings: Vec<RecruitmentMeeting>,

    /// Monotonic id allocator for `ScoutPlayerMonitoring`.
    pub next_monitoring_id: u32,
    /// Monotonic id allocator for `RecruitmentMeeting`.
    pub next_meeting_id: u32,

    /// What the club is shopping for, and on what terms — the output of the
    /// monthly [`planning::SquadPlanner`] pass. `None` until the club has
    /// been planned for the first time.
    ///
    /// Survives the window reset on purpose: a brief is written 45 days
    /// AHEAD of the window and is what the watchlist and the year-round
    /// scouting recruit against, so wiping it at window start would throw
    /// away exactly the preparation it exists to accumulate.
    pub brief: Option<RecruitmentBrief>,
    /// Date the brief was last written. Drives the monthly cadence.
    pub last_plan_date: Option<NaiveDate>,

    /// The club's standing knowledge of the market — names within reach and
    /// within the envelope for each briefed shirt, refreshed weekly all year.
    /// See [`watchlist::MarketKnowledge`].
    pub watchlist: Vec<WatchlistEntry>,

    /// What the department last concluded about each player it holds a
    /// file on — see [`FileReading`]. Filled by the door and the weekly
    /// review.
    pub file_readings: FxHashMap<u32, FileReading>,

    /// Players the club would sell at a price — see
    /// [`asset_ledger::AssetLedger`]. Marketed, never listed: an entry here
    /// produces a Soft availability signal for buyers in the right band and
    /// nothing else. No `Lst` status, no public event, no override of the
    /// squad-asset protections.
    pub sell_list: Vec<SellListEntry>,
    /// Only current, player-specific grounds can authorise an advertisement.
    pub(crate) public_sales: FxHashMap<u32, PublicSale>,
    /// Date the ledger was last priced. Shares the planner's cadence.
    pub last_ledger_date: Option<NaiveDate>,
}

/// One club's standoff on one loan target: when it will look at him again,
/// and how many times it has already gone in for him.
///
/// The count is the point. A single flat cooldown stops the weekly repeat but
/// leaves a club circling the same name for a whole window; carrying the tally
/// past the deadline lets each fresh rebuff push the next look further out, so
/// a pursuit that keeps failing fades instead of cycling. The row therefore
/// outlives its own expiry — it is discarded only once the club has genuinely
/// forgotten about him.
#[derive(Debug, Clone)]
pub struct LoanStandoff {
    pub player_id: u32,
    pub(crate) refusal: Option<LoanRefusal>,
    /// Date the club will consider him again.
    pub until: NaiveDate,
    /// Approaches made so far. Drives the escalation curve.
    pub approaches: u8,
}

/// Why a watched player might realistically be gettable. Public signals
/// only — a seller's own sell list is invisible from outside until the
/// plausibility model turns it into a Soft availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchAvailability {
    /// Nothing says he is available; the department watches him anyway.
    None,
    /// He wants a bigger stage and his agent is making calls.
    Circulated,
    /// His club is running a negative balance.
    SellerDistress,
    /// A year or less left on the contract.
    Expiring,
    /// Publicly listed for transfer or loan.
    Listed,
    /// He has formally asked to leave.
    Requested,
}

/// One name on a club's standing watchlist — see
/// [`watchlist::MarketKnowledge`].
///
/// The board is knowledge, not intent. A name here has been judged worth
/// following against a specific briefed shirt; whether the club can legally
/// or affordably sign him is still decided by the plausibility model, the
/// board and the seller, exactly as before.
#[derive(Debug, Clone)]
pub struct WatchlistEntry {
    pub evidence: Option<RecruitmentObservation>,
    pub player_id: u32,
    /// Where he was when he was last seen. A foreigner exists on no roster
    /// this country can walk, so this is the only durable record of where
    /// to find him.
    pub club_id: u32,
    pub country_id: u32,
    pub position: PlayerPositionType,
    pub position_group: PlayerFieldPositionGroup,
    pub age: u8,
    /// The club's OWN read of his ability — `ClubOpinion` noise over the
    /// observable level, never hidden ability.
    pub believed_ability: u8,
    pub estimated_value: f64,
    /// Belief score he was ranked on this week.
    pub score: f32,
    pub availability: WatchAvailability,
    /// The briefed shirt he was filed under, and how transformative that
    /// slot is meant to be.
    pub slot_position: PlayerPositionType,
    pub slot_tier: BriefTier,
    pub last_refreshed: NaiveDate,
    /// Watched for a loan or a free: the shirt was briefed with no fee
    /// envelope.
    pub is_loan: bool,
}

/// A scouting report preserved past its originating assignment, used to
/// bootstrap future shortlists without discarding long-tracked targets.
#[derive(Debug, Clone)]
pub struct ShadowReport {
    pub report: DetailedScoutingReport,
    pub position: PlayerPositionType,
    pub duty: TacticalDuty,
    pub position_group: PlayerFieldPositionGroup,
    pub observed_ability: u8,
    pub recorded_on: NaiveDate,
}

#[derive(Clone, Debug)]
pub(crate) struct ScoutingVisit {
    pub memory: KnownPlayerMemory,
    pub observer: Option<u32>,
    pub duty: TacticalDuty,
}

/// What the department last concluded about a player it holds anything on:
/// how far a move for him reached, what stopped it, and when it was read.
/// Written by the door and by the weekly review; read by the meeting and
/// the panels, which never ask the gate again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileReading {
    pub stage: TransferMoveStage,
    pub stopped_by: Option<TransferPlausibilityReason>,
    pub read_on: NaiveDate,
}

impl FileReading {
    pub fn of(assessment: &TransferMoveAssessment, read_on: NaiveDate) -> Self {
        FileReading {
            stage: assessment.stage,
            stopped_by: assessment.blocking_reason,
            read_on,
        }
    }

    pub fn allows(&self, action: PursuitAction) -> bool {
        self.stage >= action.needs()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterestStage {
    Watch,
    Enquiry,
    Offer,
}

#[derive(Clone, Debug)]
pub struct AppearanceInterest {
    pub stage: InterestStage,
    pub decided_on: NaiveDate,
    pub evidence: RecruitmentObservation,
}

impl ClubTransferPlan {
    pub(crate) fn record_appearance_interest(
        &mut self,
        player: u32,
        day: NaiveDate,
        stage: InterestStage,
        evidence: Option<&RecruitmentObservation>,
    ) {
        let Some(evidence) = evidence else { return };
        let history = self.appearance_interest.entry(player).or_default();
        if history
            .iter()
            .rev()
            .take_while(|row| row.decided_on == day)
            .any(|row| row.stage == stage)
        {
            return;
        }
        if stage == InterestStage::Watch
            && history
                .last()
                .is_some_and(|r| r.stage == stage && r.evidence.same_reading(evidence))
        {
            return;
        }
        history.push(AppearanceInterest {
            stage,
            decided_on: day,
            evidence: evidence.clone(),
        });
    }

    pub(crate) fn file_observation(
        &mut self,
        reading: FileReading,
        seen: FileObservation,
        evidence: Option<RecruitmentObservation>,
        date: NaiveDate,
    ) -> bool {
        self.file_scout_observation(reading, seen, evidence, date, None)
    }

    pub(crate) fn file_scout_observation(
        &mut self,
        reading: FileReading,
        seen: FileObservation,
        evidence: Option<RecruitmentObservation>,
        date: NaiveDate,
        basis: Option<(ReportBasis, RoleAssessment)>,
    ) -> bool {
        let id = seen.player_id;
        let scout = seen.scout_staff_id;
        let fixture = evidence
            .as_ref()
            .and_then(|e| {
                let c = &e.example.context;
                c.fixture_id
                    .as_ref()
                    .map(|id| format!("{}:{:?}:{id}", c.competition_slug, c.team_id).into())
            })
            .filter(|_| seen.is_match);
        let request = seen.transfer_request_id;
        let existing = self
            .scout_monitoring
            .iter()
            .find(|row| row.for_observation(scout, id, request));
        if let Some(row) = existing
            && (fixture
                .as_ref()
                .is_some_and(|id| row.attended_fixtures.contains(id))
                || (basis.is_some()
                    && !seen.is_match
                    && row
                        .basis
                        .as_ref()
                        .zip(basis.as_ref())
                        .is_some_and(|(old, (new, role))| {
                            old.duty == new.duty
                                && old.reason == new.reason
                                && row
                                    .role_at_observation
                                    .is_some_and(|r| r.latest_match == role.latest_match)
                        })))
        {
            return false;
        }
        let confidence = seen.confidence;
        let newly_sourced = basis.is_some() && existing.is_some_and(|row| row.basis.is_none());
        if !self.keep_file(reading, seen, date) {
            return false;
        }
        self.record_appearance_interest(id, date, InterestStage::Watch, evidence.as_ref());
        if let Some(row) = self
            .scout_monitoring
            .iter_mut()
            .find(|row| row.for_observation(scout, id, request))
        {
            if let Some(fixture) = fixture {
                row.attended_fixtures.push(fixture);
            }
            if newly_sourced {
                row.confidence = confidence;
            }
            if let Some((basis, role)) = basis {
                row.basis = Some(basis);
                row.role_at_observation = Some(role);
                row.scout_passed = false;
            }
            if row.appearance_at_discovery.is_none() {
                row.appearance_at_discovery = evidence.map(|e| (date, e));
            }
        }
        true
    }
}

/// One viewing, as a scout files it.
#[derive(Debug, Clone)]
pub struct FileObservation {
    pub scout_staff_id: u32,
    pub player_id: u32,
    pub source: ScoutMonitoringSource,
    pub transfer_request_id: Option<u32>,
    pub origin_assignment_id: Option<u32>,
    pub region: Option<ScoutingRegion>,
    pub assessed_ability: u8,
    pub assessed_potential: u8,
    pub confidence: f32,
    pub role_fit: f32,
    pub estimated_value: f64,
    pub risk_flags: Vec<ReportRiskFlag>,
    pub is_match: bool,
}

/// One club's weekly re-read of its own files, staged while the world is
/// read and committed after: the reading for every player it holds a file
/// on.
#[derive(Debug, Clone, Default)]
pub struct FileReview {
    youth: Vec<(u32, YouthLead)>,
    closed_monitoring: FxHashSet<u32>,
    readings: Vec<(u32, FileReading)>,
    /// Players a live negotiation keeps on file whatever they read.
    negotiating: FxHashSet<u32>,
}

/// The one door through which a club's attention on another club's player
/// is opened, kept or closed. A route states what it saw and hands in the
/// gate's reading; the department decides, and remembers what it read.
impl ClubTransferPlan {
    /// A player the first team was picking has left. The shirt is
    /// recorded open on the day, with the share of his fee the club
    /// recycled held for it; the next daily review reads it.
    pub fn stage_vacancy(&mut self, departed: &DepartedPlayer, recycled: f64) {
        self.vacancies
            .retain(|v| v.departed.player_id != departed.player_id);
        self.vacancies.extend(Vacancy::of(departed, recycled));
    }

    /// A vacancy the recruitment review has not looked at yet.
    pub fn has_unread_vacancy(&self) -> bool {
        self.vacancies.iter().any(|v| !v.read)
    }

    /// The review has judged a vacancy: a search stays open and is marked
    /// read, anything else closes it and frees its reserve.
    pub fn on_vacancy_reviewed(&mut self, player_id: u32, outcome: VacancyOutcome) {
        if outcome.closes() {
            self.vacancies.retain(|v| v.departed.player_id != player_id);
        } else if let Some(vacancy) = self
            .vacancies
            .iter_mut()
            .find(|v| v.departed.player_id == player_id)
        {
            vacancy.read = true;
        }
    }

    pub(crate) fn cover_request_from_within(&mut self, id: u32) {
        if let Some(r) = self.transfer_requests.iter_mut().find(|r| r.id == id) {
            r.status = TransferRequestStatus::Fulfilled;
        }
        self.shortlists.retain(|s| s.transfer_request_id != id);
        self.scouting_assignments
            .retain(|s| s.transfer_request_id != id);
    }

    /// Raise a vacancy's search, or re-shape the search already open for
    /// the same shirt to it: the vacancy's level, age band, money and
    /// urgency replace the smaller need's, and its shortlist starts again.
    pub fn open_replacement_search(&mut self, request: TransferRequest) {
        let open = self.transfer_requests.iter_mut().find(|existing| {
            existing.position == request.position
                && existing.duty == request.duty
                && existing.youth_team() == request.youth_team()
                && existing.handover.is_none_or(|job| {
                    request
                        .incumbent
                        .is_some_and(|p| p.player_id == job.incumbent)
                })
                && (existing.reason != TransferNeedReason::Replacement
                    || existing.incumbent == request.incumbent)
                && existing.horizon() == request.horizon()
                && existing.status != TransferRequestStatus::Fulfilled
                && existing.status != TransferRequestStatus::Abandoned
        });
        match open {
            Some(existing) => existing.reshaped_to(&request),
            None => self.transfer_requests.push(request),
        }
    }
}

impl ClubTransferPlan {
    /// What the department last concluded about him.
    pub fn file_reading(&self, player_id: u32) -> Option<&FileReading> {
        self.file_readings.get(&player_id)
    }

    pub(crate) fn pass_on_scout_file(
        &mut self,
        player: u32,
        scout: u32,
        request: u32,
        live_talks: bool,
    ) {
        for row in self.scout_monitoring.iter_mut().filter(|row| {
            row.is_assignment_watch() && row.for_observation(scout, player, Some(request))
        }) {
            row.scout_passed = true;
            if !live_talks {
                row.status = ScoutMonitoringStatus::Rejected;
            }
        }
    }

    fn remember_reading(&mut self, player_id: u32, reading: FileReading) {
        self.file_readings.insert(player_id, reading);
    }

    /// A monitoring row, opened or deepened when the reading lets the club
    /// keep a file on him.
    pub fn keep_file(
        &mut self,
        reading: FileReading,
        seen: FileObservation,
        date: NaiveDate,
    ) -> bool {
        self.remember_reading(seen.player_id, reading);
        if !reading.allows(PursuitAction::KeepFile) {
            return false;
        }
        self.upsert_monitoring(seen, date);
        true
    }

    /// A place on the standing watchlist, refreshed if he already holds one.
    pub fn board(&mut self, reading: FileReading, entry: WatchlistEntry) -> bool {
        self.remember_reading(entry.player_id, reading);
        if !reading.allows(PursuitAction::KeepFile) {
            return false;
        }
        match self
            .watchlist
            .iter_mut()
            .find(|e| e.player_id == entry.player_id)
        {
            Some(existing) => *existing = entry,
            None => self.watchlist.push(entry),
        }
        true
    }

    /// The board's housekeeping: a name not seen for `fresh_days` drops off,
    /// and the board never outgrows `max_entries`, strongest kept.
    pub fn prune_watchlist(&mut self, date: NaiveDate, fresh_days: i64, max_entries: usize) {
        self.watchlist
            .retain(|e| (date - e.last_refreshed).num_days() <= fresh_days);
        if self.watchlist.len() > max_entries {
            self.watchlist.sort_by(|a, b| {
                b.score
                    .partial_cmp(&a.score)
                    .unwrap_or(Ordering::Equal)
                    .then_with(|| a.player_id.cmp(&b.player_id))
            });
            self.watchlist.truncate(max_entries);
        }
    }

    pub(crate) fn file_staff_tip(
        &mut self,
        buyer: u32,
        reading: FileReading,
        rec: StaffRecommendation,
    ) -> bool {
        let player = rec.player_id;
        let day = rec.date_recommended;
        let source = rec.source.clone();
        let staff = rec.recommender_staff_id;
        let kind = rec.recommendation_type.clone();
        let filed = self.recommend(reading, rec);
        log::debug!(target: "recruitment_census",
            "advice day={day} buyer={buyer} player={player} source={source:?} staff={staff} kind={kind:?} filed={filed} gate={:?}",
            reading.stopped_by);
        filed
    }

    /// A staff recommendation, filed once per player.
    pub fn recommend(&mut self, reading: FileReading, rec: StaffRecommendation) -> bool {
        self.remember_reading(rec.player_id, reading);
        if !reading.allows(PursuitAction::KeepFile)
            || self
                .staff_recommendations
                .iter()
                .any(|r| r.player_id == rec.player_id)
        {
            return false;
        }
        self.staff_recommendations.push(rec);
        true
    }

    /// A place on the shortlist for `request_id`, opening that shortlist with
    /// `allocation` when the request has none. `at` places him ahead of the
    /// names already on it.
    pub fn shortlist(
        &mut self,
        reading: FileReading,
        request_id: u32,
        allocation: f64,
        candidate: ShortlistCandidate,
        at: Option<usize>,
    ) -> bool {
        self.remember_reading(candidate.player_id, reading);
        if !reading.allows(PursuitAction::Shortlist) {
            return false;
        }
        let index = match self
            .shortlists
            .iter()
            .position(|s| s.transfer_request_id == request_id)
        {
            Some(index) => index,
            None => {
                self.shortlists
                    .push(TransferShortlist::new(request_id, allocation));
                self.shortlists.len() - 1
            }
        };
        let list = &mut self.shortlists[index];
        if list
            .candidates
            .iter()
            .any(|c| c.player_id == candidate.player_id)
        {
            return false;
        }
        match at {
            Some(at) if at <= list.candidates.len() => list.candidates.insert(at, candidate),
            _ => list.candidates.push(candidate),
        }
        true
    }

    /// A shortlist built whole for a request. Only the names whose reading
    /// lets them be shortlisted go on it; an empty one is not opened.
    pub fn open_shortlist(
        &mut self,
        mut shortlist: TransferShortlist,
        readings: &[(u32, FileReading)],
    ) -> bool {
        for (player_id, reading) in readings {
            self.remember_reading(*player_id, *reading);
        }
        shortlist.candidates.retain(|c| {
            readings
                .iter()
                .find(|(player_id, _)| *player_id == c.player_id)
                .is_some_and(|(_, reading)| reading.allows(PursuitAction::Shortlist))
        });
        if shortlist.candidates.is_empty() {
            return false;
        }
        self.shortlists.push(shortlist);
        true
    }

    /// A free agent the club is moving for. He has no club to read a move
    /// against; the free-agent market reads his own floor.
    pub fn pursue_free_agent(&mut self, request_id: u32, player_id: u32) {
        let index = match self
            .shortlists
            .iter()
            .position(|s| s.transfer_request_id == request_id)
        {
            Some(index) => index,
            None => {
                self.shortlists
                    .push(TransferShortlist::new(request_id, 0.0));
                self.shortlists.len() - 1
            }
        };
        let shortlist = &mut self.shortlists[index];
        if let Some(pos) = shortlist
            .candidates
            .iter()
            .position(|c| c.player_id == player_id)
        {
            shortlist.candidates[pos].status = ShortlistCandidateStatus::CurrentlyPursuing;
            shortlist.current_pursuit_index = pos;
        } else {
            shortlist.candidates.push(ShortlistCandidate {
                basis: None,
                player_id,
                score: 0.5,
                estimated_fee: 0.0,
                status: ShortlistCandidateStatus::CurrentlyPursuing,
            });
            shortlist.current_pursuit_index = shortlist.candidates.len() - 1;
        }
    }

    /// He has signed somewhere: every file the club kept on him closes.
    pub fn forget_player(&mut self, player_id: u32) {
        let mut signed = FxHashSet::default();
        signed.insert(player_id);
        self.forget_players(&signed);
    }

    /// They have signed somewhere: every file the club kept on them closes.
    pub fn forget_players(&mut self, signed: &FxHashSet<u32>) {
        self.loan_leads.retain(|l| !signed.contains(&l.player));
        self.loan_visits.retain(|v| !signed.contains(&v.player));
        self.loan_enquiries.retain(|q| !signed.contains(&q.player));
        self.recent_enquiries
            .retain(|q| !signed.contains(&q.player));
        self.placement_searches.retain(|id, _| !signed.contains(id));
        self.close_player_files(signed, false);
    }

    /// The agreed buyer can still use its scout's report until the player registers.
    fn close_player_files(&mut self, signed: &FxHashSet<u32>, awaiting_arrival: bool) {
        for assignment in &mut self.scouting_assignments {
            assignment
                .observations
                .retain(|o| !signed.contains(&o.player_id));
        }
        if !awaiting_arrival {
            self.scouting_reports
                .retain(|r| !signed.contains(&r.player_id));
            self.scout_monitoring
                .retain(|m| !signed.contains(&m.player_id));
        }
        for shortlist in &mut self.shortlists {
            shortlist
                .candidates
                .retain(|c| !signed.contains(&c.player_id));
        }
        self.staff_recommendations
            .retain(|r| !signed.contains(&r.player_id));
    }

    /// Scouts who have left the club: their open assignments are released
    /// for the department that remains, and the rows they kept close.
    pub fn release_scouts(&mut self, departed: &FxHashSet<u32>) {
        for assignment in self.scouting_assignments.iter_mut() {
            if let Some(scout_id) = assignment.scout_staff_id
                && departed.contains(&scout_id)
            {
                assignment.scout_staff_id = None;
            }
        }
        self.scout_monitoring
            .retain(|row| !departed.contains(&row.scout_staff_id));
    }

    /// Exhausted shortlists go, so a request can be scouted afresh.
    pub fn drop_exhausted_shortlists(&mut self) {
        self.shortlists.retain(|s| !s.all_exhausted());
    }

    /// Every player this club holds a file on: a monitoring row still in
    /// play, a watchlist place, a recommendation, a live shortlist place.
    fn filed_players(&self) -> FxHashSet<u32> {
        let mut players: FxHashSet<u32> = FxHashSet::default();
        players.extend(
            self.scout_monitoring
                .iter()
                .filter(|m| m.is_active_interest())
                .map(|m| m.player_id),
        );
        players.extend(self.watchlist.iter().map(|e| e.player_id));
        players.extend(self.staff_recommendations.iter().map(|r| r.player_id));
        for shortlist in &self.shortlists {
            players.extend(
                shortlist
                    .candidates
                    .iter()
                    .filter(|c| {
                        matches!(
                            c.status,
                            ShortlistCandidateStatus::Available
                                | ShortlistCandidateStatus::CurrentlyPursuing
                        )
                    })
                    .map(|c| c.player_id),
            );
        }
        players
    }

    /// The weekly re-read of every file the club holds. Read-only: the
    /// readings are committed by [`Self::apply_review`]. A player who can
    /// no longer be read reads as nothing to pursue.
    pub(crate) fn review_files(
        &self,
        suitor: &Suitor<'_>,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        negotiating: impl Fn(u32) -> bool,
        date: NaiveDate,
    ) -> FileReview {
        let mut review = FileReview::default();
        let mut assignments: FxHashMap<u32, Vec<&ScoutPlayerMonitoring>> = FxHashMap::default();
        for row in self
            .scout_monitoring
            .iter()
            .filter(|row| row.is_assignment_watch())
        {
            assignments.entry(row.player_id).or_default().push(row);
        }
        for player_id in self.filed_players() {
            let in_talks = negotiating(player_id);
            if in_talks {
                review.negotiating.insert(player_id);
            }
            let on_loan = self
                .watchlist
                .iter()
                .any(|e| e.player_id == player_id && e.is_loan);
            let terms = if on_loan {
                MoveTerms::loan(true)
            } else {
                MoveTerms::purchase(true)
            };
            let player = world.find(player_id);
            let read = |terms: MoveTerms| match player {
                Some(summary) => FileReading::of(
                    &TransferMovePlausibility::read(
                        suitor,
                        summary,
                        terms.when_available(summary),
                        market_map,
                    ),
                    date,
                ),
                None => FileReading {
                    stage: TransferMoveStage::Blocked,
                    stopped_by: None,
                    read_on: date,
                },
            };
            let reading = if let Some(lead) = self.youth_lead(player_id)
                && !in_talks
                && player.is_none_or(|s| s.experience.appearances() == 0)
            {
                if let Some((mut updated, reading)) =
                    player.and_then(|s| YouthLead::read(suitor, s, market_map, date))
                    && updated.owner == lead.owner
                    && (date - lead.observed).num_days() <= 180
                {
                    updated.observed = lead.observed;
                    review.youth.push((player_id, updated));
                    reading
                } else {
                    FileReading {
                        stage: TransferMoveStage::Blocked,
                        stopped_by: None,
                        read_on: date,
                    }
                }
            } else {
                read(terms)
            };
            if !in_talks && let Some(rows) = assignments.get(&player_id) {
                let purchase = if on_loan {
                    read(MoveTerms::purchase(true))
                } else {
                    reading
                };
                for row in rows {
                    if !self.supports_monitoring(row, player, purchase, suitor) {
                        review.closed_monitoring.insert(row.id);
                    }
                }
            }
            review.readings.push((player_id, reading));
        }
        review
    }

    fn supports_monitoring(
        &self,
        row: &ScoutPlayerMonitoring,
        player: Option<&PlayerSummary>,
        reading: FileReading,
        suitor: &Suitor<'_>,
    ) -> bool {
        let Some(player) = player.filter(|_| !row.scout_passed) else {
            return false;
        };
        let assignment = self
            .scouting_assignments
            .iter()
            .find(|a| Some(a.id) == row.origin_assignment_id);
        let request = row
            .transfer_request_id
            .or_else(|| assignment.map(|a| a.transfer_request_id));
        let Some(request) = self
            .transfer_requests
            .iter()
            .find(|r| Some(r.id) == request)
        else {
            return false;
        };
        if matches!(
            request.status,
            TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
        ) {
            return false;
        }
        let job = ScoutingJob::requested(request);
        let action = if row.source == ScoutMonitoringSource::TransferRequest
            && !suitor.can_wait_for(request, player)
        {
            job.action()
        } else {
            PursuitAction::KeepFile
        };
        if player.loan.is_some() && action == PursuitAction::FillNow
            || !reading.allows(action)
            || !player.coverage.covers_group(job.position.position_group())
            || row.basis.as_ref().is_some_and(|b| b.duty != job.duty)
        {
            return false;
        }
        let public = player.role(job.position, job.duty);
        let seen = row
            .role_at_observation
            .filter(|_| assignment.is_some_and(|a| a.target_position == job.position))
            .or_else(|| {
                let evidence = row
                    .basis
                    .as_ref()
                    .and_then(|b| b.evidence.as_ref())
                    .or_else(|| row.appearance_at_discovery.as_ref().map(|(_, e)| e))
                    .or_else(|| {
                        assignment?
                            .observations
                            .iter()
                            .find(|o| o.player_id == row.player_id)?
                            .fixtures
                            .iter()
                            .rev()
                            .find(|f| f.scouts.iter().any(|s| s.0 == row.scout_staff_id))
                            .map(|f| &f.evidence)
                    });
                evidence
                    .map(|e| {
                        RoleAssessment::fixture(
                            player.player_id,
                            &e.example,
                            job.position,
                            job.duty,
                            FootballObserver::Public,
                            row.last_observed,
                        )
                    })
                    .or_else(|| {
                        public
                            .latest_match
                            .filter(|d| *d <= row.last_observed)
                            .map(|_| public)
                    })
            });
        seen.is_some_and(|role| job.follow_up(role) != FollowUp::Pass)
            && !(public.latest_match.is_some_and(|d| d > row.last_observed)
                && job.follow_up(public) == FollowUp::Pass)
    }

    /// Commit a review. A file whose case has gone closes: a monitoring row,
    /// watchlist place or recommendation that no longer reaches "may be
    /// privately scouted" is removed, and a shortlist place that no longer
    /// reaches "may be shortlisted" becomes unavailable. Live talks hold
    /// their file until they resolve; a row still marked as negotiating with
    /// no talks behind it holds nothing. A reading on a player the
    /// club held nothing on this week is forgotten, so a closed file keeps
    /// its reason for one week.
    pub fn apply_review(&mut self, review: FileReview) {
        for (player, lead) in review.youth {
            for m in self
                .scout_monitoring
                .iter_mut()
                .filter(|m| m.player_id == player && m.youth_lead.is_some())
            {
                m.youth_lead = Some(lead);
            }
            if lead.loan
                && let Some(evidence) = self
                    .scout_monitoring
                    .iter()
                    .find(|m| m.player_id == player && m.youth_lead.is_some())
                    .and_then(|m| m.basis.as_ref()?.evidence.clone())
                && !self
                    .appearance_interest
                    .get(&player)
                    .is_some_and(|history| {
                        history.iter().any(|i| {
                            i.stage == InterestStage::Enquiry && i.evidence.same_reading(&evidence)
                        })
                    })
                && let Some((_, reading)) = review.readings.iter().find(|(id, _)| *id == player)
                && reading.allows(PursuitAction::Shortlist)
            {
                self.record_appearance_interest(
                    player,
                    reading.read_on,
                    InterestStage::Enquiry,
                    Some(&evidence),
                );
            }
        }
        self.scout_monitoring
            .retain(|row| !review.closed_monitoring.contains(&row.id));
        let reviewed: FxHashSet<u32> = review.readings.iter().map(|(id, _)| *id).collect();
        self.file_readings.retain(|id, _| reviewed.contains(id));
        for (player_id, reading) in review.readings {
            self.remember_reading(player_id, reading);
            if review.negotiating.contains(&player_id) {
                continue;
            }
            if !reading.allows(PursuitAction::Shortlist) {
                for shortlist in &mut self.shortlists {
                    let mut closed = false;
                    for candidate in &mut shortlist.candidates {
                        if candidate.player_id == player_id
                            && matches!(
                                candidate.status,
                                ShortlistCandidateStatus::Available
                                    | ShortlistCandidateStatus::CurrentlyPursuing
                            )
                        {
                            candidate.status = ShortlistCandidateStatus::Unavailable;
                            closed = true;
                        }
                    }
                    if !closed {
                        continue;
                    }
                    shortlist.skip_closed();
                    // The need outlives the names: a list the review empties
                    // sends its request back to be searched again.
                    if shortlist.all_exhausted()
                        && let Some(request) = self.transfer_requests.iter_mut().find(|r| {
                            r.id == shortlist.transfer_request_id
                                && matches!(
                                    r.status,
                                    TransferRequestStatus::Shortlisted
                                        | TransferRequestStatus::Negotiating
                                )
                        })
                    {
                        request.status = TransferRequestStatus::Pending;
                    }
                }
            }
            if !reading.allows(PursuitAction::KeepFile) {
                if let Some(lead) = self.youth_lead(player_id) {
                    self.known_players
                        .retain(|p| p.player_id != player_id || p.last_seen > lead.observed);
                }
                self.scout_monitoring.retain(|m| {
                    m.player_id != player_id || !m.is_active_interest() || m.is_assignment_watch()
                });
                self.watchlist.retain(|e| e.player_id != player_id);
                self.staff_recommendations
                    .retain(|r| r.player_id != player_id);
            }
        }
    }
}

impl ClubTransferPlan {
    pub fn new() -> Self {
        ClubTransferPlan {
            total_budget: 0.0,
            spent: 0.0,
            reserved: 0.0,
            loan_commitments: 0,
            transfer_requests: Vec::new(),
            unmet_needs: Vec::new(),
            vacancies: Vec::new(),
            fees_received_this_window: 0.0,
            scouting_assignments: Vec::new(),
            scouting_reports: Vec::new(),
            shortlists: Vec::new(),
            loan_out_candidates: Vec::new(),
            placement_searches: FxHashMap::default(),
            placement_close: None,
            loan_vacancies: [None; PlayerFieldPositionGroup::COUNT],
            loan_leads: Vec::new(),
            loan_visits: Vec::new(),
            loan_enquiries: Vec::new(),
            recent_enquiries: Vec::new(),
            deferred_loan_reviews: Vec::new(),
            loan_withdrawals: Vec::new(),
            loan_broadcasts: FxHashMap::default(),
            transfer_broadcasts: FxHashMap::default(),
            kept_in_the_side: FxHashSet::default(),
            manager_review_until: None,
            prospect_buys_this_window: 0,
            compatriot_sweeps_this_window: 0,
            prospect_pursuits_active: 0,
            staff_recommendations: Vec::new(),
            scout_match_assignments: Vec::new(),
            max_concurrent_negotiations: 2,
            active_negotiation_count: 0,
            next_request_id: 1,
            next_assignment_id: 1,
            last_evaluation_date: None,
            promotion: None,
            initialized: false,
            rejected_players: Vec::new(),
            loan_approach_standoffs: Vec::new(),
            loan_placements: Vec::new(),
            shadow_reports: Vec::new(),
            known_players: Vec::new(),
            scouting_visits: Vec::new(),
            appearance_interest: FxHashMap::default(),
            scout_monitoring: Vec::new(),
            scout_tips: Vec::new(),
            recruitment_meetings: Vec::new(),
            next_monitoring_id: 1,
            next_meeting_id: 1,
            brief: None,
            last_plan_date: None,
            watchlist: Vec::new(),
            file_readings: FxHashMap::default(),
            sell_list: Vec::new(),
            public_sales: FxHashMap::default(),
            last_ledger_date: None,
        }
    }

    /// Names the club's own watch is carrying for one position group,
    /// strongest belief first. The shortlist builder reads this before it
    /// reaches for the request-driven pool: a department that has been
    /// watching a man all year does not start from scratch in July.
    pub fn watchlist_for(&self, group: PlayerFieldPositionGroup) -> Vec<&WatchlistEntry> {
        let mut rows: Vec<&WatchlistEntry> = self
            .watchlist
            .iter()
            .filter(|e| e.position_group == group)
            .collect();
        rows.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.player_id.cmp(&b.player_id))
        });
        rows
    }

    /// True when the club would answer a call about this player. Read by the
    /// seller-side plausibility as a Soft availability source — never as a
    /// listing, and never as an override of the asset protections.
    pub fn is_marketed(&self, player_id: u32) -> bool {
        self.sell_list
            .iter()
            .any(|e| e.player_id == player_id && e.is_marketed())
    }

    /// Is he a man the board took off a listing nobody answered because it
    /// plays him, and does it still? One reading for every club decision
    /// that would list him.
    pub fn keeps_in_the_side(&self, player: &Player, date: NaiveDate) -> bool {
        self.kept_in_the_side.contains(&player.id) && player.is_picked(date)
    }

    /// What the club would want for a player it has priced. `None` for
    /// anyone the ledger has not reached (a fresh club, a player signed
    /// since the last monthly pass).
    pub fn asking_for(&self, player_id: u32) -> Option<f64> {
        self.sell_list
            .iter()
            .find(|e| e.player_id == player_id)
            .map(|e| e.asking)
    }

    /// True if a player is on the blocklist for the given date.
    pub fn is_rejected(&self, player_id: u32, date: NaiveDate) -> bool {
        self.rejected_players
            .iter()
            .any(|(id, until)| *id == player_id && *until > date)
    }

    /// Mark a player as rejected for the next `months` calendar months.
    pub fn reject_player(&mut self, player_id: u32, date: NaiveDate, months: i64) {
        let until = date + Duration::days(months * 30);
        if let Some(existing) = self
            .rejected_players
            .iter_mut()
            .find(|(id, _)| *id == player_id)
        {
            existing.1 = until.max(existing.1);
        } else {
            self.rejected_players.push((player_id, until));
        }
    }

    /// Purge expired entries.
    pub fn prune_rejected(&mut self, date: NaiveDate) {
        self.rejected_players.retain(|(_, until)| *until > date);
        // Standoff rows outlive their own deadline so the approach tally
        // survives to escalate the next look; they go once the club has
        // genuinely forgotten the pursuit.
        self.loan_approach_standoffs
            .retain(|s| (date - s.until).num_days() <= LoanApproachMemory::FORGET_DAYS);
        self.loan_placements.retain(|(_, when)| {
            (date - *when).num_days() <= LoanApproachMemory::PLACEMENT_MEMORY_DAYS
        });
    }

    /// True while this club is standing off `player_id` after moving for him.
    pub fn is_loan_approach_barred(&self, player_id: u32, date: NaiveDate) -> bool {
        self.loan_approach_standoffs
            .iter()
            .any(|s| s.player_id == player_id && s.until > date)
    }

    /// Record that the club has moved for a loan target. The standoff
    /// lengthens each time it comes back to the same name, so a fruitless
    /// pursuit fades out instead of repeating weekly.
    pub fn record_loan_approach(&mut self, player_id: u32, date: NaiveDate) {
        self.record_loan_refusal(player_id, date, None);
    }

    pub(crate) fn record_loan_refusal(
        &mut self,
        player_id: u32,
        date: NaiveDate,
        refusal: Option<LoanRefusal>,
    ) {
        match self.loan_approach_standoffs.iter_mut().find(|s| {
            s.player_id == player_id && s.refusal.map(|r| r.parent) == refusal.map(|r| r.parent)
        }) {
            Some(existing) => {
                existing.refusal = refusal;
                existing.approaches = existing.approaches.saturating_add(1);
                let until =
                    date + Duration::days(LoanApproachMemory::rebuff_days(existing.approaches));
                existing.until = until.max(existing.until);
            }
            None => self.loan_approach_standoffs.push(LoanStandoff {
                player_id,
                refusal,
                until: date + Duration::days(LoanApproachMemory::rebuff_days(1)),
                approaches: 1,
            }),
        }
    }

    /// Remember that a loanee went to `borrower_club_id`.
    pub fn record_loan_placement(&mut self, borrower_club_id: u32, date: NaiveDate) {
        self.loan_placements.push((borrower_club_id, date));
    }

    pub fn available_budget(&self) -> f64 {
        (self.total_budget - self.spent - self.reserved - self.loan_commitments as f64).max(0.0)
    }

    pub fn next_request_id(&mut self) -> u32 {
        let id = self.next_request_id;
        self.next_request_id += 1;
        id
    }

    pub fn next_assignment_id(&mut self) -> u32 {
        let id = self.next_assignment_id;
        self.next_assignment_id += 1;
        id
    }

    pub fn can_start_negotiation(&self) -> bool {
        self.active_negotiation_count < self.max_concurrent_negotiations
    }

    /// What the club has learned about this need so far, faded for the time
    /// since it last came up short.
    pub fn escalation_for(
        &self,
        group: PlayerFieldPositionGroup,
        reason: &TransferNeedReason,
        date: NaiveDate,
    ) -> NeedEscalation {
        self.unmet_needs
            .iter()
            .find(|n| n.group == group && &n.reason == reason)
            .map(|n| NeedEscalation::since(n.failures, n.last_failed, date))
            .unwrap_or_default()
    }

    /// Record that a search for this position ended with nobody signed, and
    /// hand back the count as it now stands.
    pub fn record_unmet_need(
        &mut self,
        group: PlayerFieldPositionGroup,
        reason: &TransferNeedReason,
        date: NaiveDate,
    ) -> NeedEscalation {
        if let Some(existing) = self
            .unmet_needs
            .iter_mut()
            .find(|n| n.group == group && &n.reason == reason)
        {
            // Fade first, so a failure years after the last one starts the
            // count again rather than resuming an expired grudge.
            let faded = NeedEscalation::since(existing.failures, existing.last_failed, date);
            existing.failures = faded.failures().saturating_add(1);
            existing.last_failed = date;
            return NeedEscalation::new(existing.failures);
        }
        self.unmet_needs.push(UnmetNeed {
            group,
            reason: reason.clone(),
            failures: 1,
            last_failed: date,
        });
        NeedEscalation::new(1)
    }

    /// The club finally signed someone there — the search is over and the
    /// memory of failing at it goes with it.
    pub fn clear_unmet_need(&mut self, group: PlayerFieldPositionGroup) {
        self.unmet_needs.retain(|n| n.group != group);
    }

    /// Fold every search that has died since the last meeting into the club's
    /// memory, counting each exactly once. Returns how many were counted.
    ///
    /// An `Abandoned` request is a position the club identified, shopped
    /// for and failed to fill, and somebody has to read it: the dedupe
    /// filter ignores Abandoned, so an unharvested row means an identical
    /// request next time, on the same brief, at the same priority, sent
    /// after the same handful of names the club has already lost. The
    /// rows are marked rather than removed, so the recruitment page keeps
    /// showing what the club tried.
    pub fn harvest_failed_searches(&mut self, date: NaiveDate) -> usize {
        let died: Vec<(u32, PlayerFieldPositionGroup, TransferNeedReason)> = self
            .transfer_requests
            .iter()
            .filter(|r| {
                r.status == TransferRequestStatus::Abandoned
                    && !r.escalation_recorded
                    && !r.is_emergency_free_agent_depth()
            })
            .map(|r| (r.id, r.position.position_group(), r.reason.clone()))
            .collect();
        for (_, group, reason) in &died {
            self.record_unmet_need(*group, reason, date);
        }
        for request in self.transfer_requests.iter_mut() {
            if died.iter().any(|(id, _, _)| *id == request.id) {
                request.escalation_recorded = true;
            }
        }
        died.len()
    }

    pub fn reset_for_window(&mut self) {
        // Archive reports from the closing window so year-over-year tracking
        // isn't lost — scouts don't forget every player every summer.
        self.archive_reports_to_shadow();

        self.transfer_requests.clear();
        // Visits and leads keep their own expiry and are rechecked against the current request.
        self.scouting_assignments.clear();
        self.scouting_reports.clear();
        self.shortlists.clear();
        // A pathway-staged loan is the club's held intention, not this
        // window's shopping list; it lapses on [`Club::on_window_closed`].
        self.loan_out_candidates.retain(|c| c.from_pathway);
        self.prospect_buys_this_window = 0;
        self.compatriot_sweeps_this_window = 0;
        self.prospect_pursuits_active = 0;
        self.staff_recommendations.clear();
        self.scout_match_assignments.clear();
        self.active_negotiation_count = 0;
        self.spent = 0.0;
        self.reserved = 0.0;
        self.fees_received_this_window = 0.0;
        self.initialized = false;
        self.last_evaluation_date = None;

        // Long-term monitoring survives window transitions — scouts don't
        // forget the players they've been tracking. We do unlink any
        // expired transfer-request / assignment ids (they're about to
        // be cleared) and archive entries whose pursuit is over.
        self.archive_completed_monitoring();
        for monitoring in &mut self.scout_monitoring {
            monitoring.origin_assignment_id = None;
            monitoring.transfer_request_id = None;
            // Demote ReportReady → Active so the new window's meeting
            // re-evaluates the player against fresh requests rather than
            // rubber-stamping a stale dossier.
            if matches!(monitoring.status, ScoutMonitoringStatus::ReportReady) {
                monitoring.status = ScoutMonitoringStatus::Active;
            }
            // PromotedToShortlist / Negotiating without follow-through:
            // window closed, so drop them back to Active for the next pass.
            if matches!(
                monitoring.status,
                ScoutMonitoringStatus::PromotedToShortlist | ScoutMonitoringStatus::Negotiating
            ) {
                monitoring.status = ScoutMonitoringStatus::Active;
            }
        }
    }

    /// Archive monitoring rows that have run their course (Signed,
    /// Lost, Rejected) into the shadow / known-player memories where
    /// applicable, then remove them from the active list. Keeps the
    /// active vec from growing unbounded across windows.
    pub fn archive_completed_monitoring(&mut self) {
        self.scout_monitoring.retain(|m| {
            !matches!(
                m.status,
                ScoutMonitoringStatus::Signed
                    | ScoutMonitoringStatus::Lost
                    | ScoutMonitoringStatus::Rejected
            )
        });
    }

    /// Keep a scout assigned while a file is current or still attached to a live pursuit.
    pub(crate) fn archive_dormant_monitoring(&mut self, date: NaiveDate, max_age_days: i64) {
        self.scout_monitoring.retain(|row| {
            // Review the dated route together with its advice and any live talks.
            row.youth_lead.is_some()
                || row.transfer_request_id.is_some()
                || row.origin_assignment_id.is_some()
                || matches!(
                    row.status,
                    ScoutMonitoringStatus::Negotiating | ScoutMonitoringStatus::PromotedToShortlist
                )
                || (date - row.last_observed).num_days() <= max_age_days
        });
    }

    pub fn next_monitoring_id(&mut self) -> u32 {
        let id = self.next_monitoring_id;
        self.next_monitoring_id += 1;
        id
    }

    pub fn next_meeting_id(&mut self) -> u32 {
        let id = self.next_meeting_id;
        self.next_meeting_id += 1;
        id
    }

    /// Append a meeting and trim the history to `RecruitmentMeeting::HISTORY_CAP`.
    pub fn push_recruitment_meeting(&mut self, meeting: RecruitmentMeeting) {
        self.recruitment_meetings.push(meeting);
        if self.recruitment_meetings.len() > RecruitmentMeeting::HISTORY_CAP {
            let drop_count = self.recruitment_meetings.len() - RecruitmentMeeting::HISTORY_CAP;
            self.recruitment_meetings.drain(0..drop_count);
        }
    }

    /// Find an active monitoring row for `(scout_staff_id, player_id)`.
    /// "Active" here means anything `is_active_interest()` reports true
    /// for — finished rows are skipped so a re-observation creates a
    /// fresh dossier rather than reusing a stale signed/rejected file.
    pub fn find_monitoring_mut(
        &mut self,
        scout_staff_id: u32,
        player_id: u32,
    ) -> Option<&mut ScoutPlayerMonitoring> {
        self.scout_monitoring.iter_mut().find(|m| {
            m.scout_staff_id == scout_staff_id && m.player_id == player_id && m.is_active_interest()
        })
    }

    /// Read-only counterpart to `find_monitoring_mut`. Lets a caller peek
    /// at the current confidence / matches-watched of an active row before
    /// deciding what observation to record against it.
    pub fn find_monitoring(
        &self,
        scout_staff_id: u32,
        player_id: u32,
    ) -> Option<&ScoutPlayerMonitoring> {
        self.scout_monitoring.iter().find(|m| {
            m.scout_staff_id == scout_staff_id && m.player_id == player_id && m.is_active_interest()
        })
    }

    /// Upsert a monitoring row for `(scout_staff_id, player_id)`. Either
    /// refreshes the existing active row (preserving its first-seen linkage
    /// and merging in any newly-known request/assignment/region) or creates
    /// a fresh one — the body of [`Self::keep_file`].
    fn upsert_monitoring(&mut self, seen: FileObservation, date: NaiveDate) {
        let FileObservation {
            scout_staff_id,
            player_id,
            source,
            transfer_request_id,
            origin_assignment_id,
            region,
            assessed_ability,
            assessed_potential,
            confidence,
            role_fit,
            estimated_value,
            risk_flags,
            is_match,
        } = seen;
        if let Some(existing) = self
            .scout_monitoring
            .iter_mut()
            .find(|row| row.for_observation(scout_staff_id, player_id, transfer_request_id))
        {
            if origin_assignment_id.is_some() {
                existing.origin_assignment_id = origin_assignment_id;
            }
            if existing.region.is_none() {
                existing.region = region;
            }
            existing.record_observation(
                assessed_ability,
                assessed_potential,
                confidence,
                role_fit,
                estimated_value,
                risk_flags,
                date,
                is_match,
            );
        } else {
            let id = self.next_monitoring_id();
            let mut row = ScoutPlayerMonitoring::new(id, scout_staff_id, player_id, source, date);
            row.transfer_request_id = transfer_request_id;
            row.origin_assignment_id = origin_assignment_id;
            row.region = region;
            row.record_observation(
                assessed_ability,
                assessed_potential,
                confidence,
                role_fit,
                estimated_value,
                risk_flags,
                date,
                is_match,
            );
            self.scout_monitoring.push(row);
        }
    }

    /// All active monitoring rows for a given player across the club.
    /// Used by accessors and the recruitment meeting agenda.
    pub fn monitorings_for_player(&self, player_id: u32) -> Vec<&ScoutPlayerMonitoring> {
        self.scout_monitoring
            .iter()
            .filter(|m| m.player_id == player_id && m.is_active_interest())
            .collect()
    }

    /// Update the status of every monitoring row for a player at this
    /// club. Used when the recruitment meeting promotes/rejects, and
    /// when a negotiation resolves.
    pub fn set_monitoring_status_for_player(
        &mut self,
        player_id: u32,
        status: ScoutMonitoringStatus,
    ) {
        for m in self.scout_monitoring.iter_mut() {
            if m.player_id == player_id && m.is_active_interest() {
                m.status = status;
            }
        }
    }

    /// His rows that reached `from` go back to plain watching, so the
    /// scouts must see him again before he is put forward.
    pub fn resume_watching(&mut self, player_id: u32, from: ScoutMonitoringStatus) {
        for m in self.scout_monitoring.iter_mut() {
            if m.player_id == player_id && m.status == from {
                m.status = ScoutMonitoringStatus::Active;
            }
        }
    }

    /// Move the current window's scouting reports into the persistent shadow
    /// squad. Keeps only the strongest N per position group to bound growth.
    pub fn archive_reports_to_shadow(&mut self) {
        use rustc_hash::FxHashMap;
        let shadow_cap_per_group = ScoutingConfig::default().shadow.cap_per_group;

        if self.scouting_reports.is_empty() {
            return;
        }

        let assign_lookup: FxHashMap<u32, &ScoutingAssignment> = self
            .scouting_assignments
            .iter()
            .map(|a| (a.id, a))
            .collect();
        let today = self
            .last_evaluation_date
            .unwrap_or_else(|| NaiveDate::from_ymd_opt(2024, 1, 1).unwrap());

        for report in &self.scouting_reports {
            let Some(assignment) = assign_lookup.get(&report.assignment_id) else {
                continue;
            };
            let position = assignment.target_position;
            let duty = assignment.duty;
            let day = report.basis.as_ref().map_or(today, |b| b.date);
            if self.shadow_reports.iter().any(|s| {
                s.report.player_id == report.player_id
                    && s.position == position
                    && s.duty == duty
                    && s.recorded_on == day
                    && s.report.basis.as_ref().and_then(|b| b.observer)
                        == report.basis.as_ref().and_then(|b| b.observer)
            }) {
                continue;
            }
            self.shadow_reports.push(ShadowReport {
                report: report.clone(),
                position,
                duty,
                position_group: position.position_group(),
                observed_ability: report.assessed_ability,
                recorded_on: day,
            });
        }

        // Cap per position group: keep best by assessed_ability × confidence
        for group in [
            PlayerFieldPositionGroup::Goalkeeper,
            PlayerFieldPositionGroup::Defender,
            PlayerFieldPositionGroup::Midfielder,
            PlayerFieldPositionGroup::Forward,
        ] {
            let mut indices: Vec<usize> = self
                .shadow_reports
                .iter()
                .enumerate()
                .filter(|(_, s)| s.position_group == group)
                .map(|(i, _)| i)
                .collect();
            if indices.len() <= shadow_cap_per_group {
                continue;
            }
            indices.sort_by(|a, b| {
                let sa = &self.shadow_reports[*a];
                let sb = &self.shadow_reports[*b];
                let score_a = sa.report.assessed_ability as f32 * sa.report.confidence;
                let score_b = sb.report.assessed_ability as f32 * sb.report.confidence;
                score_b.partial_cmp(&score_a).unwrap_or(Ordering::Equal)
            });
            let to_drop: Vec<usize> = indices.into_iter().skip(shadow_cap_per_group).collect();
            // Drop in reverse to preserve indices
            let mut sorted = to_drop;
            sorted.sort_unstable_by(|a, b| b.cmp(a));
            for idx in sorted {
                self.shadow_reports.swap_remove(idx);
            }
        }
    }

    /// Rehydrate shadow reports for the same position, side and duty. Gives newly opened
    /// windows a warm start instead of rescouting from scratch — for the men
    /// the club may still keep a file on.
    pub fn seed_active_reports_from_shadow(&mut self, keeps_file: impl Fn(u32) -> bool) {
        let reports = self.reports_from_shadow(keeps_file);
        self.scouting_reports.extend(reports);
    }

    pub(crate) fn reports_from_shadow(
        &self,
        keeps_file: impl Fn(u32) -> bool,
    ) -> Vec<DetailedScoutingReport> {
        if self.shadow_reports.is_empty() || self.scouting_assignments.is_empty() {
            return Vec::new();
        }
        let mut seen: FxHashSet<_> = self
            .scouting_reports
            .iter()
            .map(|r| (r.player_id, r.assignment_id))
            .collect();
        let mut unrelated: FxHashSet<_> = self
            .scouting_reports
            .iter()
            .filter(|r| {
                !self
                    .scouting_assignments
                    .iter()
                    .any(|a| a.id == r.assignment_id)
            })
            .map(|r| r.player_id)
            .collect();
        let config = ScoutingConfig::default();
        self.shadow_reports
            .iter()
            .filter_map(|shadow| {
                if matches!(shadow.report.recommendation, ScoutingRecommendation::Pass) {
                    return None;
                }
                let assignment = self
                    .scouting_assignments
                    .iter()
                    .find(|a| {
                        a.target_position == shadow.position
                            && a.target_position.position_group() == shadow.position_group
                            && a.duty == shadow.duty
                    })?
                    .id;
                let player = shadow.report.player_id;
                if unrelated.contains(&player) || !seen.insert((player, assignment)) {
                    return None;
                }
                if !keeps_file(player) {
                    unrelated.insert(player);
                    return None;
                }
                let mut seeded = shadow.report.clone();
                seeded.assignment_id = assignment;
                seeded.confidence = config.seeded_shadow_confidence(seeded.confidence);
                Some(seeded)
            })
            .collect()
    }

    pub fn remember_known_player(&mut self, memory: KnownPlayerMemory) {
        self.remember_observation(memory, None, None);
    }

    pub(crate) fn remember_observation(
        &mut self,
        memory: KnownPlayerMemory,
        observer: Option<u32>,
        duty: Option<TacticalDuty>,
    ) {
        let known_cap = ScoutingConfig::default().shadow.known_player_cap;
        if let Some(sample) = memory.evidence.as_ref() {
            let position = sample.example.position.unwrap_or(memory.position);
            let duty = duty.unwrap_or_else(|| TacticalDuty::for_shirt(position, None));
            let duplicate = self.scouting_visits.iter().any(|v| {
                v.memory.player_id == memory.player_id
                    && v.observer == observer
                    && v.duty == duty
                    && v.memory
                        .evidence
                        .as_ref()
                        .is_some_and(|e| e.same_fixture(sample))
            });
            if !duplicate {
                self.scouting_visits.push(ScoutingVisit {
                    memory: memory.clone(),
                    duty,
                    observer,
                });
                if self.scouting_visits.len() > known_cap * 4 {
                    self.scouting_visits.sort_by_key(|v| v.memory.last_seen);
                    self.scouting_visits.drain(..known_cap);
                }
            }
        }

        if let Some(existing) = self
            .known_players
            .iter_mut()
            .find(|m| m.player_id == memory.player_id)
        {
            if existing.evidence.is_some() && memory.evidence.is_none() {
                return;
            }
            if memory.last_seen < existing.last_seen {
                return;
            }
            let same = existing
                .evidence
                .as_ref()
                .zip(memory.evidence.as_ref())
                .is_some_and(|(a, b)| a.same_fixture(b));
            if same
                || (existing.evidence.is_none()
                    && memory.evidence.is_none()
                    && memory.last_seen == existing.last_seen)
            {
                return;
            }
            let official = existing.official_appearances_seen;
            let friendly = existing.friendly_appearances_seen;
            // Each new forecast already integrates the whole accessible record.
            // Replace the previous one, including its uncertainty and any lost upside.
            *existing = memory;
            existing.official_appearances_seen =
                official.saturating_add(existing.official_appearances_seen);
            existing.friendly_appearances_seen =
                friendly.saturating_add(existing.friendly_appearances_seen);
        } else {
            self.known_players.push(memory);
        }

        if self.known_players.len() > known_cap {
            self.known_players.sort_by(|a, b| {
                let score_a = a.assessed_ability as f32 * a.confidence;
                let score_b = b.assessed_ability as f32 * b.confidence;
                score_b.partial_cmp(&score_a).unwrap_or(Ordering::Equal)
            });
            self.known_players.truncate(known_cap);
        }
    }

    pub fn known_player(&self, player_id: u32) -> Option<&KnownPlayerMemory> {
        self.known_players.iter().find(|m| m.player_id == player_id)
    }
}

impl Default for ClubTransferPlan {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod monitoring_lifecycle_tests {
    use super::*;
    use crate::transfers::scouting::recruitment::{ScoutMonitoringSource, ScoutMonitoringStatus};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn add_monitoring(
        plan: &mut ClubTransferPlan,
        scout_id: u32,
        player_id: u32,
        status: ScoutMonitoringStatus,
    ) {
        let id = plan.next_monitoring_id();
        let mut row = ScoutPlayerMonitoring::new(
            id,
            scout_id,
            player_id,
            ScoutMonitoringSource::TransferRequest,
            d(2026, 6, 1),
        );
        row.status = status;
        row.confidence = 0.8;
        row.times_watched = 4;
        row.current_assessed_ability = 130;
        row.current_assessed_potential = 140;
        plan.scout_monitoring.push(row);
    }

    #[test]
    fn reset_for_window_preserves_active_monitoring() {
        let mut plan = ClubTransferPlan::new();
        plan.last_evaluation_date = Some(d(2026, 6, 1));
        add_monitoring(&mut plan, 1, 99, ScoutMonitoringStatus::Active);
        add_monitoring(&mut plan, 2, 100, ScoutMonitoringStatus::ReportReady);

        plan.reset_for_window();

        assert_eq!(
            plan.scout_monitoring.len(),
            2,
            "active monitoring rows must survive a window reset"
        );
        // ReportReady demoted back to Active so the next meeting re-evaluates.
        for m in &plan.scout_monitoring {
            assert!(matches!(m.status, ScoutMonitoringStatus::Active));
            assert!(
                m.transfer_request_id.is_none(),
                "request linkage must be cleared on window reset"
            );
        }
    }

    #[test]
    fn reset_for_window_archives_signed_lost_rejected_rows() {
        let mut plan = ClubTransferPlan::new();
        plan.last_evaluation_date = Some(d(2026, 6, 1));
        add_monitoring(&mut plan, 1, 99, ScoutMonitoringStatus::Signed);
        add_monitoring(&mut plan, 2, 100, ScoutMonitoringStatus::Lost);
        add_monitoring(&mut plan, 3, 101, ScoutMonitoringStatus::Rejected);
        add_monitoring(&mut plan, 4, 102, ScoutMonitoringStatus::Active);

        plan.reset_for_window();

        // Only the active row survives; the others get archived.
        assert_eq!(plan.scout_monitoring.len(), 1);
        assert_eq!(plan.scout_monitoring[0].player_id, 102);
    }

    #[test]
    fn meeting_history_capped_to_constant() {
        let mut plan = ClubTransferPlan::new();
        for i in 0..(RecruitmentMeeting::HISTORY_CAP + 5) {
            let id = plan.next_meeting_id();
            plan.push_recruitment_meeting(RecruitmentMeeting::new(
                id,
                d(2026, 6, 1) + chrono::Duration::days(i as i64 * 7),
            ));
        }
        assert_eq!(
            plan.recruitment_meetings.len(),
            RecruitmentMeeting::HISTORY_CAP
        );
        // Newest meeting should be at the end.
        let last = plan.recruitment_meetings.last().unwrap();
        assert!(last.id >= RecruitmentMeeting::HISTORY_CAP as u32);
    }

    #[test]
    fn set_monitoring_status_for_player_only_updates_active_rows() {
        let mut plan = ClubTransferPlan::new();
        add_monitoring(&mut plan, 1, 99, ScoutMonitoringStatus::Active);
        add_monitoring(&mut plan, 2, 99, ScoutMonitoringStatus::Signed);

        plan.set_monitoring_status_for_player(99, ScoutMonitoringStatus::PromotedToShortlist);

        // Active row got promoted; the already-signed row is left alone
        // (signed monitoring is a closed historical record).
        let active_row = plan
            .scout_monitoring
            .iter()
            .find(|m| m.scout_staff_id == 1)
            .unwrap();
        assert!(matches!(
            active_row.status,
            ScoutMonitoringStatus::PromotedToShortlist
        ));
        let signed_row = plan
            .scout_monitoring
            .iter()
            .find(|m| m.scout_staff_id == 2)
            .unwrap();
        assert!(matches!(signed_row.status, ScoutMonitoringStatus::Signed));
    }
}

#[cfg(test)]
mod known_player_memory_tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn memory(player_id: u32, ability: u8, confidence: f32, date: NaiveDate) -> KnownPlayerMemory {
        use crate::transfers::tests::kit::TestPlayer;
        let source = TestPlayer::new(player_id)
            .on(date)
            .ability(ability)
            .proven()
            .build();
        KnownPlayerMemory {
            projection: None,
            evidence: RecruitmentExperience::read(&source, date).sample().cloned(),
            player_id,
            last_known_club_id: 10,
            last_known_country_id: 1,
            position: PlayerPositionType::ForwardCenter,
            position_group: PlayerFieldPositionGroup::Forward,
            age: 24,
            assessed_ability: ability,
            assessed_potential: ability.saturating_add(10),
            confidence,
            estimated_fee: 1_000_000.0,
            last_seen: date,
            official_appearances_seen: 1,
            friendly_appearances_seen: 0,
        }
    }

    #[test]
    fn a_recent_scouted_target_keeps_his_assessment_when_a_new_watch_has_no_observations() {
        use crate::transfers::scouting::judgement::ScoutView;
        use crate::transfers::scouting::recruitment::{
            ScoutMonitoringSource, ScoutPlayerMonitoring,
        };
        let now = d(2027, 7, 1);
        let mut plan = ClubTransferPlan::new();
        let seen = now - chrono::Duration::days(21);
        plan.remember_known_player(memory(71, 105, 0.78, seen));
        plan.scout_monitoring.push(ScoutPlayerMonitoring::new(
            1,
            21,
            71,
            ScoutMonitoringSource::TransferRequest,
            now,
        ));
        let current = ScoutView::for_player(&plan, 71, now);
        assert_eq!(current.assessed, Some((105, 115)));
        assert_eq!(current.confidence, Some(0.78));
        assert_eq!(current.estimated_value, 1_000_000.0);
        let stale = ScoutView::for_player(&plan, 71, seen + chrono::Duration::days(181));
        assert!(stale.assessed.is_none());
        assert!(ScoutView::for_player(&plan, 72, now).assessed.is_none());

        use crate::club::staff::coach::projection::ArrivalCandidate;
        use crate::transfers::squad::arrival::ArrivalProjection;
        use crate::transfers::tests::kit::{TestClub, TestPlayer};
        let candidate = ArrivalCandidate::observed(&TestPlayer::new(71).build(), now);
        let mut borrower = TestClub::new(3).build();
        borrower.transfer_plan = plan;
        assert_eq!(
            ArrivalProjection::assessed_candidate(&borrower, candidate, now).level,
            105
        );
        let expired = seen + chrono::Duration::days(181);
        assert_eq!(
            ArrivalProjection::assessed_candidate(&borrower, candidate, expired).level,
            candidate.level
        );
    }

    #[test]
    fn a_later_scout_opinion_replaces_the_peak_and_replays_add_no_minutes() {
        use crate::club::staff::perception::AbilityEstimator;
        use crate::transfers::tests::kit::TestPlayer;
        let mut plan = ClubTransferPlan::new();
        let start = d(2026, 1, 1);
        let end = d(2026, 7, 1);
        let first = memory(7, 155, 0.6, start);
        let last = memory(7, 87, 0.8, end);
        let mut file = PlayerObservation::new(7, 0, 0, start);
        file.observation_count = 0;
        for m in [&first, &last, &last, &first] {
            let player = TestPlayer::new(7)
                .on(m.last_seen)
                .ability(m.assessed_ability)
                .proven()
                .build();
            let role = AbilityEstimator::on(&player, m.last_seen);
            file.file_view(
                m.evidence.clone().unwrap(),
                22,
                role,
                role.for_shirt(),
                m.last_seen,
            );
            plan.remember_known_player(m.clone());
        }
        let current = plan.known_player(7).unwrap();
        assert_eq!(
            (
                current.assessed_potential,
                current.official_appearances_seen
            ),
            (97, 2)
        );
        assert_eq!(
            (file.observation_count, file.first_hand_minutes()),
            (2, 180)
        );
        assert!(file.projection.unwrap().level < 100.0);
        let (author, original) = file.fixtures[0].scouts[0];
        assert_eq!((author, original.date), (22, start));
        assert!(original.projection.unwrap().level > 150.0);
    }

    #[test]
    fn immediate_and_development_briefs_have_different_winners_inside_one_band() {
        let reading = |level, confidence| Some(RoleReading { level, confidence });
        let reliable = reading(111.2, 0.9);
        let prospect = reading(109.8, 0.79);
        let peak = reading(148.0, 0.63);
        let now = RecruitmentHorizon::Immediate;
        let later = RecruitmentHorizon::Development;
        assert!(now.score(reliable, None) > now.score(prospect, peak));
        assert!(later.score(reliable, None) < later.score(prospect, peak));
        for forecast in [None, reading(109.8, 0.95), reading(148.0, 0.01)] {
            assert!(later.score(reliable, None) > later.score(prospect, forecast));
        }
    }

    #[test]
    fn retain_opinions_about_the_observed_duty_and_weigh_the_minutes() {
        use crate::transfers::scouting::judgement::ScoutView;
        let mut plan = ClubTransferPlan::new();
        let today = d(2026, 7, 24);
        let mut brief = TransferRequest::new(
            1,
            PlayerPositionType::DefenderLeft,
            TransferNeedPriority::Important,
            TransferNeedReason::Replacement,
            100,
            130,
            1_000_000.0,
        );
        brief.duty = TacticalDuty::Attack;
        let visit = |plan: &mut ClubTransferPlan, day, level, minutes, duty| {
            let mut observed = memory(99, level, 0.85, d(2026, 7, day));
            let sample = &mut observed.evidence.as_mut().unwrap().example;
            sample.minutes = Some(minutes);
            sample.position = Some(PlayerPositionType::DefenderLeft);
            plan.remember_observation(observed, Some(5), Some(duty));
        };
        let level = |plan: &ClubTransferPlan, brief: &TransferRequest| {
            ScoutView::for_brief(plan, 99, today, Some(brief))
                .assessed
                .map(|a| a.0)
        };
        for day in 1..=4 {
            visit(&mut plan, day, 90, 90, TacticalDuty::Attack);
        }
        visit(&mut plan, 8, 160, 90, TacticalDuty::Defend);
        assert_eq!(level(&plan, &brief), Some(90));
        brief.duty = TacticalDuty::Defend;
        assert_eq!(level(&plan, &brief), Some(160));
        brief.position = PlayerPositionType::DefenderRight;
        assert_eq!(level(&plan, &brief), None);
        brief.position = PlayerPositionType::DefenderLeft;
        brief.duty = TacticalDuty::Attack;
        visit(&mut plan, 10, 170, 4, TacticalDuty::Attack);
        assert!(level(&plan, &brief).unwrap() < 100);
        for day in 11..=20 {
            visit(&mut plan, day, 160, 90, TacticalDuty::Attack);
        }
        assert!(level(&plan, &brief).unwrap() > 130);
    }

    #[test]
    fn hidden_ability_cannot_change_the_fee_wage_or_promise() {
        use crate::club::transfers::strategy::{ClubTransferStrategy, TransferStrategyContext};
        use crate::shared::{Currency, CurrencyValue};
        use crate::transfers::tests::kit::TestPlayer;
        let day = d(2026, 7, 1);
        let mut player = TestPlayer::new(99).on(day).ability(115).proven().build();
        player.player_attributes.world_reputation = 4000;
        let mut strategy = ClubTransferStrategy::new(2);
        strategy.negotiation.max_overpay_ratio = 1.8;
        let mut ctx = TransferStrategyContext::minimal(day);
        ctx.allocated_budget = 20_000_000.0;
        let mut offer = |hidden| {
            player.player_attributes.current_ability = hidden;
            let offer = strategy.calculate_initial_offer_with_context(
                &player,
                &CurrencyValue::new(7_500_000.0, Currency::Usd),
                &ctx,
            );
            let terms = offer.personal_terms.unwrap();
            (
                offer.base_fee.amount,
                terms.annual_wage,
                terms.signing_bonus,
                terms.agent_fee,
                terms.release_clause_fee,
                terms.squad_status_promise,
            )
        };
        assert_eq!(offer(149), offer(150));
    }

    #[test]
    fn known_player_memory_updates_existing_record() {
        let mut plan = ClubTransferPlan::new();
        plan.remember_known_player(memory(99, 90, 0.4, d(2026, 7, 1)));
        plan.remember_known_player(memory(99, 110, 0.5, d(2026, 7, 8)));

        let known = plan.known_player(99).unwrap();
        assert_eq!(known.player_id, 99);
        assert!(known.assessed_ability > 90);
        assert!(known.confidence > 0.4);
        assert_eq!(known.official_appearances_seen, 2);
        assert_eq!(known.last_seen, d(2026, 7, 8));
    }
}

/// A club's memory of the positions it has shopped for and failed to fill.
#[cfg(test)]
mod need_escalation_tests {
    use super::*;

    struct EscFx;

    impl EscFx {
        fn day(year: i32, month: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(year, month, day).unwrap()
        }

        /// A club that has just watched a centre-forward search die.
        fn plan_after_failures(count: u8, on: NaiveDate) -> ClubTransferPlan {
            let mut plan = ClubTransferPlan::new();
            for _ in 0..count {
                plan.record_unmet_need(
                    PlayerFieldPositionGroup::Forward,
                    &TransferNeedReason::QualityUpgrade,
                    on,
                );
            }
            plan
        }

        fn striker_request() -> TransferRequest {
            TransferRequest::new(
                1,
                PlayerPositionType::Striker,
                TransferNeedPriority::Important,
                TransferNeedReason::QualityUpgrade,
                129,
                142,
                35_000_000.0,
            )
        }
    }

    /// A first attempt escalates by nothing at all — the club has learned
    /// nothing yet, so the brief it raises is the brief the calculus wrote.
    #[test]
    fn a_first_search_is_raised_exactly_as_before() {
        let plain = EscFx::striker_request();
        let escalated = EscFx::striker_request().escalated(NeedEscalation::default());

        assert_eq!(escalated.priority, plain.priority);
        assert_eq!(escalated.min_ability, plain.min_ability);
        assert_eq!(escalated.preferred_age_min, plain.preferred_age_min);
        assert_eq!(escalated.preferred_age_max, plain.preferred_age_max);
        assert!(!escalated.escalation.is_escalated());
    }

    /// The bug: `QualityUpgrade` was raised at `Important` forever, and
    /// `Important` is the tier that dies on an exhausted shortlist. A club
    /// could identify the weakest position in its side, fail to fill it, and
    /// start over from the same brief and the same unreachable names every
    /// window, with nothing recording that it had ever tried.
    #[test]
    fn a_need_the_club_keeps_failing_is_put_to_the_board_as_critical() {
        let day = EscFx::day(2027, 7, 1);
        let once = EscFx::plan_after_failures(1, day).escalation_for(
            PlayerFieldPositionGroup::Forward,
            &TransferNeedReason::QualityUpgrade,
            day,
        );
        let twice = EscFx::plan_after_failures(2, day).escalation_for(
            PlayerFieldPositionGroup::Forward,
            &TransferNeedReason::QualityUpgrade,
            day,
        );

        assert_eq!(
            once.priority(TransferNeedPriority::Important),
            TransferNeedPriority::Important,
            "one unlucky window is not yet a crisis"
        );
        assert_eq!(
            twice.priority(TransferNeedPriority::Important),
            TransferNeedPriority::Critical,
            "two is a club that cannot fill the weakest position in its side"
        );
    }

    /// A club that could not land its first choice widens the brief rather
    /// than repeating it verbatim and losing again.
    #[test]
    fn each_failed_window_widens_the_brief() {
        let mut previous = EscFx::striker_request();
        for failures in 1..=3u8 {
            let escalated = EscFx::striker_request().escalated(NeedEscalation::new(failures));
            assert!(
                escalated.min_ability < previous.min_ability,
                "failure {failures} must lower the asking bar"
            );
            assert!(
                escalated.preferred_age_max >= previous.preferred_age_max
                    && escalated.preferred_age_min <= previous.preferred_age_min,
                "failure {failures} must open the age band"
            );
            previous = escalated;
        }
    }

    /// The retry loop has to terminate: a need the market genuinely cannot
    /// serve stops re-opening once the count tops out, and the memory carries
    /// the urgency into the next window instead of spinning inside this one.
    #[test]
    fn the_retry_loop_terminates() {
        assert!(
            !NeedEscalation::default().reopens_on_exhaustion(),
            "an unescalated Important need still closes on an exhausted list"
        );
        assert!(NeedEscalation::new(1).reopens_on_exhaustion());
        let capped = NeedEscalation::new(u8::MAX);
        assert!(
            !capped.reopens_on_exhaustion(),
            "the count tops out and the search closes"
        );
        assert_eq!(
            capped.priority(TransferNeedPriority::Important),
            TransferNeedPriority::Critical,
            "…while staying as urgent as it ever was"
        );
    }

    /// A need that went unfilled two seasons ago is not the same live problem
    /// as one that went unfilled in January.
    #[test]
    fn the_memory_of_a_failure_fades() {
        let failed = EscFx::day(2026, 7, 1);
        let plan = EscFx::plan_after_failures(2, failed);

        let fresh = plan.escalation_for(
            PlayerFieldPositionGroup::Forward,
            &TransferNeedReason::QualityUpgrade,
            failed,
        );
        assert_eq!(fresh.failures(), 2);

        let much_later = plan.escalation_for(
            PlayerFieldPositionGroup::Forward,
            &TransferNeedReason::QualityUpgrade,
            EscFx::day(2029, 7, 1),
        );
        assert_eq!(
            much_later.failures(),
            0,
            "three years on, the club is not still smarting about it"
        );
    }

    /// Signing somebody ends the search, and the memory of failing at it.
    #[test]
    fn filling_the_position_clears_the_memory() {
        let day = EscFx::day(2027, 7, 1);
        let mut plan = EscFx::plan_after_failures(2, day);
        plan.clear_unmet_need(PlayerFieldPositionGroup::Forward);

        assert_eq!(
            plan.escalation_for(
                PlayerFieldPositionGroup::Forward,
                &TransferNeedReason::QualityUpgrade,
                day,
            )
            .failures(),
            0
        );
    }

    /// The memory is per position and per motive: failing to sign a striker
    /// says nothing about the club's search for a goalkeeper.
    #[test]
    fn the_memory_is_scoped_to_the_position_and_the_motive() {
        let day = EscFx::day(2027, 7, 1);
        let plan = EscFx::plan_after_failures(2, day);

        assert_eq!(
            plan.escalation_for(
                PlayerFieldPositionGroup::Goalkeeper,
                &TransferNeedReason::QualityUpgrade,
                day,
            )
            .failures(),
            0
        );
        assert_eq!(
            plan.escalation_for(
                PlayerFieldPositionGroup::Forward,
                &TransferNeedReason::DepthCover,
                day,
            )
            .failures(),
            0
        );
    }

    /// A need raised for a whole year must survive the window reset — it is
    /// exactly the thing the club should walk into January still carrying.
    #[test]
    fn the_memory_survives_the_window_reset() {
        let day = EscFx::day(2027, 7, 1);
        let mut plan = EscFx::plan_after_failures(2, day);
        plan.reset_for_window();

        assert_eq!(
            plan.escalation_for(
                PlayerFieldPositionGroup::Forward,
                &TransferNeedReason::QualityUpgrade,
                day,
            )
            .failures(),
            2,
            "the requests go; what the club learned from them does not"
        );
    }
}

/// Folding dead searches into the club's memory.
#[cfg(test)]
mod failed_search_harvest_tests {
    use super::*;

    struct HarvestFx;

    impl HarvestFx {
        fn day() -> NaiveDate {
            NaiveDate::from_ymd_opt(2027, 7, 1).unwrap()
        }

        /// A plan carrying one centre-forward search that died unfilled.
        fn plan_with_a_dead_striker_search() -> ClubTransferPlan {
            let mut plan = ClubTransferPlan::new();
            let mut request = TransferRequest::new(
                1,
                PlayerPositionType::Striker,
                TransferNeedPriority::Important,
                TransferNeedReason::QualityUpgrade,
                129,
                142,
                35_000_000.0,
            );
            request.status = TransferRequestStatus::Abandoned;
            plan.transfer_requests.push(request);
            plan
        }

        fn striker_failures(plan: &ClubTransferPlan) -> u8 {
            plan.escalation_for(
                PlayerFieldPositionGroup::Forward,
                &TransferNeedReason::QualityUpgrade,
                Self::day(),
            )
            .failures()
        }
    }

    #[test]
    fn a_dead_search_is_counted_once_however_often_the_club_meets() {
        let mut plan = HarvestFx::plan_with_a_dead_striker_search();

        assert_eq!(plan.harvest_failed_searches(HarvestFx::day()), 1);
        assert_eq!(HarvestFx::striker_failures(&plan), 1);

        // The weekly evaluation runs again, and again, over the same dead row.
        for _ in 0..5 {
            assert_eq!(
                plan.harvest_failed_searches(HarvestFx::day()),
                0,
                "the same failure must not compound every time the club meets"
            );
        }
        assert_eq!(HarvestFx::striker_failures(&plan), 1);
    }

    /// The row is the club's own record of what it tried; the recruitment page
    /// shows it, so harvesting must mark rather than remove.
    #[test]
    fn harvesting_leaves_the_abandoned_row_visible() {
        let mut plan = HarvestFx::plan_with_a_dead_striker_search();
        plan.harvest_failed_searches(HarvestFx::day());

        let row = plan
            .transfer_requests
            .iter()
            .find(|r| r.id == 1)
            .expect("the abandoned request must still be on the plan");
        assert_eq!(row.status, TransferRequestStatus::Abandoned);
        assert!(row.escalation_recorded);
    }

    /// A live search is not a failed one.
    #[test]
    fn only_dead_searches_are_counted() {
        let mut plan = HarvestFx::plan_with_a_dead_striker_search();
        for status in [
            TransferRequestStatus::Pending,
            TransferRequestStatus::ScoutingActive,
            TransferRequestStatus::Shortlisted,
            TransferRequestStatus::Negotiating,
            TransferRequestStatus::Fulfilled,
        ] {
            plan.transfer_requests[0].status = status;
            plan.transfer_requests[0].escalation_recorded = false;
            assert_eq!(
                plan.harvest_failed_searches(HarvestFx::day()),
                0,
                "a search that is still alive (or was filled) is not a failure"
            );
        }
        assert_eq!(HarvestFx::striker_failures(&plan), 0);
    }

    /// Emergency free-agent depth requests are a different machine — they carry
    /// no budget and no scouting intent, and must not drive escalation.
    #[test]
    fn emergency_depth_requests_do_not_escalate() {
        let mut plan = HarvestFx::plan_with_a_dead_striker_search();
        plan.transfer_requests[0].source = TransferRequestSource::EmergencyFreeAgentDepth;

        assert_eq!(plan.harvest_failed_searches(HarvestFx::day()), 0);
        assert_eq!(HarvestFx::striker_failures(&plan), 0);
    }

    /// Two failed windows at the same position is what promotes the search.
    #[test]
    fn successive_dead_searches_accumulate() {
        let mut plan = HarvestFx::plan_with_a_dead_striker_search();
        plan.harvest_failed_searches(HarvestFx::day());

        // A fresh window raises the need again, and it dies again.
        let mut second = TransferRequest::new(
            2,
            PlayerPositionType::Striker,
            TransferNeedPriority::Important,
            TransferNeedReason::QualityUpgrade,
            129,
            142,
            35_000_000.0,
        );
        second.status = TransferRequestStatus::Abandoned;
        plan.transfer_requests.push(second);

        assert_eq!(plan.harvest_failed_searches(HarvestFx::day()), 1);
        assert_eq!(HarvestFx::striker_failures(&plan), 2);
        assert_eq!(
            plan.escalation_for(
                PlayerFieldPositionGroup::Forward,
                &TransferNeedReason::QualityUpgrade,
                HarvestFx::day(),
            )
            .priority(TransferNeedPriority::Important),
            TransferNeedPriority::Critical,
            "two windows short of a centre-forward is a board matter"
        );
    }
}

#[cfg(test)]
mod loan_standoff_tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    /// Moving for a target takes him off the club's own board for a while.
    /// Without this the next scan re-ran the same decision against the same
    /// market and approached him again, week after week.
    #[test]
    fn an_approach_bars_the_target_for_a_while() {
        let mut plan = ClubTransferPlan::new();
        let day = d(2026, 7, 6);
        assert!(!plan.is_loan_approach_barred(500, day));

        plan.record_loan_approach(500, day);
        assert!(plan.is_loan_approach_barred(500, day));
        assert!(
            plan.is_loan_approach_barred(500, day + Duration::days(6)),
            "a week later he must still be off the board"
        );
        assert!(
            !plan.is_loan_approach_barred(501, day),
            "the bar is per target, not blanket"
        );
    }

    /// The standoff must expire — a target is never blacklisted for good.
    #[test]
    fn the_standoff_lapses() {
        let mut plan = ClubTransferPlan::new();
        let day = d(2026, 7, 6);
        plan.record_loan_approach(500, day);
        assert!(!plan.is_loan_approach_barred(500, day + Duration::days(150)));
    }

    /// Coming back for the same name repeatedly pushes the next look further
    /// out, so a fruitless pursuit fades instead of cycling. The tally has to
    /// survive the pruning that clears the expired deadline, which is what
    /// makes the escalation reachable at all.
    #[test]
    fn repeat_approaches_escalate_across_a_prune() {
        let mut plan = ClubTransferPlan::new();
        let first_day = d(2026, 7, 6);
        plan.record_loan_approach(500, first_day);
        let first_span = (plan.loan_approach_standoffs[0].until - first_day).num_days();

        // Let it lapse, then run the daily prune the scan performs.
        let second_day = first_day + Duration::days(first_span + 1);
        plan.prune_rejected(second_day);
        assert_eq!(
            plan.loan_approach_standoffs.len(),
            1,
            "the lapsed row must be kept so the tally survives"
        );
        assert!(!plan.is_loan_approach_barred(500, second_day));

        plan.record_loan_approach(500, second_day);
        let second_span = (plan.loan_approach_standoffs[0].until - second_day).num_days();
        assert!(
            second_span > first_span,
            "second approach should stand off longer: {second_span} vs {first_span}"
        );
        assert_eq!(plan.loan_approach_standoffs[0].approaches, 2);
    }

    /// …but the club does eventually forget, or a player approached once in
    /// 2026 would still be escalating in 2030.
    #[test]
    fn a_long_lapsed_standoff_is_forgotten() {
        let mut plan = ClubTransferPlan::new();
        let day = d(2026, 7, 6);
        plan.record_loan_approach(500, day);
        plan.prune_rejected(day + Duration::days(400));
        assert!(plan.loan_approach_standoffs.is_empty());
    }

    /// Placements decay so last season's loanee doesn't block this season's
    /// pathway forever.
    #[test]
    fn placements_age_out() {
        let mut plan = ClubTransferPlan::new();
        let day = d(2026, 7, 6);
        plan.record_loan_placement(77, day);
        plan.prune_rejected(day + Duration::days(10));
        assert_eq!(plan.loan_placements.len(), 1);
        plan.prune_rejected(day + Duration::days(400));
        assert!(plan.loan_placements.is_empty());
    }
}

#[cfg(test)]
mod free_agent_terms_tests {
    use super::*;

    fn request(reason: TransferNeedReason, min_ability: u8, min_gain: i16) -> TransferRequest {
        let mut r = TransferRequest::new(
            1,
            PlayerPositionType::Goalkeeper,
            TransferNeedPriority::Important,
            reason,
            min_ability,
            min_ability.saturating_add(5),
            0.0,
        );
        r.min_gain = min_gain;
        r
    }

    #[test]
    fn an_upgrade_floor_takes_no_zero_fee_discount() {
        let upgrade = request(TransferNeedReason::QualityUpgrade, 120, 4);
        assert_eq!(upgrade.free_agent_floor(5), 120);
        assert!(
            !upgrade.admits(117, 5),
            "below the incumbent is not an upgrade"
        );
        assert!(upgrade.admits(120, 5));
    }

    #[test]
    fn a_cover_floor_takes_the_zero_fee_discount() {
        let cover = request(TransferNeedReason::DepthCover, 120, 0);
        assert_eq!(cover.free_agent_floor(5), 115);
        assert!(cover.admits(116, 5));
    }

    #[test]
    fn a_birthday_changes_the_preference_gradually() {
        let heir = request(TransferNeedReason::SuccessionPlanning, 100, 0);
        let (lo, hi) = (heir.preferred_age_min, heir.preferred_age_max);
        assert_eq!(heir.age_preference(lo), heir.age_preference(hi));
        assert!((0.9..1.0).contains(&heir.age_preference(hi + 1)));
        assert_eq!(heir.age_preference(lo - 1), heir.age_preference(hi + 1));
        assert!(heir.admits(130, 5));
    }
}
