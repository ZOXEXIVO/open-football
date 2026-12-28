#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

use std::thread::available_parallelism;
pub(crate) mod awards;
pub mod calendar;
pub mod club;
pub mod competitions;
pub mod config;
pub mod context;
pub mod continent;
pub mod country;
pub mod league;
pub mod r#match;
pub(crate) mod news;
pub mod shared;
pub mod system;
pub mod transfers;
pub mod utils;
pub mod world;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

pub use competitions::*;
pub use config::SimulatorConfig;
pub use continent::national::world::EmergencyCallupMetrics;
pub use continent::national::{
    CompetitionPhase, CompetitionScope, FixtureResult, GroupFixture, GroupStanding,
    KnockoutBracket, KnockoutFixture, KnockoutResult, KnockoutRound, NationalCompetitionConfig,
    NationalCompetitionFixture, NationalCompetitionPhase, NationalTeamCompetition,
    NationalTeamCompetitions, QualifyingConfig, QualifyingGroup, QualifyingPosition,
    QualifyingZoneConfig, ScheduleConfig, ScheduleDate, TournamentConfig,
};
// Namespace conflicting CompetitionType enums
// Country's CompetitionType is for continental competitions (ChampionsLeague, etc.)
pub use country::CompetitionType as ContinentalCompetitionType;
pub use country::{
    CallUpReason, CallUpWindowType, Country, CountryContext, CountryEconomicFactors,
    CountryGeneratorData, CountryPricing, CountryRegulations, CountryResult, CountrySettings,
    InternationalCalendar, InternationalCompetition, InternationalWindow, MediaCoverage,
    MediaStory, NationalCallupConstraints, NationalEligibilityIssue, NationalMatchImportance,
    NationalSelectionPolicy, NationalSquadPlayer, NationalSquadStage, NationalTeam,
    NationalTeamFixture, NationalTeamLevel, NationalTeamMatchResult, NationalTeamStaffMember,
    NationalTeamStaffRole, NationalTournamentRequirements, PeopleNameGeneratorData,
    SkinColorDistribution, SquadPick, StoryType,
};
pub use nalgebra::*;
pub use utils::*;
pub use world::*;

// Re-export club items
pub use club::{
    AcademyGenerationContext,
    AcademyIntakeState,
    AcceptContractHandler,
    Achievement,
    AchievementType,
    AgePreference,
    AwardReputationInput,
    AwardReputationKind,
    AwardTimelineEntry,
    BigMatchDecision,
    BigMatchKind,
    BigMatchSelectionContext,
    BoardResponsibility,
    CONDITION_MAX_VALUE,
    CareerDesireEventContext,
    CareerDesireEvidence,
    CareerDesireKind,
    CareerStageEventContext,
    CareerStageEventKind,
    CareerStageEvidence,
    ChangeType,
    ChemistryFactors,
    ClauseWindfallKind,
    // Club itself
    Club,
    ClubAffair,
    ClubAffairEntry,
    ClubAffairLog,
    ClubBoard,
    ClubColors,
    ClubContext,
    ClubDirectionContext,
    ClubDirectionEvidence,
    ClubDirectionKind,
    ClubFacilities,
    ClubFinanceResult,
    // Finance exports
    ClubFinances,
    ClubFinancialBalance,
    ClubFinancialBalanceHistory,
    ClubLevelAnchor,
    ClubMood,
    ClubPhilosophy,
    ClubResult,
    ClubSponsorship,
    ClubSponsorshipContract,
    // Status & mood
    ClubStatus,
    // Transfers exports
    ClubTransferStrategy,
    CoachFocus,
    CoachingPhilosophy,
    CoachingStyle,
    CompetitionStatistics,
    ConflictInfo,
    ConflictLocation,
    ConflictSeverity,
    ConflictType,
    ContractBonus,
    ContractBonusType,
    ContractClause,
    ContractClauseType,
    ContractEventContext,
    ContractEventEvidence,
    ContractEventKind,
    ContractRenewalResponsibility,
    ContractType,
    DomesticCupOverride,
    FacilityLevel,
    FacilityQuality,
    FormationFamiliarity,
    Goalkeeping,
    HappinessEvent,
    HappinessEventCause,
    HappinessEventChangeKind,
    HappinessEventContext,
    HappinessEventEvidence,
    HappinessEventFollowUp,
    HappinessEventScope,
    HappinessEventSeverity,
    HappinessEventType,
    HappinessFactors,
    HealthIssue,
    IncomingTransfersResponsibility,
    IndividualTrainingPlan,
    InfluenceLevel,
    InjuryRecoveryEventContext,
    InjuryRecoveryEvidence,
    InjuryRecoveryStage,
    InjurySeverity,
    InjuryType,
    InternationalStatistics,
    Language,
    LeadershipEventContext,
    LeadershipEventKind,
    LifeSimulationDesireContext,
    LifeSimulationDesireKind,
    LifeSimulationSeverity,
    LifeSimulationTrigger,
    LiveCupSlice,
    LoanConcernReason,
    LoanDevelopmentConcernReason,
    LoanEventContext,
    LoanEventKind,
    LoanSpellRecord,
    LoanSpellVerdict,
    ManagerCriticismReason,
    ManagerInteractionEventContext,
    ManagerInteractionTone,
    ManagerInteractionTopic,
    ManagerTalkResult,
    ManagerTalkType,
    MatchExperienceBackground,
    MatchHistory,
    MatchHistoryItem,
    MatchOutcome,
    MatchPerformanceEventContext,
    MatchPerformanceEvidence,
    MatchPerformanceKind,
    MatchResultInfo,
    MatchSelectionContext,
    MatchTacticType,
    MediaFanEventContext,
    MediaFanEventKind,
    MediaFanSource,
    Mental,
    MentalFocusType,
    MentorshipType,
    NationalTeamEventContext,
    NationalTeamEventKind,
    NegativeHappiness,
    NegotiationPolicy,
    NewSigningThreatContext,
    NewSigningThreatReason,
    OutgoingTransfersResponsibility,
    PathwayStage,
    PeriodizationPhase,
    // Person exports
    Person,
    PersonAttributes,
    PersonBehaviour,
    PersonBehaviourState,
    PersonalAdaptationEventContext,
    PersonalAdaptationKind,
    Physical,
    PhysicalFocusType,
    // Player exports
    Player,
    PlayerAcceptance,
    PlayerAttributes,
    PlayerAwardsCount,
    PlayerBehaviourResult,
    PlayerBuilder,
    PlayerClubContract,
    PlayerCollection,
    PlayerCollectionResult,
    PlayerCompetitionStatsRow,
    PlayerContractProposal,
    PlayerContractResult,
    PlayerDecision,
    PlayerDecisionHistory,
    PlayerFieldPositionGroup,
    PlayerFoots,
    PlayerGenerator,
    PlayerGrowth,
    PlayerHappiness,
    PlayerHistoryRow,
    PlayerHistoryRowBreakdown,
    PlayerHistorySeason,
    PlayerHistoryTable,
    PlayerIdSequence,

    PlayerLanguage,
    PlayerLiveStatsInput,
    PlayerMailbox,
    PlayerMailboxResult,
    PlayerMessage,
    PlayerMessageType,
    PlayerPlan,
    PlayerPlanRole,
    PlayerPosition,
    PlayerPositionType,
    PlayerPositions,
    PlayerPreferredFoot,
    PlayerRelation,
    PlayerRelationshipChangeResult,
    PlayerResult,
    PlayerSkills,
    PlayerSquadStatus,
    PlayerStatCompetitionKind,
    PlayerStatLedgerEntry,
    PlayerStatistics,
    PlayerStatisticsHistory,
    PlayerStatisticsHistoryItem,
    PlayerStatisticsProjection,
    PlayerStatus,
    PlayerStatusType,
    PlayerTraining,
    PlayerTrainingHistory,
    PlayerTrainingResult,
    PlayerTransferStatus,
    PlayerValueCalculator,
    PositionCoverage,
    PositionWeights,
    PositiveHappiness,
    PrivateTalkReason,
    PrivateTalkRequestContext,
    ProcessContractHandler,
    PromiseKind,
    RecognitionEventContext,
    RecognitionEventKind,
    RecruitmentPolicy,
    RecruitmentResponsibility,
    RegionFamiliarity,
    RegulationEventContext,
    RegulationOutcomeKind,
    RegulationSlotKind,
    // Relations exports
    Relations,
    RelationshipChange,
    RelationshipEvent,
    ReputationLevel,
    ReputationRequirements,
    ReputationStanding,
    ReputationTrend,
    ResignationReason,
    RetirementReason,
    RivalThreatResponse,
    RoleFamiliarity,
    RoleLevels,
    RoleStatusEventContext,
    RoleStatusKind,
    RotationPreference,
    ScoutingResponsibility,
    SeasonOutcomeContext,
    SeasonOutcomeKind,
    SecondaryTeamStatistics,
    SelectionComparison,
    SelectionDecisionScope,
    SelectionOmissionReason,
    SelectionRole,
    SelectionScoreFactor,
    SellOnObligation,
    SkillType,
    SpecialInstruction,
    SponsorPerformance,
    SponsorRenewalContext,
    // Staff exports
    Staff,
    StaffAttributes,
    StaffClubContract,
    StaffCoaching,
    StaffCollection,
    StaffCollectionResult,
    StaffContractResult,
    StaffDataAnalysis,
    StaffEvent,
    StaffEventType,
    StaffGoalkeeperCoaching,
    StaffKnowledge,
    StaffLicenseType,
    StaffMedical,
    StaffMental,
    StaffPerformance,
    StaffPosition,
    StaffRelation,
    StaffResponsibility,
    StaffResult,
    StaffStatus,
    StaffStub,
    StaffTrainingResult,
    StaffTrainingSession,
    StatusData,
    SubstitutionFrustrationContext,
    SubstitutionFrustrationKind,
    SupportEventContext,
    SupportMatchPhase,
    SupportSetting,
    SupportSource,
    SupportTone,
    SupportTrigger,
    TACTICS_POSITIONS,
    TacticSelectionReason,
    TacticalFocus,
    TacticalStyle,
    Tactics,
    TacticsSelector,
    // Team exports
    Team,
    TeamBehaviour,
    TeamBehaviourResult,
    TeamBuilder,
    TeamCollection,
    TeamCompetitionType,
    TeamContext,
    TeamInfo,
    TeamReputation,
    TeamResult,
    TeamTraining,
    TeamTrainingResult,
    TeamType,
    TeammateConflictContext,
    TeammateConflictReason,
    Technical,
    TechnicalFocusType,
    TrainingEffects,
    // Phase 1-11: structured event-context payloads
    TrainingEventContext,
    TrainingEventEvidence,
    TrainingEventReason,
    TrainingFacilities,
    TrainingFocus,
    TrainingIntensity,
    TrainingIntensityPreference,
    TrainingRecord,
    TrainingResponsibility,
    TrainingSchedule,
    TrainingSession,
    TrainingType,
    TransferInterestContext,
    TransferInterestEvidence,
    TransferInterestKind,
    TransferInterestReaction,
    TransferInterestSource,
    TransferInterestStage,
    TransferItem,
    TransferSportingFit,
    TransferStrategyContext,
    Transfers,
    TrophyEventContext,
    TrophyKind,
    WageCalculator,
    WeeklyTrainingPlan,
    // Modules
    academy,
    behaviour,
    board,
    collection,
    handlers,
    matches,
    mood,
    player_attributes_mod,
    player_builder_mod,
    player_contract_mod,
    reputation,
    staff_attributes_mod,
    staff_contract_mod,
    tactics,
    team_builder_mod,
    team_context,
    team_training_mod,
    team_transfers_mod,
    transfers as club_transfers,
};

// Re-export shot-gate diagnostic counters for the dev stats harness.
// Only compiled with the `match-logs` feature.
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::arrival_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::assist_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::diagnostics::block_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::diagnostics::delivery_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::diagnostics::lane_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::flight_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::frame_trace;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::goal_kick_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::knock_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::ownership::reception_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::stall::dead_ball_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::strike_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::ball::ball::teleport;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::engine::heatmap as heatmap_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::engine::shot_gate_stats;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::engine::spacing as spacing_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::engine::stuck_exit_stats;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::engine::tackle_stats;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::player::events::gk_claim::gk_claim_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::player::events::players::key_pass_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::player::events::players::save_accounting_stats;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::player::events::players::shot_accuracy_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::player::strategies::processor::chase_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::engine::psychology::lapse::lapse_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::midfielders::states::shared::onball_diag as mid_onball_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::diagnostics::defender_census;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::diagnostics::forward_census;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::diagnostics::keeper_census;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::diagnostics::midfielder_census;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::diagnostics::motion_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::strategies::players::ops::forward_shot_decision::helper_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::strategies::players::ops::forward_shot_decision::mid_run_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::strategies::players::ops::forward_shot_decision::time_band_diag;
#[cfg(feature = "match-logs")]
pub use crate::r#match::player::waypoints::census as waypoint_census;

static STORE_MATCH_EVENTS_MODE: AtomicBool = AtomicBool::new(MatchRuntime::FULL_MATCH_PROFILE);
static MATCH_RECORDINGS_MODE: AtomicBool = AtomicBool::new(MatchRuntime::FULL_MATCH_PROFILE);
/// Defaults to `Full`, so anything that plays a match without going through
/// `settings.rs` — `.dev/match`, the calibration harness, every test — keeps
/// the whole recording. The game narrows it at startup.
static MATCH_RECORDING_SCOPE: AtomicU8 = AtomicU8::new(0);
static MATCH_STORE_MAX_THREADS: AtomicUsize = AtomicUsize::new(4);
static MATCH_ENGINE_POOL: OnceLock<r#match::MatchPlayEnginePool> = OnceLock::new();

/// Process-global match-engine runtime configuration and the shared engine
/// pool. The web crate flips these flags at startup (see `settings.rs`) and
/// the engine/orchestrator read them back; grouping them behind one facade
/// keeps the otherwise-scattered statics discoverable.
pub struct MatchRuntime;

impl MatchRuntime {
    /// The analysis build keeps the whole replay, including player states.
    pub const FULL_MATCH_PROFILE: bool = cfg!(profile_match);

    pub fn set_events_mode(enabled: bool) {
        STORE_MATCH_EVENTS_MODE.store(enabled, Ordering::SeqCst);
    }

    pub fn events_mode() -> bool {
        STORE_MATCH_EVENTS_MODE.load(Ordering::SeqCst)
    }

    pub fn set_recordings_mode(enabled: bool) {
        MATCH_RECORDINGS_MODE.store(enabled, Ordering::SeqCst);
    }

    pub fn recordings_mode() -> bool {
        MATCH_RECORDINGS_MODE.load(Ordering::SeqCst)
    }

    /// How much of each recorded match to keep. See
    /// [`r#match::RecordingScope`].
    pub fn set_recording_scope(scope: r#match::RecordingScope) {
        MATCH_RECORDING_SCOPE.store(scope.as_u8(), Ordering::SeqCst);
    }

    pub fn recording_scope() -> r#match::RecordingScope {
        r#match::RecordingScope::from_u8(MATCH_RECORDING_SCOPE.load(Ordering::SeqCst))
    }

    pub fn set_store_max_threads(n: usize) {
        MATCH_STORE_MAX_THREADS.store(n, Ordering::SeqCst);
    }

    pub fn store_max_threads() -> usize {
        MATCH_STORE_MAX_THREADS.load(Ordering::SeqCst)
    }

    /// Eagerly build the shared engine pool with a fixed worker count.
    /// No-op if the pool was already initialised.
    pub fn init_engine_pool(num_threads: usize) {
        MATCH_ENGINE_POOL.get_or_init(|| r#match::MatchPlayEnginePool::new(num_threads));
    }

    /// Borrow the shared engine pool, lazily initialising it sized to the
    /// available parallelism if `init_engine_pool` was never called.
    pub fn engine_pool() -> &'static r#match::MatchPlayEnginePool {
        MATCH_ENGINE_POOL.get_or_init(|| {
            let cpus = available_parallelism().map(|n| n.get()).unwrap_or(4);
            r#match::MatchPlayEnginePool::new(cpus)
        })
    }
}
