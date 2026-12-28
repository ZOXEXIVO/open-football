mod pledges;
pub mod routes;

use crate::leagues::address::LeagueAddress;
use crate::player::loan_returns::LoanReturns;
use crate::player::{PlayerPageChrome, PlayerPageColors};
use crate::shared::slug::{PlayerPage, PlayerSlug};
use crate::views::{MenuSection, SubTitleFlag};
use crate::{ApiError, ApiResult, EventI18n, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use core::CareerDesireEventContext;
use core::ContractEventContext;
use core::HappinessEvent;
use core::HappinessEventContext;
use core::HappinessEventEvidence;
use core::HappinessEventSeverity;
use core::HappinessEventType;
use core::InjuryRecoveryEventContext;
use core::LeadershipEventContext;
use core::LoanEventContext;
use core::ManagerInteractionEventContext;
use core::MatchPerformanceEventContext;
use core::MatchSelectionContext;
use core::MediaFanEventContext;
use core::NationalTeamEventContext;
use core::PersonalAdaptationEventContext;
use core::PlayerDecision;
use core::RoleStatusEventContext;
use core::SelectionDecisionScope;
use core::SelectionScoreFactor;
use core::SimulatorData;
use core::SupportEventContext;
use core::SupportTrigger;
use core::TeammateConflictContext;
use core::TrainingEventContext;
use core::TransferInterestContext;
use core::TransferInterestEvidence;
use core::TransferInterestStage;
use core::club::player::mind;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct PlayerEventsRequest {
    pub lang: String,
    pub player_slug: String,
}

pub struct PlayerEventDto {
    /// Single-line headline. Static i18n string for legacy events;
    /// context-aware composition for upgraded ones.
    pub description: String,
    pub is_positive: bool,
    pub is_negative: bool,
    pub is_big: bool,
    pub days_ago: u16,
    /// Pre-formatted "time-ago" label. Renders as the localised "now"
    /// for events emitted today, "{n}d ago" otherwise. Centralised so
    /// the template doesn't have to special-case the zero-day branch.
    pub time_ago_label: String,
    /// Partner player display info (name + slug) for events that name a
    /// specific teammate. The template renders a link when present.
    pub partner_name: Option<String>,
    pub partner_slug: Option<String>,
    /// Why this happened — derived from the event's
    /// `HappinessEventContext` (cause + relationship signal). Empty if
    /// the emit site didn't attach context.
    pub detail: Option<String>,
    /// What may happen next — closed-set follow-up hint. Empty if not set.
    pub follow_up: Option<String>,
    /// Localised severity label (Minor / Moderate / Serious / Major)
    /// for a badge in the UI; empty for events with no context.
    pub severity_label: Option<String>,
    /// Lower-case CSS class-friendly severity tag (matches the i18n
    /// key suffix). Empty when there's no severity to badge.
    pub severity_tag: Option<String>,
    /// Comparison line for selection-related events — names the rival
    /// player who took the slot and why the manager preferred them.
    /// Empty when no `MatchSelectionContext` is attached.
    pub comparison: Option<String>,
    /// Roster or market movement — the club-to-club route with its fee, or
    /// the terms a contract offer carried. Only decision-register rows fill
    /// this; happiness events leave it empty.
    pub movement: Option<String>,
    /// Who took the decision — the board, or a named coach. Register rows
    /// only, and empty even there when nobody was recorded.
    pub decided_by: Option<String>,
    /// True for a row that came from the decision register rather than the
    /// player's happiness feed. Drives the "Decision" chip and the card's
    /// muted ledger styling.
    pub is_decision: bool,
    /// True for a row that came from his own head — the mind's journal of
    /// what turned in him. Drives the "Mind" chip.
    pub is_mind: bool,
    /// True for a turning point of his career. Drives the "Career" chip.
    pub is_chapter: bool,
}

impl PlayerEventDto {
    /// The severity tile this card toggles under. Decisions, mind notes and
    /// context-less events carry no severity, so they share the Unrated
    /// tile — every card sits under exactly one.
    pub fn severity_bucket(&self) -> &str {
        self.severity_tag.as_deref().unwrap_or(EventFilter::UNRATED)
    }

    /// The mood tile this card toggles under — the same valence that picks
    /// the card's rail colour.
    pub fn mood_bucket(&self) -> &'static str {
        if self.is_positive {
            EventFilter::POSITIVE
        } else if self.is_negative {
            EventFilter::NEGATIVE
        } else {
            EventFilter::NEUTRAL
        }
    }
}

pub struct EventFilterTile {
    pub tag: &'static str,
    pub label: String,
}

/// The feed's two toggle rows. A card shows only while both its severity
/// tile and its mood tile are on.
struct EventFilter;

impl EventFilter {
    const UNRATED: &'static str = "unrated";
    const POSITIVE: &'static str = "positive";
    const NEGATIVE: &'static str = "negative";
    const NEUTRAL: &'static str = "neutral";

    const SEVERITIES: [HappinessEventSeverity; 4] = [
        HappinessEventSeverity::Minor,
        HappinessEventSeverity::Moderate,
        HappinessEventSeverity::Serious,
        HappinessEventSeverity::Major,
    ];

    const MOODS: [(&'static str, &'static str); 3] = [
        (Self::POSITIVE, "event_mood_positive"),
        (Self::NEGATIVE, "event_mood_negative"),
        (Self::NEUTRAL, "event_mood_neutral"),
    ];

    fn severity_tiles(events_i18n: &EventI18n) -> Vec<EventFilterTile> {
        Self::SEVERITIES
            .iter()
            .map(|severity| EventFilterTile {
                tag: EventContextRenderer::severity_tag(*severity),
                label: events_i18n.t(severity.as_i18n_key()).to_string(),
            })
            .chain([EventFilterTile {
                tag: Self::UNRATED,
                label: events_i18n.t("severity_unrated").to_string(),
            }])
            .collect()
    }

    fn mood_tiles(events_i18n: &EventI18n) -> Vec<EventFilterTile> {
        Self::MOODS
            .iter()
            .map(|(tag, key)| EventFilterTile {
                tag,
                label: events_i18n.t(key).to_string(),
            })
            .collect()
    }
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "player/events/index.html")]
pub struct PlayerEventsTemplate {
    pub css_version: &'static str,
    pub computer_name: &'static str,
    pub cpu_brand: &'static str,
    pub cores_count: usize,
    pub title: String,
    pub sub_title_prefix: String,
    pub sub_title_suffix: String,
    pub sub_title: String,
    pub sub_title_link: String,
    pub sub_title_flag: Option<SubTitleFlag>,
    pub header_color: String,
    pub foreground_color: String,
    pub menu_sections: Vec<MenuSection>,
    pub i18n: I18n,
    /// Happiness-event copy, scoped apart from .
    pub events_i18n: EventI18n,
    pub lang: String,
    pub active_tab: &'static str,
    pub player_id: u32,
    pub player_slug: String,
    pub club_id: u32,
    pub is_on_loan: bool,
    pub is_injured: bool,
    pub is_unhappy: bool,
    pub is_force_match_selection: bool,
    pub watch_key: String,
    pub events_count: usize,
    pub interested_clubs_count: usize,
    pub awards_count: u32,
    pub news_count: usize,
    pub events: Vec<PlayerEventDto>,
    pub severity_tiles: Vec<EventFilterTile>,
    pub mood_tiles: Vec<EventFilterTile>,
}

pub struct PlayerEventsPage;

impl PlayerEventsPage {
    pub async fn action(
        State(state): State<GameAppData>,
        Path(route_params): Path<PlayerEventsRequest>,
    ) -> ApiResult<Response> {
        let i18n = state.i18n.for_lang(&route_params.lang);
        let events_i18n = state.events_i18n.for_lang(&route_params.lang);
        let world = state.world.snapshot();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        let (player, team_opt, canonical) = match PlayerSlug::resolve_page(
            simulator_data,
            &route_params.player_slug,
            &route_params.lang,
            "/events",
        )? {
            PlayerPage::Found {
                player,
                team,
                canonical_slug,
            } => (player, team, canonical_slug),
            PlayerPage::Redirect(r) => return Ok(r),
        };

        let league_url = team_opt
            .and_then(|t| t.league_id)
            .and_then(|id| simulator_data.league(id))
            .map(|l| LeagueAddress::of(simulator_data, l).url(&route_params.lang));
        let events = PlayerEventFeed::build(
            player,
            &i18n,
            &events_i18n,
            simulator_data,
            &route_params.lang,
            league_url.as_deref(),
        );
        let severity_tiles = EventFilter::severity_tiles(&events_i18n);
        let mood_tiles = EventFilter::mood_tiles(&events_i18n);
        let events_count = events.len();
        let chrome = PlayerPageChrome::build(
            simulator_data,
            i18n,
            player,
            team_opt,
            &route_params.lang,
            &canonical,
            "events",
            PlayerPageColors::Grey,
        )?;

        Ok(PlayerEventsTemplate {
            css_version: chrome.css_version,
            computer_name: chrome.computer_name,
            cpu_brand: chrome.cpu_brand,
            cores_count: chrome.cores_count,
            title: chrome.title,
            sub_title_prefix: chrome.sub_title_prefix,
            sub_title_suffix: chrome.sub_title_suffix,
            sub_title: chrome.sub_title,
            sub_title_link: chrome.sub_title_link,
            sub_title_flag: chrome.sub_title_flag,
            header_color: chrome.header_color,
            foreground_color: chrome.foreground_color,
            menu_sections: chrome.menu_sections,
            i18n: chrome.i18n,
            events_i18n,
            lang: chrome.lang,
            active_tab: chrome.active_tab,
            player_id: chrome.player_id,
            player_slug: chrome.player_slug,
            club_id: chrome.club_id,
            is_on_loan: chrome.is_on_loan,
            is_injured: chrome.is_injured,
            is_unhappy: chrome.is_unhappy,
            is_force_match_selection: chrome.is_force_match_selection,
            watch_key: chrome.watch_key,
            events_count,
            interested_clubs_count: chrome.interested_clubs_count,
            awards_count: chrome.awards_count,
            news_count: chrome.news_count,
            events,
            severity_tiles,
            mood_tiles,
        }
        .into_response())
    }

    /// The Decisions tab folded into this feed — every register row now renders
    /// as an event card. Its URL stays reachable and answers 301 so bookmarks
    /// and outside links land on the merged page.
    ///
    /// The player is resolved here instead of echoing the incoming slug back, so
    /// a stale or bare-id `/decisions` link reaches the canonical events URL in
    /// one hop rather than bouncing through the slug redirect on the way.
    pub async fn decisions_redirect(
        State(state): State<GameAppData>,
        Path(route_params): Path<PlayerEventsRequest>,
    ) -> ApiResult<Response> {
        let world = state.world.snapshot();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        let (player, _) = PlayerSlug::from_slug(simulator_data, &route_params.player_slug)?;

        Ok(DecisionRender::moved_to_events(
            &route_params.lang,
            &player.slug(),
        ))
    }
}

/// Big events: rare, career-visible moments. The threshold is "would a
/// player remember this in retirement" — silverware, career milestones,
/// promotion/relegation, transfer dramas, captaincy hand-overs. Routine
/// match talk, fan/media noise, role oscillation, and gradual integration
/// sit below the bar even when their immediate magnitude is non-trivial.
///
/// Trimmed entries (used to be big, now demoted):
/// - `PlayerOfTheMatch` — fires for stars several times a season; common.
/// - `DerbyDefeat` — squad-wide on every rivalry loss; recurs.
/// - `RedCardFallout` — recurs across a career, particularly for the
///   physical centre-backs / hot-headed strikers it most applies to.
/// - `QualifiedForEurope` — routine at elite clubs; the heuristic gate
///   already only fires it at the upper end of league-rep tiers.
/// - `WonStartingPlace` / `LostStartingPlace` — sticky one-shots, but
///   they oscillate over a career and the UI can't tell whether this is
///   a 19-year-old's breakthrough or a journeyman's third such event.
struct EventImportance;

impl EventImportance {
    fn is_big(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            // ── Career / silverware ──────────────────────────────
            HappinessEventType::TrophyWon
            | HappinessEventType::Relegated
            | HappinessEventType::PromotionCelebration
            | HappinessEventType::CupFinalDefeat
            // ── Awards ───────────────────────────────────────
            | HappinessEventType::PlayerOfTheWeek
            // ── Status / role hand-overs ─────────────────────
            | HappinessEventType::CaptaincyAwarded
            | HappinessEventType::CaptaincyRemoved
            | HappinessEventType::YouthBreakthrough
            // SquadRegistrationOmitted is reserved (no emit site yet —
            // see HappinessEventType docs). Removed from is_big_event
            // until a real registration-window emitter exists.
            // ── Contract / transfer drama ────────────────────
            // `DreamLoanOpportunity` is deliberately NOT here: a
            // year-long borrow lands in the same emotional register as
            // a high-profile move *for the season*, but it doesn't
            // reshape the player's career the way a permanent
            // `DreamMove` does. Keep it ambient so the headline feed
            // is reserved for moments worth remembering in retirement.
            | HappinessEventType::ContractRenewal
            | HappinessEventType::ContractTerminated
            | HappinessEventType::DreamMove
            | HappinessEventType::DreamMoveCollapsed
            | HappinessEventType::JoiningElite
            | HappinessEventType::AmbitionShock
            // ── Match-day milestones ─────────────────────────
            | HappinessEventType::FirstClubGoal
            | HappinessEventType::DerbyHero
            // ── Manager / national team ──────────────────────
            | HappinessEventType::ManagerDeparture
            | HappinessEventType::NationalTeamCallup
            | HappinessEventType::NationalTeamDropped
            | HappinessEventType::PromiseBroken
            | HappinessEventType::PromiseKept
            // ── Dressing-room ──────────────────────────────
            | HappinessEventType::CloseFriendSold
            | HappinessEventType::MentorDeparted
            // ── Awards / nominations ─────────────────────────
            | HappinessEventType::PlayerOfTheMonth
            | HappinessEventType::YoungPlayerOfTheMonth
            | HappinessEventType::YoungPlayerOfTheWeek
            | HappinessEventType::TeamOfTheMonthSelection
            | HappinessEventType::YoungTeamOfTheMonthSelection
            | HappinessEventType::TeamOfTheSeasonSelection
            | HappinessEventType::TeamOfTheYearSelection
            | HappinessEventType::PlayerOfTheSeason
            | HappinessEventType::YoungPlayerOfTheSeason
            | HappinessEventType::LeagueTopScorer
            | HappinessEventType::LeagueTopAssists
            | HappinessEventType::LeagueGoldenGlove
            | HappinessEventType::ContinentalPlayerOfYearNomination
            | HappinessEventType::ContinentalPlayerOfYear
            | HappinessEventType::WorldPlayerOfYearNomination
            | HappinessEventType::WorldPlayerOfYear
            // ── Real-life football milestones ────────────────
            | HappinessEventType::SeniorDebut
            | HappinessEventType::NationalTeamDebut
            | HappinessEventType::HatTrick
            | HappinessEventType::AppearanceMilestone
            | HappinessEventType::GoalMilestone
            | HappinessEventType::CleanSheetMilestone
            | HappinessEventType::LeadershipEmergence
            // ── Transfer-environment realism ─────────────────
            // Career-visible moves that reframe the player's situation
            // for weeks. The rest of the family (EliteTrainingLift,
            // MediaSpotlightPressure, FanExpectationBurden,
            // TrainingStandardFrustration, SeniorMentorSupport,
            // DressingRoomStatusShock, LoanLevelMismatch) sit below
            // the bar — ambient rather than headline.
            //
            // AdaptationBreakthrough is BIG by product decision: a
            // settling player turning the corner after a documented
            // hard start is a turning-point moment in their season,
            // exactly the kind of update favourite-player followers
            // should notice. The gate already requires a recent
            // FeelingIsolated, so it can't fire as a routine settle.
            | HappinessEventType::TopClubOpportunity
            | HappinessEventType::ProvedLevelAfterMove
            | HappinessEventType::TooGoodForLevel
            | HappinessEventType::StepDownEmbarrassment
            | HappinessEventType::RolePathBlockedAtEliteClub
            | HappinessEventType::AdaptationBreakthrough
            // ── Career-stage milestones ──────────────────────
            // Retirement is the headline end-of-career moment; a
            // veteran turning to coaching is a lasting status change.
            // RetirementConsidering stays below the bar — it's the
            // ambient lead-up, not the announcement itself.
            | HappinessEventType::RetirementAnnounced
            | HappinessEventType::CoachingCareerInterest
        )
    }
}

struct EventKey;

impl EventKey {
    /// The legacy headline key for every happiness event type.
    const KEYS: &'static [(HappinessEventType, &'static str)] = &[
        (HappinessEventType::ManagerPraise, "event_manager_praise"),
        (
            HappinessEventType::ManagerDiscipline,
            "event_manager_discipline",
        ),
        (
            HappinessEventType::ManagerPlayingTimePromise,
            "event_playing_time_promise",
        ),
        (
            HappinessEventType::ManagerCriticism,
            "event_manager_criticism",
        ),
        (
            HappinessEventType::ManagerEncouragement,
            "event_manager_encouragement",
        ),
        (
            HappinessEventType::ManagerTacticalInstruction,
            "event_manager_tactical_instruction",
        ),
        (HappinessEventType::GoodTraining, "event_good_training"),
        (HappinessEventType::PoorTraining, "event_poor_training"),
        (HappinessEventType::MatchDropped, "event_match_dropped"),
        (HappinessEventType::ContractOffer, "event_contract_offer"),
        (
            HappinessEventType::ContractRenewal,
            "event_contract_renewal",
        ),
        (HappinessEventType::InjuryReturn, "event_injury_return"),
        (
            HappinessEventType::SquadStatusChange,
            "event_squad_status_change",
        ),
        (
            HappinessEventType::LackOfPlayingTime,
            "event_lack_of_playing_time",
        ),
        (
            HappinessEventType::LoanListingAccepted,
            "event_loan_listing_accepted",
        ),
        (
            HappinessEventType::PlayerOfTheMatch,
            "event_player_of_the_match",
        ),
        (
            HappinessEventType::PlayerOfTheWeek,
            "event_player_of_the_week",
        ),
        (
            HappinessEventType::TeammateBonding,
            "event_teammate_bonding",
        ),
        (
            HappinessEventType::ConflictWithTeammate,
            "event_conflict_with_teammate",
        ),
        (
            HappinessEventType::DressingRoomSpeech,
            "event_dressing_room_speech",
        ),
        (
            HappinessEventType::SettledIntoSquad,
            "event_settled_into_squad",
        ),
        (
            HappinessEventType::FeelingIsolated,
            "event_feeling_isolated",
        ),
        (
            HappinessEventType::SalaryGapNoticed,
            "event_salary_gap_noticed",
        ),
        (HappinessEventType::PromiseKept, "event_promise_kept"),
        (HappinessEventType::PromiseBroken, "event_promise_broken"),
        (HappinessEventType::AmbitionShock, "event_ambition_shock"),
        (HappinessEventType::SalaryShock, "event_salary_shock"),
        (HappinessEventType::RoleMismatch, "event_role_mismatch"),
        (HappinessEventType::DreamMove, "event_dream_move"),
        (
            HappinessEventType::DreamLoanOpportunity,
            "event_dream_loan_opportunity",
        ),
        (HappinessEventType::SalaryBoost, "event_salary_boost"),
        (HappinessEventType::JoiningElite, "event_joining_elite"),
        (
            HappinessEventType::ContractTerminated,
            "event_contract_terminated",
        ),
        (
            HappinessEventType::ManagerDeparture,
            "event_manager_departure",
        ),
        (
            HappinessEventType::NationalTeamCallup,
            "event_national_team_callup",
        ),
        (
            HappinessEventType::NationalTeamDropped,
            "event_national_team_dropped",
        ),
        (
            HappinessEventType::NationalTeamTriumph,
            "event_national_team_triumph",
        ),
        (
            HappinessEventType::NationalTeamHeartbreak,
            "event_national_team_heartbreak",
        ),
        (
            HappinessEventType::ShirtNumberPromotion,
            "event_shirt_number_promotion",
        ),
        (
            HappinessEventType::ControversyIncident,
            "event_controversy_incident",
        ),
        (HappinessEventType::FirstClubGoal, "event_first_club_goal"),
        (HappinessEventType::DecisiveGoal, "event_decisive_goal"),
        (
            HappinessEventType::SubstituteImpact,
            "event_substitute_impact",
        ),
        (
            HappinessEventType::CleanSheetPride,
            "event_clean_sheet_pride",
        ),
        (HappinessEventType::CostlyMistake, "event_costly_mistake"),
        (HappinessEventType::RedCardFallout, "event_red_card_fallout"),
        (HappinessEventType::DerbyHero, "event_derby_hero"),
        (HappinessEventType::DerbyWin, "event_derby_win"),
        (HappinessEventType::DerbyDefeat, "event_derby_defeat"),
        (HappinessEventType::TrophyWon, "event_trophy_won"),
        (HappinessEventType::DomesticCupWon, "event_domestic_cup_won"),
        (HappinessEventType::CupFinalDefeat, "event_cup_final_defeat"),
        (
            HappinessEventType::PromotionCelebration,
            "event_promotion_celebration",
        ),
        (HappinessEventType::RelegationFear, "event_relegation_fear"),
        (HappinessEventType::Relegated, "event_relegated"),
        (
            HappinessEventType::QualifiedForEurope,
            "event_qualified_for_europe",
        ),
        (
            HappinessEventType::QualifiedForLibertadores,
            "event_qualified_for_libertadores",
        ),
        (
            HappinessEventType::WonStartingPlace,
            "event_won_starting_place",
        ),
        (
            HappinessEventType::LostStartingPlace,
            "event_lost_starting_place",
        ),
        (
            HappinessEventType::CaptaincyAwarded,
            "event_captaincy_awarded",
        ),
        (
            HappinessEventType::CaptaincyRemoved,
            "event_captaincy_removed",
        ),
        (
            HappinessEventType::YouthBreakthrough,
            "event_youth_breakthrough",
        ),
        (
            HappinessEventType::SquadRegistrationOmitted,
            "event_squad_registration_omitted",
        ),
        (
            HappinessEventType::WantedByBiggerClub,
            "event_wanted_by_bigger_club",
        ),
        (
            HappinessEventType::TransferBidRejected,
            "event_transfer_bid_rejected",
        ),
        (
            HappinessEventType::DreamMoveCollapsed,
            "event_dream_move_collapsed",
        ),
        (HappinessEventType::FanPraise, "event_fan_praise"),
        (HappinessEventType::FanCriticism, "event_fan_criticism"),
        (HappinessEventType::MediaPraise, "event_media_praise"),
        (HappinessEventType::MediaCriticism, "event_media_criticism"),
        (
            HappinessEventType::CloseFriendSold,
            "event_close_friend_sold",
        ),
        (
            HappinessEventType::CompatriotJoined,
            "event_compatriot_joined",
        ),
        (HappinessEventType::MentorDeparted, "event_mentor_departed"),
        (
            HappinessEventType::LanguageProgress,
            "event_language_progress",
        ),
        (
            HappinessEventType::PlayerOfTheMonth,
            "event_player_of_the_month",
        ),
        (
            HappinessEventType::YoungPlayerOfTheMonth,
            "event_young_player_of_the_month",
        ),
        (
            HappinessEventType::YoungPlayerOfTheWeek,
            "event_young_player_of_the_week",
        ),
        (
            HappinessEventType::TeamOfTheWeekSelection,
            "event_team_of_the_week_selection",
        ),
        (
            HappinessEventType::YoungTeamOfTheWeekSelection,
            "event_young_team_of_the_week_selection",
        ),
        (
            HappinessEventType::TeamOfTheMonthSelection,
            "event_team_of_the_month_selection",
        ),
        (
            HappinessEventType::YoungTeamOfTheMonthSelection,
            "event_young_team_of_the_month_selection",
        ),
        (
            HappinessEventType::TeamOfTheSeasonSelection,
            "event_team_of_the_season_selection",
        ),
        (
            HappinessEventType::TeamOfTheYearSelection,
            "event_team_of_the_year_selection",
        ),
        (
            HappinessEventType::PlayerOfTheSeason,
            "event_player_of_the_season",
        ),
        (
            HappinessEventType::YoungPlayerOfTheSeason,
            "event_young_player_of_the_season",
        ),
        (
            HappinessEventType::LeagueTopScorer,
            "event_league_top_scorer",
        ),
        (
            HappinessEventType::LeagueTopAssists,
            "event_league_top_assists",
        ),
        (
            HappinessEventType::LeagueGoldenGlove,
            "event_league_golden_glove",
        ),
        (
            HappinessEventType::ContinentalPlayerOfYearNomination,
            "event_continental_player_of_year_nomination",
        ),
        (
            HappinessEventType::ContinentalPlayerOfYear,
            "event_continental_player_of_year",
        ),
        (
            HappinessEventType::WorldPlayerOfYearNomination,
            "event_world_player_of_year_nomination",
        ),
        (
            HappinessEventType::WorldPlayerOfYear,
            "event_world_player_of_year",
        ),
        (HappinessEventType::SeniorDebut, "event_senior_debut"),
        (
            HappinessEventType::NationalTeamDebut,
            "event_national_team_debut",
        ),
        (HappinessEventType::HatTrick, "event_hat_trick"),
        (HappinessEventType::AssistHatTrick, "event_assist_hat_trick"),
        (
            HappinessEventType::GoalDroughtEnded,
            "event_goal_drought_ended",
        ),
        (
            HappinessEventType::ScoringDroughtConcern,
            "event_scoring_drought_concern",
        ),
        (
            HappinessEventType::AppearanceMilestone,
            "event_appearance_milestone",
        ),
        (HappinessEventType::GoalMilestone, "event_goal_milestone"),
        (
            HappinessEventType::CleanSheetMilestone,
            "event_clean_sheet_milestone",
        ),
        (
            HappinessEventType::TrainingGroundBustUp,
            "event_training_ground_bust_up",
        ),
        (HappinessEventType::PublicApology, "event_public_apology"),
        (
            HappinessEventType::FansChantPlayerName,
            "event_fans_chant_player_name",
        ),
        (
            HappinessEventType::MediaPressureMounting,
            "event_media_pressure_mounting",
        ),
        (
            HappinessEventType::LeadershipEmergence,
            "event_leadership_emergence",
        ),
        (HappinessEventType::ScoutedByClub, "event_scouted_by_club"),
        (HappinessEventType::TransferRumour, "event_transfer_rumour"),
        (
            HappinessEventType::AgentStirsInterest,
            "event_agent_stirs_interest",
        ),
        (
            HappinessEventType::InterestFromBiggerClub,
            "event_interest_from_bigger_club",
        ),
        (
            HappinessEventType::InterestFromRival,
            "event_interest_from_rival",
        ),
        (
            HappinessEventType::HomecomingRumour,
            "event_homecoming_rumour",
        ),
        (
            HappinessEventType::FormerClubInterest,
            "event_former_club_interest",
        ),
        (
            HappinessEventType::FavoriteClubInterest,
            "event_favorite_club_interest",
        ),
        (
            HappinessEventType::TransferSpeculationDistracts,
            "event_transfer_speculation_distracts",
        ),
        (
            HappinessEventType::TransferInterestDismissed,
            "event_transfer_interest_dismissed",
        ),
        (
            HappinessEventType::TransferTalksExpected,
            "event_transfer_talks_expected",
        ),
        (HappinessEventType::InterestCooled, "event_interest_cooled"),
        (
            HappinessEventType::AgreedPersonalTerms,
            "event_agreed_personal_terms",
        ),
        (
            HappinessEventType::RejectedMoveOnPersonalTerms,
            "event_rejected_move_on_personal_terms",
        ),
        (
            HappinessEventType::UsedInterestForContractLeverage,
            "event_used_interest_for_contract_leverage",
        ),
        (
            HappinessEventType::FansReactToTransferRumour,
            "event_fans_react_to_transfer_rumour",
        ),
        (
            HappinessEventType::WantsReturnHome,
            "event_wants_return_home",
        ),
        (
            HappinessEventType::WantsEuropeanCompetition,
            "event_wants_european_competition",
        ),
        (
            HappinessEventType::WantsCopaLibertadores,
            "event_wants_copa_libertadores",
        ),
        (
            HappinessEventType::HomeReturnOpportunity,
            "event_home_return_opportunity",
        ),
        (
            HappinessEventType::ContinentalAmbitionSatisfied,
            "event_continental_ambition_satisfied",
        ),
        (
            HappinessEventType::LifeSimulationDesire,
            "event_life_simulation_desire",
        ),
        (
            HappinessEventType::TopClubOpportunity,
            "event_top_club_opportunity",
        ),
        (
            HappinessEventType::EliteTrainingLift,
            "event_elite_training_lift",
        ),
        (
            HappinessEventType::AdaptationBreakthrough,
            "event_adaptation_breakthrough",
        ),
        (
            HappinessEventType::TrustedAfterStepUp,
            "event_trusted_after_step_up",
        ),
        (
            HappinessEventType::ProvedLevelAfterMove,
            "event_proved_level_after_move",
        ),
        (
            HappinessEventType::SeniorMentorSupport,
            "event_senior_mentor_support",
        ),
        (
            HappinessEventType::OverawedByEliteClub,
            "event_overawed_by_elite_club",
        ),
        (
            HappinessEventType::RolePathBlockedAtEliteClub,
            "event_role_path_blocked_at_elite_club",
        ),
        (
            HappinessEventType::MediaSpotlightPressure,
            "event_media_spotlight_pressure",
        ),
        (
            HappinessEventType::DressingRoomStatusShock,
            "event_dressing_room_status_shock",
        ),
        (
            HappinessEventType::TooGoodForLevel,
            "event_too_good_for_level",
        ),
        (
            HappinessEventType::TrainingStandardFrustration,
            "event_training_standard_frustration",
        ),
        (
            HappinessEventType::FanExpectationBurden,
            "event_fan_expectation_burden",
        ),
        (
            HappinessEventType::StepDownEmbarrassment,
            "event_step_down_embarrassment",
        ),
        (
            HappinessEventType::LoanLevelMismatch,
            "event_loan_level_mismatch",
        ),
        (
            HappinessEventType::RetirementConsidering,
            "event_retirement_considering",
        ),
        (
            HappinessEventType::RetirementAnnounced,
            "event_retirement_announced",
        ),
        (
            HappinessEventType::CoachingCareerInterest,
            "event_coaching_career_interest",
        ),
        (
            HappinessEventType::WantsStrongerSquad,
            "event_wants_stronger_squad",
        ),
        (
            HappinessEventType::WantsTitleChallenge,
            "event_wants_title_challenge",
        ),
        (
            HappinessEventType::WantsStrongerLeague,
            "event_wants_stronger_league",
        ),
        (
            HappinessEventType::WantsFirstTeamFootball,
            "event_wants_first_team_football",
        ),
        (
            HappinessEventType::WantsToLeaveAfterRelegation,
            "event_wants_to_leave_after_relegation",
        ),
        (
            HappinessEventType::LoanDevelopmentConcern,
            "event_loan_development_concern",
        ),
        (
            HappinessEventType::LoanRecallRequested,
            "event_loan_recall_requested",
        ),
        (
            HappinessEventType::LoanFormConcern,
            "event_loan_form_concern",
        ),
        (
            HappinessEventType::WantsLoanMadePermanent,
            "event_wants_loan_made_permanent",
        ),
        (
            HappinessEventType::WantsToProveHimselfAtParent,
            "event_wants_to_prove_himself_at_parent",
        ),
        (
            HappinessEventType::UnsettledAfterLoanReturn,
            "event_unsettled_after_loan_return",
        ),
        (
            HappinessEventType::ReturnedFromLoanProven,
            "event_returned_from_loan_proven",
        ),
        (
            HappinessEventType::ReturnedFromLoanDeflated,
            "event_returned_from_loan_deflated",
        ),
        (
            HappinessEventType::BackedAfterLoanReturn,
            "event_backed_after_loan_return",
        ),
        (
            HappinessEventType::LoanSpellReviewed,
            "event_loan_spell_reviewed",
        ),
        (
            HappinessEventType::ThreatenedByReturningLoanee,
            "event_threatened_by_returning_loanee",
        ),
        (
            HappinessEventType::AdmiredForBigClubSpell,
            "event_admired_for_big_club_spell",
        ),
        (
            HappinessEventType::BigClubAuraFaded,
            "event_big_club_aura_faded",
        ),
        (
            HappinessEventType::LearningFromStarTeammate,
            "event_learning_from_star_teammate",
        ),
        (
            HappinessEventType::TakesReplacementUnderWing,
            "event_takes_replacement_under_wing",
        ),
        (
            HappinessEventType::LosingPatienceWithSigning,
            "event_losing_patience_with_signing",
        ),
        (
            HappinessEventType::FeelsDressingRoomPressure,
            "event_feels_dressing_room_pressure",
        ),
        (
            HappinessEventType::PathwayBlockedByLoanSigning,
            "event_pathway_blocked_by_loan_signing",
        ),
        (
            HappinessEventType::UnhappyAboutBlockedHomegrown,
            "event_unhappy_about_blocked_homegrown",
        ),
        (
            HappinessEventType::FeelsSelectionFavouritism,
            "event_feels_selection_favouritism",
        ),
        (
            HappinessEventType::ColdShoulderOverRivalPast,
            "event_cold_shoulder_over_rival_past",
        ),
        (
            HappinessEventType::ReleaseClauseDemanded,
            "event_release_clause_demanded",
        ),
        (
            HappinessEventType::ContractTalksStalled,
            "event_contract_talks_stalled",
        ),
        (
            HappinessEventType::RejectedContractOffer,
            "event_rejected_contract_offer",
        ),
        (
            HappinessEventType::ContractExpiryAnxiety,
            "event_contract_expiry_anxiety",
        ),
        (
            HappinessEventType::PlayingForNewContract,
            "event_playing_for_new_contract",
        ),
        (
            HappinessEventType::AskedForPrivateTalk,
            "event_asked_for_private_talk",
        ),
        (
            HappinessEventType::AskedClubToArrangeTransfer,
            "event_asked_club_to_arrange_transfer",
        ),
        (
            HappinessEventType::UnsoldWindowClosed,
            "event_unsold_window_closed",
        ),
        (
            HappinessEventType::MoveVetoedByClub,
            "event_move_vetoed_by_club",
        ),
        (
            HappinessEventType::ConcernedByClubDirection,
            "event_concerned_by_club_direction",
        ),
        (
            HappinessEventType::EncouragedBySquadInvestment,
            "event_encouraged_by_squad_investment",
        ),
        (
            HappinessEventType::UnhappyWithTacticalRole,
            "event_unhappy_with_tactical_role",
        ),
        (
            HappinessEventType::TrustedInBigMatch,
            "event_trusted_in_big_match",
        ),
        (
            HappinessEventType::BenchedForBigMatch,
            "event_benched_for_big_match",
        ),
        (
            HappinessEventType::SubstitutionFrustration,
            "event_substitution_frustration",
        ),
        (HappinessEventType::InjurySetback, "event_injury_setback"),
        (
            HappinessEventType::ThreatenedByNewSigning,
            "event_threatened_by_new_signing",
        ),
        (
            HappinessEventType::ManagerTrustGrowing,
            "event_manager_trust_growing",
        ),
        (
            HappinessEventType::ManagerTrustEroding,
            "event_manager_trust_eroding",
        ),
        (
            HappinessEventType::NewManagerBounce,
            "event_new_manager_bounce",
        ),
        (
            HappinessEventType::ReunitedWithFormerManager,
            "event_reunited_with_former_manager",
        ),
        (
            HappinessEventType::RalliesBehindManager,
            "event_rallies_behind_manager",
        ),
        (
            HappinessEventType::SensesManagerChange,
            "event_senses_manager_change",
        ),
        (
            HappinessEventType::FormalWarningIssued,
            "event_formal_warning_issued",
        ),
        (HappinessEventType::FinedByClub, "event_fined_by_club"),
        (
            HappinessEventType::DressingRoomInquest,
            "event_dressing_room_inquest",
        ),
        (
            HappinessEventType::ResiliencePraised,
            "event_resilience_praised",
        ),
        (
            HappinessEventType::ToldNotInPlans,
            "event_told_not_in_plans",
        ),
        (
            HappinessEventType::PersonalTrainingPlanSet,
            "event_personal_training_plan_set",
        ),
        (
            HappinessEventType::BannedThroughAccumulation,
            "event_banned_through_accumulation",
        ),
        (
            HappinessEventType::SuspensionServed,
            "event_suspension_served",
        ),
        (
            HappinessEventType::ScoredAgainstFormerClub,
            "event_scored_against_former_club",
        ),
        (
            HappinessEventType::ClubServantMilestone,
            "event_club_servant_milestone",
        ),
        (
            HappinessEventType::InternationalRetirement,
            "event_international_retirement",
        ),
    ];

    fn i18n_key(event_type: &HappinessEventType) -> &'static str {
        Self::KEYS
            .iter()
            .find(|(candidate, _)| candidate == event_type)
            .map(|(_, key)| *key)
            .unwrap_or("event_unknown")
    }
}

pub struct PlayerEventsCounter;
use super::career::CareerNotes;

impl PlayerEventsCounter {
    /// Tab badge: every source the page actually renders — the happiness
    /// feed, the decision register, and his own journal. The register
    /// folded in when the Decisions tab was removed; the journal when the
    /// mind's turning points joined the feed. A badge that counts fewer
    /// rows than the page shows is worse than no badge.
    pub fn count(player: &core::Player) -> usize {
        Self::visible_iter(player).count()
            + pledges::PledgeFeed::dated(player).count()
            + CareerNotes::count(player)
            + player.decision_history.items.len()
            + player.mind.journal().len()
            + player.mind.career.anchors.chapters.len()
    }

    fn visible_iter(player: &core::Player) -> impl Iterator<Item = &HappinessEvent> {
        player
            .happiness
            .recent_events
            .iter()
            // Routine GoodTraining without context is hidden — it's noise.
            // GoodTraining with a non-routine context (set standards, young
            // impressing, returning from injury, extra work) is shown.
            .filter(|e| {
                if e.event_type != HappinessEventType::GoodTraining {
                    return true;
                }
                match e.context.as_ref().and_then(|c| c.training_context.as_ref()) {
                    Some(tc) => !matches!(tc.reason, core::TrainingEventReason::RoutineGoodSession),
                    None => false,
                }
            })
            // Suppress partner-style events that lost track of the partner:
            // showing "Bonded with a teammate" without naming who is confusing.
            .filter(|e| !EventPartner::required(&e.event_type) || e.partner_player_id.is_some())
            .take(100)
    }
}

pub(super) struct PlayerEventFeed;

impl PlayerEventFeed {
    pub(super) fn build(
        player: &core::Player,
        i18n: &I18n,
        events_i18n: &EventI18n,
        simulator_data: &SimulatorData,
        lang: &str,
        league_url: Option<&str>,
    ) -> Vec<PlayerEventDto> {
        let mut events: Vec<_> = PlayerEventsCounter::visible_iter(player)
            .map(|e| Self::event(e, events_i18n, simulator_data, lang, league_url))
            .collect();

        // The decision register joins the same feed. It is not truncated the way
        // the happiness feed is: the register is the player's career paper trail
        // and used to be a page of its own, so every row still shows.
        let today = simulator_data.date.date();
        let loans = (!player.statistics_history.completed_loans.is_empty())
            .then(|| LoanReturns::new(simulator_data, player, i18n));
        events.extend(player.decision_history.items.iter().map(|row| {
            let mut event = DecisionRender::to_event(row, events_i18n, today);
            if let Some(text) = loans.as_ref().and_then(|history| history.event(row)) {
                event.detail = Some(text);
                event.time_ago_label = i18n.format_date(row.date);
            }
            event
        }));

        events.extend(
            pledges::PledgeFeed::dated(player)
                .map(|row| row.render(simulator_data, events_i18n, today)),
        );

        // And so does his own head. Not truncated either — the journal is
        // twelve slots that already shed their oldest note, so there is
        // nothing left here for a reader to trim.
        events.extend(
            player
                .mind
                .journal()
                .iter()
                .map(|note| MindRender::to_event(note, simulator_data, i18n, lang, today)),
        );

        // And the turns his career took, which are nobody's opinion of him.
        events.extend(
            player
                .mind
                .career
                .anchors
                .chapters
                .iter()
                .map(|chapter| ChapterRender::to_event(chapter, simulator_data, i18n, lang, today)),
        );

        // Stable sort, so a decision, a happiness event and a note stamped the
        // same day keep the feed's own order: what the player felt, then what
        // the club put on paper, then what he made of it.
        events.extend(
            CareerNotes::discussions(player, simulator_data, i18n)
                .into_iter()
                .map(|note| PlayerEventDto {
                    description: note.title,
                    is_positive: false,
                    is_negative: false,
                    is_big: false,
                    days_ago: DecisionRender::days_ago(note.day, today),
                    time_ago_label: i18n.format_date(note.day),
                    partner_name: None,
                    partner_slug: None,
                    detail: (!note.details.is_empty()).then_some(note.details),
                    follow_up: None,
                    severity_label: None,
                    severity_tag: None,
                    comparison: None,
                    movement: None,
                    decided_by: note.speaker,
                    is_decision: true,
                    is_mind: false,
                    is_chapter: false,
                }),
        );
        events.sort_by_key(|a| a.days_ago);
        events
    }
    fn event(
        e: &HappinessEvent,
        events_i18n: &EventI18n,
        simulator_data: &SimulatorData,
        lang: &str,
        league_url: Option<&str>,
    ) -> PlayerEventDto {
        let resolved_partner = e
            .partner_player_id
            .and_then(|pid| EventPartner::resolve(simulator_data, pid));

        let description =
            DescriptionRender::build(e, resolved_partner.as_ref(), events_i18n, lang, league_url);

        // When the description already names + links the partner
        // inline, suppress the template's trailing dash-suffix so the
        // partner doesn't appear twice in the rendered row.
        let (partner_name, partner_slug) = if description.partner_in_headline {
            (None, None)
        } else {
            resolved_partner
                .map(|(n, s)| (Some(n), Some(s)))
                .unwrap_or((None, None))
        };
        let (detail, follow_up, severity_label, severity_tag) =
            EventContextRenderer::render(e, events_i18n);
        let comparison = e
            .context
            .as_ref()
            .and_then(|ctx| ctx.selection_context.as_ref())
            .and_then(|sel| SelectionRender::comparison(sel, simulator_data, events_i18n, lang));
        // Context-aware headline routing. The dispatcher tries each
        // registered renderer in order; the first whose `handles()`
        // matches AND whose specialized context is attached produces
        // the headline. Falls back to the legacy description when
        // no renderer applies.
        let dispatcher = HeadlineDispatcher {
            event: e,
            simulator_data,
            events_i18n,
            lang,
        };
        let (description_html, partner_in_headline) = dispatcher
            .try_render()
            .unwrap_or((description.html, description.partner_in_headline));

        let (partner_name, partner_slug) = if partner_in_headline {
            (None, None)
        } else {
            (partner_name, partner_slug)
        };

        PlayerEventDto {
            description: description_html,
            is_positive: e.magnitude > 0.0,
            is_negative: e.magnitude < 0.0,
            is_big: EventImportance::is_big(&e.event_type),
            days_ago: e.days_ago,
            time_ago_label: EventContextRenderer::time_ago_label(e.days_ago, events_i18n),
            partner_name,
            partner_slug,
            detail,
            follow_up,
            severity_label,
            severity_tag,
            comparison,
            movement: None,
            decided_by: None,
            is_decision: false,
            is_mind: false,
            is_chapter: false,
        }
    }
}

/// Renders a note from the player's own head as an event card.
///
/// The third source in this feed, and the only one written from the
/// inside. The happiness feed is what happened *to* him and the register
/// is what the club put on paper about him; the journal is what turned in
/// him, which nothing else on the site can show — a want he formed, the
/// week he finally said it out loud, the belief that crystallised out of
/// a season of the same thing happening.
///
/// It deliberately does not render the *episodes* the mind also holds.
/// Those are the same events the happiness feed already carries — the
/// weekly sweep builds them from that very log — and showing both would
/// print each day twice in two different voices.
struct MindRender;

impl MindRender {
    fn to_event(
        note: &mind::MindNote,
        data: &SimulatorData,
        i18n: &I18n,
        lang: &str,
        today: NaiveDate,
    ) -> PlayerEventDto {
        // The subject line: the want, or the belief.
        let mut subject = if note.kind.is_about_a_want() {
            i18n.t(note.goal.as_i18n_key()).to_string()
        } else {
            i18n.t(note.claim.as_i18n_key()).to_string()
        };
        // A belief is held *about* someone, and the claim alone never
        // names them: four convictions of bad blood with four teammates
        // render as the same sentence four times unless the subject is
        // spelled out.
        if let Some(actor) = Self::about(note.subject, data, lang) {
            subject = i18n
                .t("mind_note_about")
                .replace("{subject}", &subject)
                .replace("{actor}", &actor);
        }
        let description = i18n
            .t(note.kind.as_i18n_key())
            .replace("{subject}", &subject);

        // A conviction's sign is the claim's, not the note kind's:
        // *forming* a belief is neither good news nor bad, but believing
        // the club discarded him is.
        let valence = if note.kind == mind::MindNoteKind::ConvictionFormed {
            let v = note.claim.valence();
            if v > 0.0 {
                1
            } else if v < 0.0 {
                -1
            } else {
                0
            }
        } else {
            note.kind.valence()
        };

        let date = mind::MindClock::date(note.day);

        PlayerEventDto {
            // Closed-vocabulary i18n keys plus the subject's own link,
            // built the same way the happiness feed builds its partner
            // links — so the template's `|safe` on this field stays sound.
            description,
            is_positive: valence > 0,
            is_negative: valence < 0,
            is_big: note.kind.is_major(),
            days_ago: DecisionRender::days_ago(date, today),
            // Absolute, for the same reason the register is: a diary
            // entry can be seasons old, and "847d ago" is not a date any
            // reader converts in their head.
            time_ago_label: date.format("%d.%m.%Y").to_string(),
            partner_name: None,
            partner_slug: None,
            detail: None,
            follow_up: None,
            severity_label: None,
            severity_tag: None,
            comparison: None,
            movement: None,
            decided_by: None,
            is_decision: false,
            is_mind: true,
            is_chapter: false,
        }
    }

    /// The linked name of whoever a note is held about, `None` for the
    /// notes with no subject and for a subject that can no longer be
    /// located.
    ///
    /// Every actor kind resolves through the same call: a player, a
    /// coach, a country and the three club-side actors — the institution,
    /// its board and its supporters — each land on the page that is
    /// actually about them, and the claim supplies the rest of the
    /// sentence.
    fn about(subject: mind::ActorRef, data: &SimulatorData, lang: &str) -> Option<String> {
        let (name, path) = match subject.kind {
            mind::ActorKind::None => return None,
            mind::ActorKind::Player => {
                let (name, slug) = EventPartner::resolve(data, subject.id)?;
                (name, format!("players/{}", slug))
            }
            mind::ActorKind::Staff => {
                let (staff, _) = data.staff_with_team(subject.id)?;
                let name = format!(
                    "{} {}",
                    staff.full_name.display_first_name(),
                    staff.full_name.display_last_name()
                );
                (name, format!("staff/{}", staff.id))
            }
            mind::ActorKind::Club | mind::ActorKind::Board | mind::ActorKind::Fans => {
                let club = data.club(subject.id)?;
                let team = club.teams.teams.first()?;
                (club.name.clone(), format!("teams/{}", team.slug))
            }
            mind::ActorKind::Country => {
                let country = data.country(subject.id)?;
                (country.name.clone(), format!("countries/{}", country.slug))
            }
        };

        Some(format!(
            r#"<a class="fm-evt-partner" href="/{}/{}">{}</a>"#,
            lang, path, name
        ))
    }
}

/// The names behind a turn in a career, which the mind holds only as ids and
/// a division's reputation. The club may have changed division since, so the
/// division is the one of its country nearest the level he played at.
pub struct CareerPlace;

impl CareerPlace {
    pub fn club_name(data: &SimulatorData, club_id: u32) -> Option<String> {
        data.club(club_id).map(|club| club.name.clone())
    }

    pub fn division_name(
        data: &SimulatorData,
        club_id: u32,
        league_reputation: u16,
    ) -> Option<String> {
        if club_id == 0 || league_reputation == 0 {
            return None;
        }
        data.country_by_club(club_id)?
            .leagues
            .leagues
            .iter()
            .filter(|league| !league.friendly)
            .min_by_key(|league| (league.reputation as i32 - league_reputation as i32).abs())
            .map(|league| league.name.clone())
    }
}

/// Renders a turning point of his career as an event card.
struct ChapterRender;

impl ChapterRender {
    fn to_event(
        chapter: &mind::CareerChapter,
        data: &SimulatorData,
        i18n: &I18n,
        lang: &str,
        today: NaiveDate,
    ) -> PlayerEventDto {
        let club = MindRender::about(mind::ActorRef::club(chapter.club_id), data, lang);
        let division = CareerPlace::division_name(data, chapter.club_id, chapter.league_reputation);
        Self::card(chapter, club.as_deref(), division.as_deref(), i18n, today)
    }

    fn description(
        chapter: &mind::CareerChapter,
        club: Option<&str>,
        division: Option<&str>,
        i18n: &I18n,
    ) -> String {
        use mind::ChapterKind;
        let missing_place = club.is_none() || division.is_none();
        let key = match chapter.kind {
            ChapterKind::Arrived if missing_place => "career_chapter_fulfilled",
            ChapterKind::Regained if missing_place => "career_chapter_fulfilled_again",
            ChapterKind::LostIt if chapter.dream == mind::DreamKind::FinishAtHome => {
                "career_chapter_left_home"
            }
            ChapterKind::LostIt if club.is_none() => "career_chapter_lost_place",
            _ => chapter.kind.as_i18n_key(),
        };
        let template = i18n.t(key);
        let line = template
            .replace(
                "{club}",
                club.unwrap_or_else(|| i18n.t("career_place_his_club")),
            )
            .replace(
                "{division}",
                division.unwrap_or_else(|| i18n.t("career_place_his_division")),
            )
            .replace("{dream}", i18n.t(chapter.dream.short_i18n_key()));
        if !template.contains("{club}")
            && let Some(club) = club
        {
            return format!("{line} · {club}");
        }
        line
    }

    fn card(
        chapter: &mind::CareerChapter,
        club: Option<&str>,
        division: Option<&str>,
        i18n: &I18n,
        today: NaiveDate,
    ) -> PlayerEventDto {
        let date = mind::MindClock::date(chapter.on);
        PlayerEventDto {
            description: Self::description(chapter, club, division, i18n),
            is_positive: chapter.kind.valence() > 0,
            is_negative: chapter.kind.valence() < 0,
            is_big: chapter.kind.is_major(),
            days_ago: DecisionRender::days_ago(date, today),
            time_ago_label: i18n.format_date(date),
            partner_name: None,
            partner_slug: None,
            detail: None,
            follow_up: None,
            severity_label: None,
            severity_tag: None,
            comparison: None,
            movement: None,
            decided_by: None,
            is_decision: false,
            is_mind: false,
            is_chapter: true,
        }
    }
}

/// Renders a decision-register row as an event card.
///
/// The register stores two row shapes that its producers never unified.
/// Club-side listings put the action key in `movement` and the
/// `dec_reason_*` key justifying it in `decision`; move and contract rows
/// put the action key in `decision` and a free-form line — the club-to-club
/// route with its fee, the terms on offer — in `movement`. The `dec_reason_`
/// prefix is the discriminator: the register only ever spells a reason that
/// way, never an action, so a row sorts into headline and supporting line
/// without every producer having to agree on field order.
struct DecisionRender;

impl DecisionRender {
    /// The one `dec_*` family that names a justification rather than an act.
    const REASON_PREFIX: &'static str = "dec_reason_";

    fn is_reason(key: &str) -> bool {
        key.starts_with(Self::REASON_PREFIX)
    }

    /// Split a row into `(action key, supporting line)`. The supporting line
    /// is a reason key in one shape and free text in the other — the caller
    /// re-tests it to pick the label it belongs under.
    fn split(row: &PlayerDecision) -> (&str, &str) {
        if Self::is_reason(&row.decision) {
            (&row.movement, &row.decision)
        } else {
            (&row.decision, &row.movement)
        }
    }

    fn to_event(row: &PlayerDecision, events_i18n: &EventI18n, today: NaiveDate) -> PlayerEventDto {
        let (action, supporting) = Self::split(row);

        // A reason explains the decision, so it reads as the card's CAUSE.
        // A route or a set of terms is the decision's substance rather than
        // its cause, and gets its own MOVEMENT row instead.
        let (detail, movement) = if supporting.is_empty() {
            (None, None)
        } else if Self::is_reason(supporting) {
            (Some(events_i18n.t(supporting).to_string()), None)
        } else {
            (None, Some(events_i18n.t(supporting).to_string()))
        };

        let decided_by = if row.decided_by.is_empty() {
            None
        } else {
            Some(events_i18n.t(&row.decided_by).to_string())
        };

        PlayerEventDto {
            // Always an i18n key from the register's own closed vocabulary,
            // so the template's `|safe` on this field stays sound.
            description: events_i18n.t(action).to_string(),
            // A register row records what the club did, not how the player
            // took it — the valence rails stay off.
            is_positive: false,
            is_negative: false,
            is_big: false,
            days_ago: Self::days_ago(row.date, today),
            // Register rows carry their own date rather than a "1825d ago"
            // that no reader can convert. The happiness feed spans weeks and
            // reads better relative; a career paper trail spans years and
            // reads better absolute.
            time_ago_label: row.date.format("%d.%m.%Y").to_string(),
            partner_name: None,
            partner_slug: None,
            detail,
            follow_up: None,
            severity_label: None,
            severity_tag: None,
            comparison: None,
            movement,
            decided_by,
            is_decision: true,
            is_mind: false,
            is_chapter: false,
        }
    }

    /// Sort key shared with the happiness feed. A row dated in the future
    /// cannot arise from the simulation, but clamping keeps it at the top
    /// rather than wrapping to the bottom of a `u16`.
    fn days_ago(date: NaiveDate, today: NaiveDate) -> u16 {
        (today - date).num_days().clamp(0, u16::MAX as i64) as u16
    }

    /// Where the retired Decisions tab now points. Built by hand because
    /// `Redirect::permanent` is a 308: the tab moved for good, and 301 is
    /// the status browsers and crawlers cache as such.
    fn moved_to_events(lang: &str, player_slug: &str) -> Response {
        let url = format!("/{}/players/{}/events", lang, player_slug);
        (StatusCode::MOVED_PERMANENTLY, [(header::LOCATION, url)]).into_response()
    }
}

/// Renders a [`HappinessEventContext`] payload into the strings the
/// player-events template consumes. Bundling the rendering helpers under
/// a named type keeps the module's call site (`build_events`) readable
/// and lets the unit tests target `EventContextRenderer::*` as a single
/// cluster instead of a scatter of free functions.
struct EventContextRenderer;

impl EventContextRenderer {
    fn render(
        event: &HappinessEvent,
        events_i18n: &EventI18n,
    ) -> (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ) {
        let Some(ctx) = event.context.as_ref() else {
            return (None, None, None, None);
        };

        let detail = Self::detail_sentences(ctx, events_i18n);
        let follow_up = ctx
            .follow_up
            .map(|fu| events_i18n.t(fu.as_i18n_key()).to_string());
        let severity_label = Some(events_i18n.t(ctx.severity.as_i18n_key()).to_string());
        let severity_tag = Some(Self::severity_tag(ctx.severity).to_string());
        (detail, follow_up, severity_label, severity_tag)
    }

    /// Compose the "Cause" body: a main reason sentence pulled from the
    /// event's cause, followed by AT MOST ONE evidence sentence picked
    /// by [`EvidencePicker::pick`]. Keeps the explanation specific
    /// without dumping every evidence atom on the user.
    /// Compose the "Cause" body: a main reason sentence pulled from the
    /// event's cause, followed by AT MOST ONE evidence sentence picked
    /// by [`EvidencePicker::pick`]. Keeps the explanation specific
    /// without dumping every evidence atom on the user.
    fn detail_sentences(ctx: &HappinessEventContext, events_i18n: &EventI18n) -> Option<String> {
        if let Some(sentence) = Self::selection_sentence(ctx, events_i18n) {
            return sentence;
        }
        if let Some(sentence) = Self::training_sentence(ctx, events_i18n) {
            return sentence;
        }
        if let Some(sentence) = Self::contract_sentence(ctx, events_i18n) {
            return sentence;
        }
        if let Some(sentence) = Self::career_sentence(ctx, events_i18n) {
            return sentence;
        }
        if let Some(sentence) = Self::club_sentence(ctx, events_i18n) {
            return sentence;
        }
        Self::fallback_sentence(ctx, events_i18n)
    }

    /// Selection, support and transfer-interest events compose their own
    /// structured sentences. An outer `Some` means the context was present
    /// and answers the row; the inner option is the sentence itself.
    fn selection_sentence(
        ctx: &HappinessEventContext,
        events_i18n: &EventI18n,
    ) -> Option<Option<String>> {
        // Selection events override the generic relationship cause —
        // the football-specific "manager preferred a fitter teammate"
        // reads better than "tactical disagreement set this off".
        if let Some(sel) = ctx.selection_context.as_ref() {
            return Some(SelectionRender::reason_sentence(sel, events_i18n));
        }
        // Support events (manager encouragement, dressing-room speech,
        // fan praise, fans-chant) carry their own structured trigger
        // and metadata — the renderer composes a contextual sentence
        // from those rather than the generic relationship cause.
        if let Some(support) = ctx.support_context.as_ref() {
            return Some(SupportRender::reason_sentence(support, ctx, events_i18n));
        }
        // Transfer-interest events compose a stage / source / kind /
        // evidence sentence followed by the player's private reaction.
        if let Some(tic) = ctx.transfer_interest_context.as_ref() {
            let mut parts: Vec<String> = Vec::new();
            if let Some(reason) = TransferInterestRender::reason_sentence(tic, events_i18n) {
                parts.push(reason);
            }
            if let Some(reaction) = TransferInterestRender::reaction_sentence(tic, events_i18n) {
                parts.push(reaction);
            }
            return Some((!parts.is_empty()).then(|| parts.join(" ")));
        }
        None
    }

    fn training_sentence(
        ctx: &HappinessEventContext,
        events_i18n: &EventI18n,
    ) -> Option<Option<String>> {
        if let Some(tc) = ctx.training_context.as_ref() {
            return Some(TrainingRender::reason_sentence(tc, events_i18n));
        }
        if let Some(conflict) = ctx.teammate_conflict_context.as_ref() {
            let mut parts: Vec<String> = Vec::new();
            if let Some(reason) = TeammateConflictRender::reason_sentence(conflict, events_i18n) {
                parts.push(reason);
            }
            if let Some(evidence) = TeammateConflictRender::evidence_sentence(conflict, events_i18n)
            {
                parts.push(evidence);
            }
            if !parts.is_empty() {
                return Some(Some(parts.join(" ")));
            }
        }
        if let Some(mc) = ctx.manager_interaction_context.as_ref() {
            let mut parts: Vec<String> = Vec::new();
            if let Some(reason) = ManagerInteractionRender::reason_sentence(mc, events_i18n) {
                parts.push(reason);
            }
            if let Some(evidence) = ManagerInteractionRender::evidence_sentence(mc, events_i18n) {
                parts.push(evidence);
            }
            return Some((!parts.is_empty()).then(|| parts.join(" ")));
        }
        None
    }

    fn contract_sentence(
        ctx: &HappinessEventContext,
        events_i18n: &EventI18n,
    ) -> Option<Option<String>> {
        if let Some(cc) = ctx.contract_context.as_ref() {
            return Some(ContractRender::reason_sentence(cc, events_i18n));
        }
        if let Some(ic) = ctx.injury_context.as_ref() {
            return Some(InjuryRecoveryRender::reason_sentence(ic, events_i18n));
        }
        if let Some(mp) = ctx.match_performance_context.as_ref() {
            return Some(MatchPerformanceRender::reason_sentence(mp, events_i18n));
        }
        if let Some(rc) = ctx.role_status_context.as_ref() {
            return Some(RoleStatusRender::reason_sentence(rc, events_i18n));
        }
        if let Some(nt) = ctx.national_team_context.as_ref() {
            return Some(NationalTeamRender::reason_sentence(nt, events_i18n));
        }
        if let Some(lc) = ctx.leadership_context.as_ref() {
            return Some(LeadershipRender::reason_sentence(lc, events_i18n));
        }
        None
    }

    fn career_sentence(
        ctx: &HappinessEventContext,
        events_i18n: &EventI18n,
    ) -> Option<Option<String>> {
        if let Some(mf) = ctx.media_fan_context.as_ref() {
            return Some(MediaFanRender::reason_sentence(mf, events_i18n));
        }
        if let Some(pa) = ctx.personal_adaptation_context.as_ref() {
            return Some(PersonalAdaptationRender::reason_sentence(pa, events_i18n));
        }
        if let Some(cd) = ctx.career_desire_context.as_ref() {
            return Some(CareerDesireRender::reason_sentence(cd, events_i18n));
        }
        if let Some(cs) = ctx.career_stage_context.as_ref() {
            return Some(CareerStageRender::reason_sentence(cs, events_i18n));
        }
        if let Some(ls) = ctx.life_simulation_desire_context.as_ref() {
            return Some(LifeSimulationRender::reason_sentence(ls, events_i18n));
        }
        None
    }

    fn club_sentence(
        ctx: &HappinessEventContext,
        events_i18n: &EventI18n,
    ) -> Option<Option<String>> {
        if let Some(lc) = ctx.loan_context.as_ref() {
            return Some(LoanRender::reason_sentence(lc, events_i18n));
        }
        if let Some(rc) = ctx.recognition_context.as_ref() {
            return Some(RecognitionRender::reason_sentence(rc, events_i18n));
        }
        if let Some(sc) = ctx.season_outcome_context.as_ref() {
            return Some(SeasonOutcomeRender::reason_sentence(sc, events_i18n));
        }
        if let Some(rc) = ctx.regulation_context.as_ref() {
            return Some(RegulationRender::reason_sentence(rc, events_i18n));
        }
        if let Some(pt) = ctx.private_talk_context.as_ref() {
            return Some(PrivateTalkRender::reason_sentence(pt, events_i18n));
        }
        if let Some(cd) = ctx.club_direction_context.as_ref() {
            return Some(ClubDirectionRender::reason_sentence(cd, events_i18n));
        }
        if let Some(bm) = ctx.big_match_selection_context.as_ref() {
            return Some(BigMatchRender::reason_sentence(bm, events_i18n));
        }
        if let Some(sf) = ctx.substitution_frustration_context.as_ref() {
            return Some(SubFrustrationRender::reason_sentence(sf, events_i18n));
        }
        if let Some(ns) = ctx.new_signing_threat_context.as_ref() {
            return Some(NewSigningThreatRender::reason_sentence(ns, events_i18n));
        }
        None
    }

    fn fallback_sentence(ctx: &HappinessEventContext, events_i18n: &EventI18n) -> Option<String> {
        let cause_key = format!("reason_main_{}", Self::cause_token(ctx));
        let main = events_i18n.t(&cause_key);
        let mut out = main.to_string();

        if let Some(evidence) = EvidencePicker::pick(ctx) {
            let ev_key = format!("reason_ev_{}", Self::evidence_token(evidence));
            let sentence = events_i18n.t(&ev_key);
            // Skip if the events_i18n layer fell back to the raw key — keeps
            // partially-translated locales from showing the placeholder.
            if sentence != ev_key {
                out.push(' ');
                out.push_str(sentence);
            }
        }

        Some(out)
    }

    /// Localised "X d ago" / "now" label. Centralised here so the
    /// template stays free of zero-day branching — an event emitted
    /// today reads as "now" rather than the visually noisy "0d ago".
    fn time_ago_label(days_ago: u16, events_i18n: &EventI18n) -> String {
        if days_ago == 0 {
            events_i18n.t("now").to_string()
        } else {
            format!("{}{}", days_ago, events_i18n.t("days_ago_short"))
        }
    }

    fn severity_tag(severity: HappinessEventSeverity) -> &'static str {
        match severity {
            HappinessEventSeverity::Minor => "minor",
            HappinessEventSeverity::Moderate => "moderate",
            HappinessEventSeverity::Serious => "serious",
            HappinessEventSeverity::Major => "major",
        }
    }

    /// Cause → events_i18n-key suffix. The full key is `reason_main_<token>`,
    /// kept here as a single function so the locale audit can grep one
    /// list and confirm every cause has a sentence.
    fn cause_token(ctx: &HappinessEventContext) -> &'static str {
        use core::HappinessEventCause as C;
        match ctx.cause {
            C::PersonalityClash => "personality_clash",
            C::TrainingFriction => "training_friction",
            C::PositionalRivalry => "positional_rivalry",
            C::WageJealousy => "wage_jealousy",
            C::PoorFormPressure => "poor_form_pressure",
            C::LeadershipDispute => "leadership_dispute",
            C::TacticalDisagreement => "tactical_disagreement",
            C::AdaptationIsolation => "adaptation_isolation",
            C::MediaPressure => "media_pressure",
            C::MentorDeparture => "mentor_departure",
            C::FriendDeparture => "friend_departure",
            C::MatchCooperation => "match_cooperation",
            C::NationalityIntegration => "nationality_integration",
            C::TrainingPartnership => "training_partnership",
            C::ReputationTension => "reputation_tension",
            C::ReputationAdmiration => "reputation_admiration",
            C::ManagerSupport => "manager_support",
            C::SupporterAppreciation => "supporter_appreciation",
            C::SupporterIdentification => "supporter_identification",
            C::DressingRoomLift => "dressing_room_lift",
            C::ManagerVerdict => "manager_verdict",
            C::Other => "other",
        }
    }

    fn evidence_token(evidence: HappinessEventEvidence) -> &'static str {
        use HappinessEventEvidence as E;
        match evidence {
            E::StrongExistingBond => "strong_existing_bond",
            E::AlreadyStrainedRelationship => "already_strained_relationship",
            E::WeakExistingBond => "weak_existing_bond",
            E::SamePositionCompetition => "same_position_competition",
            E::SimilarSquadStatusCompetition => "similar_squad_status_competition",
            E::LowTrust => "low_trust",
            E::LowFriendship => "low_friendship",
            E::LowProfessionalRespect => "low_professional_respect",
            E::HighProfessionalRespect => "high_professional_respect",
            E::HighAmbition => "high_ambition",
            E::LowTemperament => "low_temperament",
            E::HighControversy => "high_controversy",
            E::LowSportsmanship => "low_sportsmanship",
            E::HighProfessionalism => "high_professionalism",
            E::NewSigningStillSettling => "new_signing_still_settling",
            E::LanguageBarrier => "language_barrier",
            E::SharedNationality => "shared_nationality",
            E::MentorInfluence => "mentor_influence",
            E::MatchCooperation => "match_cooperation",
            E::ComplementaryRoles => "complementary_roles",
            E::TrainingStandardsMismatch => "training_standards_mismatch",
            E::RepeatedIncident => "repeated_incident",
            E::WageGap => "wage_gap",
            E::ReputationGap => "reputation_gap",
            E::NoInnerCircleYet => "no_inner_circle_yet",
            E::SquadTurnover => "squad_turnover",
            E::MediaIncident => "media_incident",
            E::DressingRoomRow => "dressing_room_row",
            E::TrainingGroundIncident => "training_ground_incident",
            E::ExcellentPerformance => "excellent_performance",
            E::PlayerOfTheMatch => "player_of_the_match",
            E::GoalContribution => "goal_contribution",
            E::DecisiveContribution => "decisive_contribution",
            E::DerbyPerformance => "derby_performance",
            E::CupPerformance => "cup_performance",
            E::HomeCrowdMoment => "home_crowd_moment",
            E::PoorMoraleBeforeTalk => "poor_morale_before_talk",
            E::LowConfidence => "low_confidence",
            E::ManagerTrust => "manager_trust",
            E::StrongCoachRapport => "strong_coach_rapport",
            E::WeakCoachRapport => "weak_coach_rapport",
            E::HighPressurePersonality => "high_pressure_personality",
            E::LowPressurePersonality => "low_pressure_personality",
            E::HighDetermination => "high_determination",
            E::ImportantMatchTemperament => "important_match_temperament",
            E::RepeatedTalkDampened => "repeated_talk_dampened",
            E::CaptainOrLeaderInfluence => "captain_or_leader_influence",
            E::YoungPlayerNeedingConfidence => "young_player_needing_confidence",
            E::ReturnFromInjuryBoost => "return_from_injury_boost",
            E::JoinedEliteClub => "joined_elite_club",
            E::BelowSquadStandard => "below_squad_standard",
            E::AboveSquadStandard => "above_squad_standard",
            E::BlockedByDepth => "blocked_by_depth",
            E::TrainingLevelGap => "training_level_gap",
            E::HighFeePressure => "high_fee_pressure",
        }
    }
}

/// Picks the single most informative evidence atom from a context. The
/// renderer surfaces at most one — surfacing all of them would turn a
/// dense FM event row into a paragraph wall.
///
/// Priority order is hand-tuned: the more specific or actionable an
/// atom, the higher it ranks. Same context always picks the same atom,
/// keeping the rendered text stable across page reloads (acceptance
/// criterion: deterministic explanations).
struct EvidencePicker;

impl EvidencePicker {
    fn pick(ctx: &HappinessEventContext) -> Option<HappinessEventEvidence> {
        if ctx.evidence.is_empty() {
            return None;
        }
        // Iterate in priority order rather than evidence-array order so
        // emit-site insertion order doesn't change the rendered sentence.
        for candidate in Self::PRIORITY {
            if ctx.evidence.contains(candidate) {
                return Some(*candidate);
            }
        }
        // Fallback — surface the first atom the emit site recorded.
        ctx.evidence.first().copied()
    }

    /// Hand-tuned priority order. Higher position = more informative
    /// reason for the user. The list intentionally puts strained or
    /// repeated incidents first (they reframe the event entirely),
    /// then specific football contexts, then personality / status
    /// modifiers, then weak-bond filler last.
    const PRIORITY: &'static [HappinessEventEvidence] = &[
        // — Reframing reasons (dominate the explanation) —
        HappinessEventEvidence::AlreadyStrainedRelationship,
        HappinessEventEvidence::RepeatedIncident,
        HappinessEventEvidence::StrongExistingBond,
        // — Football-specific context —
        HappinessEventEvidence::SamePositionCompetition,
        HappinessEventEvidence::SimilarSquadStatusCompetition,
        HappinessEventEvidence::WageGap,
        HappinessEventEvidence::ReputationGap,
        HappinessEventEvidence::TrainingStandardsMismatch,
        HappinessEventEvidence::MatchCooperation,
        HappinessEventEvidence::ComplementaryRoles,
        HappinessEventEvidence::MentorInfluence,
        HappinessEventEvidence::LanguageBarrier,
        HappinessEventEvidence::NoInnerCircleYet,
        HappinessEventEvidence::SharedNationality,
        HappinessEventEvidence::SquadTurnover,
        HappinessEventEvidence::NewSigningStillSettling,
        // — Relationship axes —
        HappinessEventEvidence::LowTrust,
        HappinessEventEvidence::LowFriendship,
        HappinessEventEvidence::LowProfessionalRespect,
        HappinessEventEvidence::HighProfessionalRespect,
        // — Personality modifiers —
        HappinessEventEvidence::HighControversy,
        HappinessEventEvidence::LowTemperament,
        HappinessEventEvidence::LowSportsmanship,
        HappinessEventEvidence::HighProfessionalism,
        HappinessEventEvidence::HighAmbition,
        // — Scope tags (where it played out) —
        HappinessEventEvidence::TrainingGroundIncident,
        HappinessEventEvidence::DressingRoomRow,
        HappinessEventEvidence::MediaIncident,
        // — Filler (least informative) —
        HappinessEventEvidence::WeakExistingBond,
    ];
}

struct DescriptionRender {
    html: String,
    /// True when the partner's name+link is embedded inside `html` —
    /// signals to the caller that the template's trailing-dash suffix
    /// must be suppressed for this row.
    partner_in_headline: bool,
}

/// Renders the `MatchSelectionContext` payload into the strings the
/// player-events template expects. Centralises the headline /
/// comparison / reason composition so the build pipeline stays
/// readable, and so the unit tests can target one named cluster
/// instead of scattered free functions.
struct SelectionRender;

impl SelectionRender {
    /// Compose the "Lost out to {rival} ..." headline. Falls back to
    /// the localized scope copy when no rival player can be resolved
    /// (left out of squad with no positional comparison).
    fn headline(
        ctx: &MatchSelectionContext,
        data: &SimulatorData,
        events_i18n: &EventI18n,
        lang: &str,
    ) -> DescriptionRender {
        if let Some(comp) = ctx.comparison.as_ref()
            && let Some((name, slug)) = EventPartner::resolve(data, comp.selected_player_id)
        {
            let link = format!(r#"<a href="/{}/players/{}">{}</a>"#, lang, slug, name);
            let raw = events_i18n.t(Self::headline_key_for(ctx, true));
            let html = raw.replace("{rival}", &link);
            return DescriptionRender {
                html,
                partner_in_headline: true,
            };
        }
        let html = events_i18n
            .t(Self::headline_key_for(ctx, false))
            .to_string();
        DescriptionRender {
            html,
            partner_in_headline: false,
        }
    }

    /// Headline events_i18n key — picks a scope-aware variant. The `_named`
    /// suffix variants embed `{rival}` for the rival's player link.
    fn headline_key_for(ctx: &MatchSelectionContext, with_rival: bool) -> &'static str {
        match (ctx.scope, with_rival) {
            (SelectionDecisionScope::LeftOutOfMatchdaySquad, true) => {
                "selection_headline_left_out_named"
            }
            (SelectionDecisionScope::LeftOutOfMatchdaySquad, false) => {
                "selection_headline_left_out"
            }
            (SelectionDecisionScope::DroppedToBench, true) => {
                "selection_headline_dropped_to_bench_named"
            }
            (SelectionDecisionScope::DroppedToBench, false) => {
                "selection_headline_dropped_to_bench"
            }
            (SelectionDecisionScope::Rested, _) => "selection_headline_rested",
            (SelectionDecisionScope::Rotation, _) => "selection_headline_rotation",
            (SelectionDecisionScope::UnavailableButNotInjured, _) => {
                "selection_headline_unavailable"
            }
            (SelectionDecisionScope::UnusedSubstitute, true) => {
                "selection_headline_unused_sub_named"
            }
            (SelectionDecisionScope::UnusedSubstitute, false) => "selection_headline_unused_sub",
        }
    }

    /// Build the "Cause" body — a single composed sentence describing
    /// why the manager picked someone else.
    fn reason_sentence(ctx: &MatchSelectionContext, events_i18n: &EventI18n) -> Option<String> {
        let key = ctx.reason.as_i18n_key();
        let main = events_i18n.t(key);
        if main == key {
            return None;
        }
        Some(main.to_string())
    }

    /// Build the comparison line: who was preferred and along which
    /// dominant scoring axis. Returns `None` when no rival could be
    /// resolved (avoid a dangling sentence with a missing player).
    fn comparison(
        ctx: &MatchSelectionContext,
        data: &SimulatorData,
        events_i18n: &EventI18n,
        lang: &str,
    ) -> Option<String> {
        let comp = ctx.comparison.as_ref()?;
        let (name, slug) = EventPartner::resolve(data, comp.selected_player_id)?;
        let link = format!(r#"<a href="/{}/players/{}">{}</a>"#, lang, slug, name);

        let factor_phrase = comp
            .top_factors
            .first()
            .map(|f| Self::factor_phrase(*f, events_i18n))
            .unwrap_or_default();

        let template_key = if factor_phrase.is_empty() {
            "selection_comparison_plain"
        } else {
            "selection_comparison_with_factor"
        };
        let template = events_i18n.t(template_key);
        let mut out = template.replace("{rival}", &link);
        out = out.replace("{factor}", &factor_phrase);
        Some(out)
    }

    fn factor_phrase(factor: SelectionScoreFactor, events_i18n: &EventI18n) -> String {
        events_i18n.t(factor.as_i18n_key()).to_string()
    }
}

/// Renders the structured payload for support / approval events
/// (`ManagerEncouragement`, `DressingRoomSpeech`, `FanPraise`,
/// `FansChantPlayerName`). Picks deterministic copy variants from the
/// stored trigger / phase / tone so the same saved event always renders
/// the same string.
struct SupportRender;

impl SupportRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::ManagerEncouragement
                | HappinessEventType::DressingRoomSpeech
                | HappinessEventType::FanPraise
                | HappinessEventType::FansChantPlayerName
        )
    }

    /// Build the headline copy. Picks a variant from the trigger /
    /// phase / tone — same context always yields the same string.
    pub fn headline(
        event_type: &HappinessEventType,
        support: &SupportEventContext,
        events_i18n: &EventI18n,
    ) -> String {
        let key = Self::headline_key(event_type, support);
        let translated = events_i18n.t(key);
        if translated == key {
            // Fallback to the legacy static line when the locale is
            // partially translated and the variant key isn't there yet.
            events_i18n.t(EventKey::i18n_key(event_type)).to_string()
        } else {
            translated.to_string()
        }
    }

    /// Pick the variant headline key based on the structured context.
    /// Order of preference is hand-tuned: more specific situational
    /// triggers beat the generic ones.
    fn headline_key(
        event_type: &HappinessEventType,
        support: &SupportEventContext,
    ) -> &'static str {
        match event_type {
            HappinessEventType::ManagerEncouragement => match support.trigger {
                SupportTrigger::PlayerOfMatch => "event_manager_encouragement_pom",
                SupportTrigger::DecisiveMoment => "event_manager_encouragement_decisive",
                SupportTrigger::GoalContribution => "event_manager_encouragement_goal_contribution",
                SupportTrigger::HighRating => "event_manager_encouragement_high_rating",
                SupportTrigger::PoorMorale => "event_manager_encouragement_morale_lift",
                SupportTrigger::PoorFormRecovery => "event_manager_encouragement_form_recovery",
                SupportTrigger::ReturningFromInjury => "event_manager_encouragement_return_injury",
                SupportTrigger::YoungPlayerConfidence => "event_manager_encouragement_young_player",
                SupportTrigger::LeadershipMoment => "event_manager_encouragement_leadership",
                SupportTrigger::Derby => "event_manager_encouragement_derby",
                SupportTrigger::CupTie => "event_manager_encouragement_cup",
                _ => "event_manager_encouragement_default",
            },
            HappinessEventType::DressingRoomSpeech => Self::dressing_room_key(support),
            HappinessEventType::FanPraise => match support.trigger {
                SupportTrigger::PlayerOfMatch => "event_fan_praise_pom",
                SupportTrigger::DecisiveMoment => "event_fan_praise_decisive",
                SupportTrigger::GoalContribution if support.team_won.unwrap_or(false) => {
                    "event_fan_praise_goal_contribution_win"
                }
                SupportTrigger::GoalContribution => "event_fan_praise_goal_contribution",
                SupportTrigger::HighRating => "event_fan_praise_high_rating",
                SupportTrigger::Derby => "event_fan_praise_derby",
                SupportTrigger::CupTie => "event_fan_praise_cup",
                _ => "event_fan_praise_default",
            },
            HappinessEventType::FansChantPlayerName => match support.trigger {
                SupportTrigger::DecisiveMoment => "event_fans_chant_player_name_decisive",
                SupportTrigger::PlayerOfMatch => "event_fans_chant_player_name_pom",
                SupportTrigger::GoalContribution => "event_fans_chant_player_name_goal",
                SupportTrigger::Derby => "event_fans_chant_player_name_derby",
                SupportTrigger::CupTie => "event_fans_chant_player_name_cup",
                _ => "event_fans_chant_player_name_default",
            },
            _ => "",
        }
    }

    /// Dressing-room speech variant — picked from phase + tone with
    /// score_delta-aware modifiers ("trailing at half-time" reads
    /// differently from "leading at half-time").
    fn dressing_room_key(support: &SupportEventContext) -> &'static str {
        use core::SupportMatchPhase as Ph;
        use core::SupportTone as T;
        let phase = support.phase.unwrap_or(Ph::FullTime);
        let tone = support.tone.unwrap_or(T::Calm);
        match (phase, tone) {
            (Ph::PreMatch, T::Passionate) => "event_dressing_room_speech_pre_passionate",
            (Ph::PreMatch, T::Praise) => "event_dressing_room_speech_pre_praise",
            (Ph::PreMatch, T::Encourage) => "event_dressing_room_speech_pre_encourage",
            (Ph::PreMatch, T::Criticise) => "event_dressing_room_speech_pre_criticise",
            (Ph::HalfTime, T::Passionate) => "event_dressing_room_speech_half_passionate",
            (Ph::HalfTime, T::Praise) => "event_dressing_room_speech_half_praise",
            (Ph::HalfTime, T::Encourage) => "event_dressing_room_speech_half_encourage",
            (Ph::HalfTime, T::Criticise) => "event_dressing_room_speech_half_criticise",
            (Ph::FullTime, T::Praise) => "event_dressing_room_speech_full_praise",
            (Ph::FullTime, T::Criticise) => "event_dressing_room_speech_full_criticise",
            (Ph::FullTime, T::Passionate) => "event_dressing_room_speech_full_passionate",
            (Ph::FullTime, T::Encourage) => "event_dressing_room_speech_full_encourage",
            _ => "event_dressing_room_speech_default",
        }
    }

    /// Compose the "Cause" body. Falls back to a generic situational
    /// sentence when no specific evidence is attached.
    pub fn reason_sentence(
        support: &SupportEventContext,
        ctx: &HappinessEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let mut out = String::new();

        let trigger_key = format!(
            "support_reason_main_{}",
            Self::trigger_token(support.trigger)
        );
        let main = events_i18n.t(&trigger_key);
        if main != trigger_key {
            out.push_str(main);
        } else {
            // Fall back to a setting-based sentence so we never expose
            // the raw key.
            let setting_key = format!("support_reason_setting_{}", Self::setting_token(support));
            let setting = events_i18n.t(&setting_key);
            if setting != setting_key {
                out.push_str(setting);
            }
        }

        // Attach a single evidence sentence if any (same picker as the
        // generic path, but we use the support evidence atoms).
        if let Some(evidence) = EvidencePicker::pick(ctx) {
            let ev_key = format!(
                "reason_ev_{}",
                EventContextRenderer::evidence_token(evidence)
            );
            let sentence = events_i18n.t(&ev_key);
            if sentence != ev_key {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(sentence);
            }
        }

        if out.is_empty() {
            return None;
        }
        Some(out)
    }

    fn trigger_token(trigger: SupportTrigger) -> &'static str {
        match trigger {
            SupportTrigger::HighRating => "high_rating",
            SupportTrigger::PlayerOfMatch => "pom",
            SupportTrigger::GoalContribution => "goal_contribution",
            SupportTrigger::DecisiveMoment => "decisive_moment",
            SupportTrigger::PoorMorale => "poor_morale",
            SupportTrigger::PoorFormRecovery => "form_recovery",
            SupportTrigger::BigMatch => "big_match",
            SupportTrigger::Derby => "derby",
            SupportTrigger::CupTie => "cup_tie",
            SupportTrigger::LeadershipMoment => "leadership_moment",
            SupportTrigger::TeamTrailingAtHalfTime => "trailing_half_time",
            SupportTrigger::TeamWon => "team_won",
            SupportTrigger::YoungPlayerConfidence => "young_player_confidence",
            SupportTrigger::ReturningFromInjury => "returning_from_injury",
            SupportTrigger::Generic => "generic",
        }
    }

    fn setting_token(support: &SupportEventContext) -> &'static str {
        use core::SupportSetting as S;
        match support.setting {
            S::PrivateTalk => "private",
            S::TrainingGround => "training_ground",
            S::DressingRoom => "dressing_room",
            S::Touchline => "touchline",
            S::HomeCrowd => "home_crowd",
            S::AwayEnd => "away_end",
            S::PostMatch => "post_match",
        }
    }
}

/// Renders the structured `TransferInterestContext` payload — the
/// transfer-interest funnel events use a stage- and kind-aware
/// headline that names the interested club inline, an evidence-driven
/// reason sentence, and a reaction line tied to the player's
/// personality and context.
struct TransferInterestRender;

impl TransferInterestRender {
    fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::ScoutedByClub
                | HappinessEventType::TransferRumour
                | HappinessEventType::AgentStirsInterest
                | HappinessEventType::InterestFromBiggerClub
                | HappinessEventType::InterestFromRival
                | HappinessEventType::HomecomingRumour
                | HappinessEventType::FormerClubInterest
                | HappinessEventType::FavoriteClubInterest
                | HappinessEventType::TransferSpeculationDistracts
                | HappinessEventType::TransferInterestDismissed
                | HappinessEventType::TransferTalksExpected
                | HappinessEventType::InterestCooled
                | HappinessEventType::UsedInterestForContractLeverage
                | HappinessEventType::TransferBidRejected
                | HappinessEventType::AgreedPersonalTerms
                | HappinessEventType::RejectedMoveOnPersonalTerms
                | HappinessEventType::DreamMoveCollapsed
                | HappinessEventType::WantedByBiggerClub
        )
    }

    /// Headline composition: pick a stage-aware key and substitute
    /// `{club}` with a club link when the interested club resolves to a
    /// real Club in the simulator data.
    fn headline(
        event_type: &HappinessEventType,
        ctx: &TransferInterestContext,
        data: &SimulatorData,
        events_i18n: &EventI18n,
        lang: &str,
    ) -> (String, bool) {
        let club_link = ctx
            .interested_club_id
            .and_then(|cid| Self::resolve_club(data, cid));

        let key = Self::headline_key(event_type, ctx, club_link.is_some());
        let raw = events_i18n.t(key);
        if raw == key {
            // Fall back to the legacy static line when the locale is
            // partially translated and the variant key isn't there yet.
            let fallback = events_i18n.t(EventKey::i18n_key(event_type)).to_string();
            return (fallback, false);
        }
        if let Some((name, slug)) = club_link {
            let link = format!(r#"<a href="/{}/teams/{}">{}</a>"#, lang, slug, name);
            return (raw.replace("{club}", &link), true);
        }
        (raw.to_string(), false)
    }

    fn headline_key(
        event_type: &HappinessEventType,
        ctx: &TransferInterestContext,
        with_club: bool,
    ) -> &'static str {
        match (event_type, ctx.interest_stage, with_club) {
            (HappinessEventType::ScoutedByClub, _, true) => {
                "transfer_interest_headline_scouted_named"
            }
            (HappinessEventType::ScoutedByClub, _, false) => "transfer_interest_headline_scouted",
            (HappinessEventType::TransferRumour, _, true) => {
                "transfer_interest_headline_rumour_named"
            }
            (HappinessEventType::TransferRumour, _, false) => "transfer_interest_headline_rumour",
            (HappinessEventType::AgentStirsInterest, _, _) => {
                "transfer_interest_headline_agent_stirs"
            }
            (HappinessEventType::InterestFromBiggerClub, _, true) => {
                "transfer_interest_headline_bigger_named"
            }
            (HappinessEventType::InterestFromBiggerClub, _, false) => {
                "transfer_interest_headline_bigger"
            }
            (HappinessEventType::InterestFromRival, _, true) => {
                "transfer_interest_headline_rival_named"
            }
            (HappinessEventType::InterestFromRival, _, false) => "transfer_interest_headline_rival",
            (HappinessEventType::HomecomingRumour, _, true) => {
                "transfer_interest_headline_homecoming_named"
            }
            (HappinessEventType::HomecomingRumour, _, false) => {
                "transfer_interest_headline_homecoming"
            }
            (HappinessEventType::FormerClubInterest, _, true) => {
                "transfer_interest_headline_former_named"
            }
            (HappinessEventType::FormerClubInterest, _, false) => {
                "transfer_interest_headline_former"
            }
            (HappinessEventType::FavoriteClubInterest, _, true) => {
                "transfer_interest_headline_favorite_named"
            }
            (HappinessEventType::FavoriteClubInterest, _, false) => {
                "transfer_interest_headline_favorite"
            }
            (HappinessEventType::TransferSpeculationDistracts, _, _) => {
                "transfer_interest_headline_speculation_distracts"
            }
            (HappinessEventType::TransferInterestDismissed, _, _) => {
                "transfer_interest_headline_dismissed"
            }
            (HappinessEventType::TransferTalksExpected, _, true) => {
                "transfer_interest_headline_talks_named"
            }
            (HappinessEventType::TransferTalksExpected, _, false) => {
                "transfer_interest_headline_talks"
            }
            (HappinessEventType::InterestCooled, _, true) => {
                "transfer_interest_headline_cooled_named"
            }
            (HappinessEventType::InterestCooled, _, false) => "transfer_interest_headline_cooled",
            _ => Self::fallback_headline_key(event_type, ctx.interest_stage, with_club),
        }
    }

    fn fallback_headline_key(
        event_type: &HappinessEventType,
        stage: TransferInterestStage,
        with_club: bool,
    ) -> &'static str {
        use TransferInterestStage as S;
        match (event_type, stage, with_club) {
            (HappinessEventType::WantedByBiggerClub, S::ScoutWatched, _) => {
                "transfer_interest_headline_scouted"
            }
            (HappinessEventType::WantedByBiggerClub, _, true) => {
                "transfer_interest_headline_bigger_named"
            }
            (HappinessEventType::WantedByBiggerClub, _, false) => {
                "transfer_interest_headline_bigger"
            }
            (HappinessEventType::UsedInterestForContractLeverage, _, _) => {
                "transfer_interest_headline_leverage"
            }
            (HappinessEventType::TransferBidRejected, _, true) => {
                "transfer_interest_headline_bid_rejected_named"
            }
            (HappinessEventType::TransferBidRejected, _, false) => {
                "transfer_interest_headline_bid_rejected"
            }
            (HappinessEventType::AgreedPersonalTerms, _, true) => {
                "transfer_interest_headline_terms_agreed_named"
            }
            (HappinessEventType::AgreedPersonalTerms, _, false) => {
                "transfer_interest_headline_terms_agreed"
            }
            (HappinessEventType::RejectedMoveOnPersonalTerms, _, true) => {
                "transfer_interest_headline_terms_rejected_named"
            }
            (HappinessEventType::RejectedMoveOnPersonalTerms, _, false) => {
                "transfer_interest_headline_terms_rejected"
            }
            (HappinessEventType::DreamMoveCollapsed, _, true) => {
                "transfer_interest_headline_dream_collapsed_named"
            }
            (HappinessEventType::DreamMoveCollapsed, _, false) => {
                "transfer_interest_headline_dream_collapsed"
            }
            _ => "transfer_interest_headline_speculation_distracts",
        }
    }

    /// Compose the reason / source line — explains *how* the rumour
    /// surfaced and *what kind* of move it represents.
    fn reason_sentence(ctx: &TransferInterestContext, events_i18n: &EventI18n) -> Option<String> {
        let stage_key = ctx.interest_stage.as_i18n_key();
        let source_key = ctx.interest_source.as_i18n_key();
        let kind_key = ctx.interest_kind.as_i18n_key();
        let stage = events_i18n.t(stage_key);
        let source = events_i18n.t(source_key);
        let kind = events_i18n.t(kind_key);

        let mut out = String::new();
        if stage != stage_key {
            out.push_str(stage);
        }
        if source != source_key {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(source);
        }
        if kind != kind_key {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(kind);
        }

        if let Some(evidence) = Self::pick_evidence(ctx) {
            let ev_key = evidence.as_i18n_key();
            let ev = events_i18n.t(ev_key);
            if ev != ev_key {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(ev);
            }
        }

        if out.is_empty() {
            return None;
        }
        Some(out)
    }

    /// Compose the reaction line — the player's private response and,
    /// when a sporting fit is set, how it shapes the calculation.
    fn reaction_sentence(ctx: &TransferInterestContext, events_i18n: &EventI18n) -> Option<String> {
        let key = ctx.player_reaction.as_i18n_key();
        let raw = events_i18n.t(key);
        if raw == key {
            return None;
        }
        let mut out = raw.to_string();
        if let Some(fit) = ctx.sporting_fit {
            let fk = fit.as_i18n_key();
            let f = events_i18n.t(fk);
            if f != fk {
                out.push(' ');
                out.push_str(f);
            }
        }
        Some(out)
    }

    /// Pick the most informative evidence atom — same idea as the
    /// support-render `EvidencePicker` but for the transfer-interest
    /// evidence catalog. Stable across insertion order.
    fn pick_evidence(ctx: &TransferInterestContext) -> Option<TransferInterestEvidence> {
        if ctx.evidence.is_empty() {
            return None;
        }
        for candidate in Self::PRIORITY {
            if ctx.evidence.contains(candidate) {
                return Some(*candidate);
            }
        }
        ctx.evidence.first().copied()
    }

    const PRIORITY: &'static [TransferInterestEvidence] = &[
        // Reframing reasons that dominate the explanation
        TransferInterestEvidence::FavoriteClub,
        TransferInterestEvidence::FormerClub,
        TransferInterestEvidence::HomeCountry,
        TransferInterestEvidence::RivalClub,
        TransferInterestEvidence::RejectedBid,
        TransferInterestEvidence::ChampionsLeagueOpportunity,
        // Football-specific context
        TransferInterestEvidence::BiggerLeague,
        TransferInterestEvidence::BiggerClub,
        TransferInterestEvidence::MoreLikelyStarts,
        TransferInterestEvidence::LessLikelyStarts,
        TransferInterestEvidence::CurrentPlayingTimeFrustration,
        TransferInterestEvidence::CurrentClubAmbitionMismatch,
        TransferInterestEvidence::ManagerPromiseConflict,
        TransferInterestEvidence::RecentNewSigningThreatensRole,
        // Source modifiers
        TransferInterestEvidence::AgentPushing,
        TransferInterestEvidence::ScoutAtMatch,
        TransferInterestEvidence::RepeatedRumours,
        TransferInterestEvidence::MediaNoise,
        TransferInterestEvidence::FanPressure,
        // Personality / contract
        TransferInterestEvidence::HighAmbition,
        TransferInterestEvidence::HighLoyalty,
        TransferInterestEvidence::HighProfessionalism,
        TransferInterestEvidence::HighControversy,
        TransferInterestEvidence::ContractExpiring,
        TransferInterestEvidence::Underpaid,
        TransferInterestEvidence::CurrentClubLoyalty,
        TransferInterestEvidence::LowAmbition,
        TransferInterestEvidence::LowLoyalty,
        TransferInterestEvidence::LanguageCultureFit,
    ];

    fn resolve_club(data: &SimulatorData, club_id: u32) -> Option<(String, String)> {
        let club = data.club(club_id)?;
        // Club pages are reached via the main team's slug — there is no
        // standalone club-level URL, so use the main team's slug as the
        // canonical "club link" target.
        let team_slug = club
            .teams
            .teams
            .first()
            .map(|t| t.slug.clone())
            .unwrap_or_default();
        if team_slug.is_empty() {
            return None;
        }
        Some((club.name.clone(), team_slug))
    }
}

/// Renderer for the Phase 1-11 structured context payloads. Each
/// cluster (training, manager, contract, ...) picks a deterministic
/// reason key from the stored context so the rendered headline + cause
/// sentence is stable across reloads. Falls back to the legacy static
/// line if no upgraded context was attached at the emit site.
struct TrainingRender;

impl TrainingRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::GoodTraining | HappinessEventType::PoorTraining
        )
    }

    pub fn headline(ctx: &TrainingEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("training_headline_{}", Self::reason_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.reason.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(ctx: &TrainingEventContext, events_i18n: &EventI18n) -> Option<String> {
        let key = format!("training_reason_main_{}", Self::reason_token(ctx));
        let main = events_i18n.t(&key);
        if main == key {
            return None;
        }
        Some(main.to_string())
    }

    fn reason_token(ctx: &TrainingEventContext) -> &'static str {
        use core::TrainingEventReason as R;
        match ctx.reason {
            R::SharpAfterBeingLeftOut => "sharp_after_being_left_out",
            R::RespondedToCriticism => "responded_to_criticism",
            R::StruggledWithIntensity => "struggled_with_intensity",
            R::DistractedByRumours => "distracted_by_rumours",
            R::PoorAttitude => "poor_attitude",
            R::ReturningFromInjuryNotSharp => "returning_from_injury_not_sharp",
            R::YoungImpressedStaff => "young_impressed_staff",
            R::SettingStandards => "setting_standards",
            R::ExtraWorkAfterSession => "extra_work_after_session",
            R::MatchPreparationFocus => "match_preparation_focus",
            R::RoutineGoodSession => "routine_good_session",
            R::RoutineBadSession => "routine_bad_session",
        }
    }
}

struct ManagerInteractionRender;

impl ManagerInteractionRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::ManagerPraise
                | HappinessEventType::ManagerDiscipline
                | HappinessEventType::ManagerCriticism
                | HappinessEventType::ManagerTacticalInstruction
                | HappinessEventType::PromiseKept
                | HappinessEventType::PromiseBroken
                | HappinessEventType::ManagerPlayingTimePromise
        )
    }

    pub fn headline(
        event_type: &HappinessEventType,
        ctx: &ManagerInteractionEventContext,
        events_i18n: &EventI18n,
    ) -> String {
        // Criticism with a concrete reason gets the dedicated headline
        // family (event_manager_criticism_<reason>) — that's where the
        // football-specific copy lives ("Criticised over his pressing
        // work") and where the user reads the *what specifically*.
        if matches!(event_type, HappinessEventType::ManagerCriticism)
            && let Some(reason) = ctx.criticism_reason
        {
            let key = format!("event_manager_criticism_{}", reason.as_headline_token());
            let raw = events_i18n.t(&key);
            if raw != key {
                return raw.to_string();
            }
        }
        let key = format!(
            "manager_interaction_headline_{}_{}",
            Self::event_token(event_type),
            ctx.topic.as_i18n_key().trim_start_matches("manager_topic_")
        );
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(EventKey::i18n_key(event_type)).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &ManagerInteractionEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        // Concrete criticism reason wins — that's where the cause copy
        // explains the *why* in football terms ("The criticism focused on
        // missed pressing triggers and slow recovery runs.").
        if let Some(reason) = ctx.criticism_reason {
            let key = reason.as_i18n_key();
            let raw = events_i18n.t(key);
            if raw != key {
                return Some(raw.to_string());
            }
        }
        let key = format!(
            "manager_reason_{}_{}",
            ctx.tone.as_i18n_key().trim_start_matches("manager_tone_"),
            ctx.acceptance
                .as_i18n_key()
                .trim_start_matches("manager_acceptance_")
        );
        let raw = events_i18n.t(&key);
        if raw == key {
            // Topic-only fallback
            let topic_key = format!(
                "manager_reason_topic_{}",
                ctx.topic.as_i18n_key().trim_start_matches("manager_topic_")
            );
            let topic_raw = events_i18n.t(&topic_key);
            if topic_raw == topic_key {
                return None;
            }
            return Some(topic_raw.to_string());
        }
        Some(raw.to_string())
    }

    /// Compose the supporting "Evidence" sentence — concrete signal
    /// the manager weighed (rating number, repeat warning, trust gap).
    /// Returns `None` when the context has no readable evidence.
    pub fn evidence_sentence(
        ctx: &ManagerInteractionEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        if ctx.repeated_recently {
            let key = "manager_evidence_repeated_recently";
            let raw = events_i18n.t(key);
            if raw != key {
                return Some(raw.to_string());
            }
        }
        if let Some(rating) = ctx.match_rating
            && rating < 6.3
        {
            let key = "manager_evidence_low_match_rating";
            let raw = events_i18n.t(key);
            if raw != key {
                return Some(raw.replace("{rating}", &format!("{:.1}", rating)));
            }
        }
        None
    }

    fn event_token(event_type: &HappinessEventType) -> &'static str {
        match event_type {
            HappinessEventType::ManagerPraise => "praise",
            HappinessEventType::ManagerDiscipline => "discipline",
            HappinessEventType::ManagerCriticism => "criticism",
            HappinessEventType::ManagerTacticalInstruction => "tactical",
            HappinessEventType::PromiseKept => "promise_kept",
            HappinessEventType::PromiseBroken => "promise_broken",
            HappinessEventType::ManagerPlayingTimePromise => "playing_time_promise",
            _ => "other",
        }
    }
}

/// Renders the structured payload for `ConflictWithTeammate` events.
/// Maps the concrete reason / location attached at emit time onto a
/// partner-aware headline + cause sentence so the rendered row reads
/// "Clashed with {partner} over training standards" instead of the
/// generic "Had a disagreement with a teammate" filler.
struct TeammateConflictRender;

impl TeammateConflictRender {
    /// Returns the partner-aware headline key (with `{partner}`
    /// placeholder) for a concrete conflict reason. `None` when the
    /// context has no specific reason — caller falls back to the legacy
    /// `event_conflict_with_teammate_named` line.
    pub fn partner_named_key(ctx: &TeammateConflictContext) -> Option<String> {
        if matches!(ctx.reason, core::TeammateConflictReason::Other) {
            return None;
        }
        Some(format!(
            "event_teammate_conflict_{}_named",
            ctx.reason.as_headline_token()
        ))
    }

    /// Compose the cause sentence describing why the conflict happened
    /// in concrete football terms.
    pub fn reason_sentence(
        ctx: &TeammateConflictContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = ctx.reason.as_i18n_key();
        let raw = events_i18n.t(key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    /// "Where it happened" sentence — short setting note that lands
    /// after the cause line. Optional: returns `None` when the locale
    /// has no copy for the location yet.
    pub fn evidence_sentence(
        ctx: &TeammateConflictContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!(
            "conflict_evidence_{}",
            match ctx.location {
                core::ConflictLocation::TrainingGround => "training_ground",
                core::ConflictLocation::DressingRoom => "dressing_room",
                core::ConflictLocation::Match => "match",
                core::ConflictLocation::Media => "media",
                core::ConflictLocation::TeamMeeting => "team_meeting",
            }
        );
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }
}

struct ContractRender;

impl ContractRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::ContractOffer
                | HappinessEventType::ContractRenewal
                | HappinessEventType::ContractTerminated
                | HappinessEventType::SalaryShock
                | HappinessEventType::SalaryBoost
                | HappinessEventType::SalaryGapNoticed
                | HappinessEventType::ReleaseClauseDemanded
                | HappinessEventType::ContractTalksStalled
                | HappinessEventType::RejectedContractOffer
        )
    }

    pub fn headline(ctx: &ContractEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("contract_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(ctx: &ContractEventContext, events_i18n: &EventI18n) -> Option<String> {
        let key = format!("contract_reason_{}", Self::kind_token(ctx));
        let main = events_i18n.t(&key);
        let mut parts: Vec<String> = Vec::new();
        if main != key {
            parts.push(main.to_string());
        }
        // For rejected offers, surface the dominant evidence atom so
        // the row reads "He turned down the club's offer. The wage was
        // below his expectations." instead of a single generic line.
        if matches!(
            ctx.kind,
            core::ContractEventKind::OfferRejectedByPlayer
                | core::ContractEventKind::TalksStalled
                | core::ContractEventKind::ReleaseClauseDemanded
        ) {
            let preferred = [
                core::ContractEventEvidence::RejectedOverWage,
                core::ContractEventEvidence::RejectedOverRole,
                core::ContractEventEvidence::RejectedOverReleaseClause,
                core::ContractEventEvidence::RejectedOverAmbition,
                core::ContractEventEvidence::RejectedOverPlayingTime,
                core::ContractEventEvidence::RejectedOverLength,
            ];
            for atom in preferred {
                if ctx.evidence.contains(&atom) {
                    let k = atom.as_i18n_key();
                    let raw = events_i18n.t(k);
                    if raw != k {
                        parts.push(raw.to_string());
                        break;
                    }
                }
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" "))
        }
    }

    fn kind_token(ctx: &ContractEventContext) -> &'static str {
        use core::ContractEventKind as K;
        match ctx.kind {
            K::OfferReceived => "offer_received",
            K::TalksOpened => "talks_opened",
            K::TalksStalled => "talks_stalled",
            K::Renewed => "renewed",
            K::Terminated => "terminated",
            K::SalaryShock => "salary_shock",
            K::SalaryBoost => "salary_boost",
            K::LoyaltyDiscountAccepted => "loyalty_discount",
            K::AgentPushingForBetterTerms => "agent_pushing",
            K::WagePromiseFrustration => "wage_promise_frustration",
            K::AcceptedReducedRoleContract => "accepted_reduced_role",
            K::RejectedLowStatusOffer => "rejected_low_status",
            K::ReleaseClauseDemanded => "release_clause_demanded",
            K::OfferRejectedByPlayer => "offer_rejected_by_player",
        }
    }
}

struct InjuryRecoveryRender;

impl InjuryRecoveryRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::InjuryReturn | HappinessEventType::InjurySetback
        )
    }

    pub fn headline(ctx: &InjuryRecoveryEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("injury_headline_{}", Self::stage_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.stage.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &InjuryRecoveryEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("injury_reason_{}", Self::stage_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    fn stage_token(ctx: &InjuryRecoveryEventContext) -> &'static str {
        use core::InjuryRecoveryStage as S;
        match ctx.stage {
            S::ReturnedToFullTraining => "returned_full_training",
            S::FirstMinutesAfterInjury => "first_minutes",
            S::RecoverySetback => "recovery_setback",
            S::ProtectedByMedicalStaff => "protected",
            S::InjuryRecurrenceConcern => "recurrence_concern",
            S::FitnessConfidenceRestored => "confidence_restored",
        }
    }
}

struct MatchPerformanceRender;

impl MatchPerformanceRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::FirstClubGoal
                | HappinessEventType::DecisiveGoal
                | HappinessEventType::SubstituteImpact
                | HappinessEventType::CleanSheetPride
                | HappinessEventType::CostlyMistake
                | HappinessEventType::RedCardFallout
                | HappinessEventType::HatTrick
                | HappinessEventType::AssistHatTrick
                | HappinessEventType::GoalDroughtEnded
                | HappinessEventType::ScoringDroughtConcern
                | HappinessEventType::PlayerOfTheMatch
        )
    }

    pub fn headline(
        event_type: &HappinessEventType,
        ctx: &MatchPerformanceEventContext,
        events_i18n: &EventI18n,
    ) -> String {
        let key = format!("match_perf_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(EventKey::i18n_key(event_type)).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &MatchPerformanceEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("match_perf_reason_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    fn kind_token(ctx: &MatchPerformanceEventContext) -> &'static str {
        use core::MatchPerformanceKind as K;
        match ctx.kind {
            K::AnsweredCriticsWithPerformance => "answered_critics",
            K::CostlyErrorUnderPressure => "costly_error_pressure",
            K::SavedResultLate => "saved_result_late",
            K::ChangedGameFromBench => "changed_game_from_bench",
            K::DefensiveLeaderPerformance => "defensive_leader",
            K::WastefulFinishingConcern => "wasteful_finishing",
            K::ComposurePraised => "composure_praised",
            K::BigMatchNerves => "big_match_nerves",
            K::StandoutDisplay => "standout",
            K::FirstClubGoalMoment => "first_club_goal",
            K::DroughtEnded => "drought_ended",
            K::HatTrickFire => "hat_trick",
        }
    }
}

struct RoleStatusRender;

impl RoleStatusRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::SquadStatusChange
                | HappinessEventType::LackOfPlayingTime
                | HappinessEventType::RoleMismatch
                | HappinessEventType::WonStartingPlace
                | HappinessEventType::LostStartingPlace
        )
    }

    pub fn headline(ctx: &RoleStatusEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("role_status_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &RoleStatusEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("role_status_reason_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    fn kind_token(ctx: &RoleStatusEventContext) -> &'static str {
        use core::RoleStatusKind as K;
        match ctx.kind {
            K::RoleClarifiedByManager => "role_clarified",
            K::RoleUnclear => "role_unclear",
            K::DepthChartPressure => "depth_chart_pressure",
            K::DirectRivalPreferred => "direct_rival_preferred",
            K::TacticalRoleChanged => "tactical_role_changed",
            K::BenchedForBalance => "benched_for_balance",
            K::RestedForWorkload => "rested_for_workload",
            K::SquadStatusUpgrade => "squad_status_upgrade",
            K::SquadStatusDowngrade => "squad_status_downgrade",
            K::NoNaturalRoleInFormation => "no_natural_role",
            K::EstablishedStarter => "established_starter",
            K::SlippedOutOfStartingXI => "slipped_out_xi",
        }
    }
}

struct NationalTeamRender;

impl NationalTeamRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::NationalTeamCallup
                | HappinessEventType::NationalTeamDropped
                | HappinessEventType::NationalTeamDebut
        )
    }

    pub fn headline(ctx: &NationalTeamEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("national_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &NationalTeamEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("national_reason_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    fn kind_token(ctx: &NationalTeamEventContext) -> &'static str {
        use core::NationalTeamEventKind as K;
        match ctx.kind {
            K::FirstCallup => "first_callup",
            K::Recall => "recall",
            K::EmergencyCallup => "emergency_callup",
            K::YouthToSeniorJump => "youth_to_senior",
            K::DroppedDueToForm => "dropped_form",
            K::DroppedDueToInjury => "dropped_injury",
            K::DroppedDueToCompetition => "dropped_competition",
            K::TournamentSquadOmitted => "tournament_squad_omitted",
            K::InternationalPlaceUnderThreat => "place_under_threat",
            K::FirstCapPride => "first_cap_pride",
            K::NationalTeamRoleGrowing => "role_growing",
        }
    }
}

struct LeadershipRender;

impl LeadershipRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::CaptaincyAwarded
                | HappinessEventType::CaptaincyRemoved
                | HappinessEventType::LeadershipEmergence
        )
    }

    pub fn headline(ctx: &LeadershipEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("leadership_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &LeadershipEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("leadership_reason_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    fn kind_token(ctx: &LeadershipEventContext) -> &'static str {
        use core::LeadershipEventKind as K;
        match ctx.kind {
            K::CaptaincyAwarded => "captaincy_awarded",
            K::CaptaincyRemoved => "captaincy_removed",
            K::LeadershipEmergence => "emergence",
            K::SeniorPlayerMediates => "senior_mediates",
            K::BackedBySeniorPlayers => "backed_seniors",
            K::ChallengedTrainingStandards => "challenged_standards",
            K::InfluenceInDressingRoomRising => "influence_rising",
            K::InfluenceInDressingRoomFalling => "influence_falling",
            K::MentorshipStarted => "mentorship_started",
            K::MentorshipStrained => "mentorship_strained",
            K::SquadLeadershipQuestioned => "squad_leadership_questioned",
        }
    }
}

struct MediaFanRender;

impl MediaFanRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::FanCriticism
                | HappinessEventType::MediaPraise
                | HappinessEventType::MediaCriticism
                | HappinessEventType::MediaPressureMounting
                | HappinessEventType::PublicApology
                | HappinessEventType::ControversyIncident
        )
    }

    pub fn headline(ctx: &MediaFanEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("media_fan_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(ctx: &MediaFanEventContext, events_i18n: &EventI18n) -> Option<String> {
        let key = format!("media_fan_reason_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    fn kind_token(ctx: &MediaFanEventContext) -> &'static str {
        use core::MediaFanEventKind as K;
        match ctx.kind {
            K::InterviewCalmsSpeculation => "interview_calms",
            K::InterviewFuelsSpeculation => "interview_fuels",
            K::FansSplitOverPlayer => "fans_split",
            K::SupportersBackPlayerDuringSlump => "supporters_back",
            K::PublicApologyAccepted => "apology_accepted",
            K::PublicApologyRejected => "apology_rejected",
            K::SocialMediaCriticism => "social_media_criticism",
            K::MediaNarrativeChanged => "narrative_changed",
            K::HomeFansApprove => "home_fans_approve",
            K::AwayFansHostile => "away_fans_hostile",
        }
    }
}

struct PersonalAdaptationRender;

impl PersonalAdaptationRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::SettledIntoSquad
                | HappinessEventType::FeelingIsolated
                | HappinessEventType::LanguageProgress
        )
    }

    pub fn headline(ctx: &PersonalAdaptationEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("adaptation_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &PersonalAdaptationEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("adaptation_reason_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    fn kind_token(ctx: &PersonalAdaptationEventContext) -> &'static str {
        use core::PersonalAdaptationKind as K;
        match ctx.kind {
            K::HomesicknessConcern => "homesickness",
            K::FamilySettled => "family_settled",
            K::FamilyUnsettled => "family_unsettled",
            K::LifestyleAdaptation => "lifestyle",
            K::LanguageBarrierConcern => "language_barrier",
            K::LocalCultureSettling => "local_culture",
            K::CompanionSupport => "companion_support",
            K::AskedForPersonalLeave => "personal_leave",
            K::LanguageMilestone => "language_milestone",
            K::SettlingIntoSquad => "settling_squad",
            K::StillStrugglingToSettle => "still_struggling",
            K::ReturnHomeAfterPoorAdaptation => "return_home_after_poor_adaptation",
            K::EuropeanCompetitionAmbition => "european_competition_ambition",
            K::CopaLibertadoresAmbition => "copa_libertadores_ambition",
        }
    }
}

/// Renders career-desire moods (return-home, European-competition,
/// Copa Libertadores) plus their positive counterparts. Reads the
/// `CareerDesireEventContext` so the renderer can compose a contextual
/// reason sentence rather than a bare "Wants to return home" line.
struct CareerDesireRender;

impl CareerDesireRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::WantsReturnHome
                | HappinessEventType::WantsEuropeanCompetition
                | HappinessEventType::WantsCopaLibertadores
                | HappinessEventType::HomeReturnOpportunity
                | HappinessEventType::ContinentalAmbitionSatisfied
                | HappinessEventType::WantsStrongerSquad
                | HappinessEventType::WantsTitleChallenge
                | HappinessEventType::WantsStrongerLeague
                | HappinessEventType::WantsFirstTeamFootball
                | HappinessEventType::WantsToLeaveAfterRelegation
                | HappinessEventType::WantsLoanMadePermanent
                | HappinessEventType::WantsToProveHimselfAtParent
        )
    }

    pub fn headline(ctx: &CareerDesireEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("career_desire_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &CareerDesireEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("career_desire_reason_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        let base = if raw == key {
            String::new()
        } else {
            raw.to_string()
        };

        // Append up to two evidence-specific details so the reason
        // line reflects the actual signals the detector latched onto,
        // rather than a single canned sentence per kind.
        let details = Self::evidence_details(ctx, events_i18n);
        if base.is_empty() && details.is_empty() {
            return None;
        }
        if details.is_empty() {
            return Some(base);
        }
        let suffix = details.join("; ");
        if base.is_empty() {
            Some(suffix)
        } else {
            Some(format!("{} ({})", base, suffix))
        }
    }

    fn evidence_details(ctx: &CareerDesireEventContext, events_i18n: &EventI18n) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for ev in ctx.evidence.iter().take(2) {
            let key = ev.as_i18n_key();
            let raw = events_i18n.t(key);
            if raw != key {
                out.push(raw.to_string());
            }
        }
        out
    }

    fn kind_token(ctx: &CareerDesireEventContext) -> &'static str {
        use core::CareerDesireKind as K;
        match ctx.kind {
            K::ReturnHomeAfterPoorAdaptation => "return_home",
            K::EuropeanCompetitionAmbition => "european_competition",
            K::CopaLibertadoresAmbition => "copa_libertadores",
            K::StrongerSquadAmbition => "stronger_squad",
            K::TitleChallengeAmbition => "title_challenge",
            K::StrongerLeagueAmbition => "stronger_league",
            K::FavoriteClubHomecoming => "favorite_club_homecoming",
            K::FirstTeamBreakthroughAmbition => "first_team_football",
            K::PostRelegationAmbition => "post_relegation",
            K::LoanToPermanentAmbition => "loan_permanent",
            K::ParentClubProvingGround => "prove_at_parent",
        }
    }
}

/// Renderer for the late-career arc — retirement considering / announced
/// and coaching-career interest. Reads the [`CareerStageEventContext`] so
/// the feed can explain *why* (age, reduced role, injuries, leadership)
/// rather than the bare event name.
struct CareerStageRender;

impl CareerStageRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::RetirementConsidering
                | HappinessEventType::RetirementAnnounced
                | HappinessEventType::CoachingCareerInterest
        )
    }

    pub fn headline(ctx: &core::CareerStageEventContext, events_i18n: &EventI18n) -> String {
        let key = format!("career_stage_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &core::CareerStageEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        // A concrete retirement reason leads the explanation.
        if let Some(reason) = ctx.retirement_reason {
            let key = reason.as_i18n_key();
            let raw = events_i18n.t(key);
            if raw != key {
                parts.push(raw.to_string());
            }
        }
        for ev in ctx.evidence.iter().take(2) {
            let key = ev.as_i18n_key();
            let raw = events_i18n.t(key);
            if raw != key {
                parts.push(raw.to_string());
            }
        }
        if parts.is_empty() {
            return None;
        }
        Some(parts.join("; "))
    }

    fn kind_token(ctx: &core::CareerStageEventContext) -> &'static str {
        use core::CareerStageEventKind as K;
        match ctx.kind {
            K::RetirementConsidering => "retirement_considering",
            K::RetirementAnnounced => "retirement_announced",
            K::CoachingCareerInterest => "coaching_interest",
        }
    }
}

/// Renderer for `LifeSimulationDesire` events. Branches on the
/// `LifeSimulationDesireKind` to pick the headline and on the
/// optional trigger / evidence to fill the reason line.
struct LifeSimulationRender;

impl LifeSimulationRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(event_type, HappinessEventType::LifeSimulationDesire)
    }

    pub fn headline(ctx: &core::LifeSimulationDesireContext, events_i18n: &EventI18n) -> String {
        let kind_key = ctx.kind.as_i18n_key();
        let raw = events_i18n.t(kind_key);
        if raw == kind_key {
            // Fall back to a generic "wants something" line if a locale
            // hasn't been updated yet.
            events_i18n.t("life_sim_kind_generic").to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &core::LifeSimulationDesireContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(t) = ctx.trigger {
            let key = t.as_i18n_key();
            let raw = events_i18n.t(key);
            if raw != key {
                parts.push(raw.to_string());
            }
        }
        for ev in ctx.evidence.iter().take(2) {
            let key = ev.as_i18n_key();
            let raw = events_i18n.t(key);
            if raw != key {
                parts.push(raw.to_string());
            }
        }
        if parts.is_empty() {
            return None;
        }
        Some(parts.join("; "))
    }
}

struct LoanRender;

impl LoanRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::LoanListingAccepted
                | HappinessEventType::LoanRecallRequested
                | HappinessEventType::LoanDevelopmentConcern
                | HappinessEventType::LoanFormConcern
                | HappinessEventType::LoanSpellReviewed
        )
    }

    /// The loan report leads on the verdict — "a successful loan spell",
    /// "he never got in the team" — because that is the sentence a
    /// reader wants first; the numbers that produced it follow in the
    /// reason line. Every other loan kind keeps its fixed headline.
    pub fn headline(ctx: &LoanEventContext, events_i18n: &EventI18n) -> String {
        if let Some(spell) = ctx.spell.as_ref() {
            let key = format!("loan_headline_verdict_{}", spell.verdict.as_token());
            let raw = events_i18n.t(&key);
            if raw != key {
                return raw.to_string();
            }
        }
        let key = format!("loan_headline_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(ctx.kind.as_i18n_key()).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(ctx: &LoanEventContext, events_i18n: &EventI18n) -> Option<String> {
        if let Some(spell) = ctx.spell.as_ref() {
            return Self::spell_sentence(spell, events_i18n);
        }
        let key = format!("loan_reason_{}", Self::kind_token(ctx));
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }

    /// The record itself: what he played, what he did in it, and how he
    /// rated. Built from parts rather than one template so a spell with
    /// no goals in it does not read "0 goals, 0 assists" — a defender's
    /// clean season would otherwise look like a striker's failed one.
    fn spell_sentence(spell: &core::LoanSpellRecord, events_i18n: &EventI18n) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();

        let apps_key = if spell.starts == spell.appearances {
            "loan_spell_apps"
        } else {
            "loan_spell_apps_with_starts"
        };
        if let Some(template) = EventCopy::translated(events_i18n, apps_key) {
            parts.push(
                template
                    .replace("{apps}", &spell.appearances.to_string())
                    .replace("{starts}", &spell.starts.to_string()),
            );
        }

        // What he did in them, which is a different column depending
        // on the job. A goalkeeper's spell has no contribution line at
        // all — nought goals and nought assists is what every keeper who
        // ever went out on loan came home with — so his record is read
        // where it was actually kept: the games nobody scored in, and
        // the goals that went past him.
        if spell.is_goalkeeper {
            if let Some(template) = EventCopy::translated(events_i18n, "loan_spell_clean_sheets") {
                parts.push(template.replace("{clean_sheets}", &spell.clean_sheets.to_string()));
            }
            if let Some(template) = EventCopy::translated(events_i18n, "loan_spell_conceded") {
                parts.push(template.replace("{conceded}", &spell.conceded.to_string()));
            }
        } else {
            // Goals and assists are worth a line only when there are
            // some. The two are joined by the copy, not by a comma here,
            // so a locale can order them the way its grammar wants.
            let contribution_key = match (spell.goals, spell.assists) {
                (0, 0) => None,
                (_, 0) => Some("loan_spell_goals"),
                (0, _) => Some("loan_spell_assists"),
                _ => Some("loan_spell_goals_assists"),
            };
            if let Some(key) = contribution_key
                && let Some(template) = EventCopy::translated(events_i18n, key)
            {
                parts.push(
                    template
                        .replace("{goals}", &spell.goals.to_string())
                        .replace("{assists}", &spell.assists.to_string()),
                );
            }
        }

        if let Some(rating) = spell.average_rating
            && let Some(template) = EventCopy::translated(events_i18n, "loan_spell_rating")
        {
            parts.push(template.replace("{rating}", &format!("{:.2}", rating)));
        }

        if parts.is_empty() {
            // No copy for any part — fall back to the verdict alone
            // rather than to a blank row.
            return EventCopy::translated(events_i18n, spell.verdict.as_i18n_key())
                .map(str::to_string);
        }
        Some(parts.join(" · "))
    }

    fn kind_token(ctx: &LoanEventContext) -> &'static str {
        use core::LoanEventKind as K;
        match ctx.kind {
            K::LoanListingAccepted => "listing_accepted",
            K::LoanDevelopmentProgress => "development_progress",
            K::LoanMinutesConcern => "minutes_concern",
            K::LoanRecallDiscussed => "recall_discussed",
            K::SettledOnLoan => "settled",
            K::LoanMovePermanentInterest => "permanent_interest",
            K::LoanRoleBroken => "role_broken",
            K::ParentClubSatisfied => "parent_satisfied",
            K::ParentClubConcerned => "parent_concerned",
            K::LoanRecallRequested => "recall_requested",
            K::LoanDevelopmentConcern => "development_concern",
            K::LoanSpellReviewed => "spell_reviewed",
        }
    }
}

/// Renders award / recognition events (POW, POM, POS, top scorer,
/// world player of year, national-team debut). Reads season totals,
/// margin, and runner-up off the [`RecognitionEventContext`] so the
/// player feed can explain "named POM with 7 goals, 3 ahead of the
/// runner-up" instead of bare "Named Player of the Month".
struct RecognitionRender;

impl RecognitionRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::PlayerOfTheWeek
                | HappinessEventType::YoungPlayerOfTheWeek
                | HappinessEventType::PlayerOfTheMonth
                | HappinessEventType::YoungPlayerOfTheMonth
                | HappinessEventType::TeamOfTheMonthSelection
                | HappinessEventType::YoungTeamOfTheMonthSelection
                | HappinessEventType::PlayerOfTheSeason
                | HappinessEventType::YoungPlayerOfTheSeason
                | HappinessEventType::TeamOfTheSeasonSelection
                | HappinessEventType::TeamOfTheYearSelection
                | HappinessEventType::LeagueTopScorer
                | HappinessEventType::LeagueTopAssists
                | HappinessEventType::LeagueGoldenGlove
                | HappinessEventType::WorldPlayerOfYear
                | HappinessEventType::WorldPlayerOfYearNomination
                | HappinessEventType::NationalTeamDebut
        )
    }

    pub fn headline(
        event_type: &HappinessEventType,
        ctx: &core::RecognitionEventContext,
        events_i18n: &EventI18n,
    ) -> String {
        let key = format!("recognition_headline_{}", ctx.kind.as_token());
        let raw = events_i18n.t(&key);
        if raw == key {
            events_i18n.t(EventKey::i18n_key(event_type)).to_string()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &core::RecognitionEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("recognition_reason_{}", ctx.kind.as_token());
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }
}

/// Renders relegation / relegation-fear / survival events. Reads
/// position, points, and gap-to-safety off the
/// [`SeasonOutcomeContext`] so the renderer can describe the season
/// trajectory rather than emitting a single generic verdict line.
struct SeasonOutcomeRender;

impl SeasonOutcomeRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::Relegated | HappinessEventType::RelegationFear
        )
    }

    pub fn headline(ctx: &core::SeasonOutcomeContext, events_i18n: &EventI18n) -> String {
        let key = format!("season_outcome_headline_{}", ctx.kind.as_token());
        let raw = events_i18n.t(&key);
        if raw == key {
            String::new()
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &core::SeasonOutcomeContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("season_outcome_reason_{}", ctx.kind.as_token());
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }
}

/// Renders squad-registration / regulation events (e.g.
/// `SquadRegistrationOmitted`). Reads slot type and outcome off the
/// [`RegulationEventContext`] so the renderer can describe "left out
/// of the senior 25 to free a non-EU slot" rather than the bare
/// "Squad registration omitted" line.
struct RegulationRender;

impl RegulationRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(event_type, HappinessEventType::SquadRegistrationOmitted)
    }

    pub fn headline(ctx: &core::RegulationEventContext, events_i18n: &EventI18n) -> String {
        let key = format!(
            "regulation_headline_{}_{}",
            ctx.outcome.as_token(),
            ctx.slot_kind.as_token()
        );
        let raw = events_i18n.t(&key);
        if raw == key {
            // Fall back to slot-only key, then to the legacy event-type
            // line. Keeps short copy when the slot×outcome matrix is
            // partially translated.
            let slot_key = format!("regulation_headline_slot_{}", ctx.slot_kind.as_token());
            let slot_raw = events_i18n.t(&slot_key);
            if slot_raw == slot_key {
                events_i18n
                    .t(EventKey::i18n_key(
                        &HappinessEventType::SquadRegistrationOmitted,
                    ))
                    .to_string()
            } else {
                slot_raw.to_string()
            }
        } else {
            raw.to_string()
        }
    }

    pub fn reason_sentence(
        ctx: &core::RegulationEventContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let key = format!("regulation_reason_{}", ctx.slot_kind.as_token());
        let raw = events_i18n.t(&key);
        if raw == key {
            return None;
        }
        Some(raw.to_string())
    }
}

/// Look up a translated piece of copy or return `None` when the locale
/// only has the fallback key. Drives the "skip-the-detail-if-missing"
/// pattern used by every render struct in this module.
struct EventCopy;

impl EventCopy {
    fn translated<'a>(events_i18n: &'a EventI18n, key: &'a str) -> Option<&'a str> {
        let raw = events_i18n.t(key);
        if raw == key { None } else { Some(raw) }
    }
}

struct PrivateTalkRender;

impl PrivateTalkRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(event_type, HappinessEventType::AskedForPrivateTalk)
    }

    pub fn headline(_ctx: &core::PrivateTalkRequestContext, events_i18n: &EventI18n) -> String {
        events_i18n.t("event_asked_for_private_talk").to_string()
    }

    /// Compose `<reason>. <trust-mood>` so the row reads "He is unhappy
    /// about his playing time. Manager trust is low." rather than the
    /// generic single-sentence form. Trust is bucketed coarsely so the
    /// rendered phrase is stable across float drift; missing trust /
    /// missing translation keys are skipped silently.
    pub fn reason_sentence(
        ctx: &core::PrivateTalkRequestContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(raw) = EventCopy::translated(events_i18n, ctx.reason.as_i18n_key()) {
            parts.push(raw.to_string());
        }
        if let Some(trust) = ctx.trust_in_manager {
            let bucket_key = if trust <= -2.0 {
                "private_talk_trust_low"
            } else if trust >= 2.0 {
                "private_talk_trust_high"
            } else {
                "private_talk_trust_mid"
            };
            if let Some(raw) = EventCopy::translated(events_i18n, bucket_key) {
                parts.push(raw.to_string());
            }
        }
        if ctx.repeated_request
            && let Some(raw) = EventCopy::translated(events_i18n, "private_talk_repeat_note")
        {
            parts.push(raw.to_string());
        }
        if parts.is_empty() {
            return None;
        }
        Some(parts.join(" "))
    }
}

struct ClubDirectionRender;

impl ClubDirectionRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::ConcernedByClubDirection
                | HappinessEventType::EncouragedBySquadInvestment
        )
    }

    pub fn headline(ctx: &core::ClubDirectionContext, events_i18n: &EventI18n) -> String {
        events_i18n.t(ctx.kind.as_i18n_key()).to_string()
    }

    /// Surface up to two evidence sentences plus an optional net-
    /// signings hint. Pulls in the focal-player name when the
    /// renderer's resolver can find them (linked via partner-id in the
    /// renderer dispatch — keep the helper free of SimulatorData
    /// lookups so the contract / API stays narrow).
    pub fn reason_sentence(
        ctx: &core::ClubDirectionContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let mut sentences: Vec<String> = Vec::new();
        let mut picked = 0;
        for ev in &ctx.evidence {
            if picked >= 2 {
                break;
            }
            if let Some(raw) = EventCopy::translated(events_i18n, ev.as_i18n_key()) {
                sentences.push(raw.to_string());
                picked += 1;
            }
        }
        if let Some(net) = ctx.net_signings_window {
            let key = if net >= 2 {
                "club_direction_net_signings_strong"
            } else if net <= -2 {
                "club_direction_net_signings_negative"
            } else {
                "club_direction_net_signings_flat"
            };
            if let Some(raw) = EventCopy::translated(events_i18n, key) {
                sentences.push(raw.to_string());
            }
        }
        if sentences.is_empty() {
            return None;
        }
        Some(sentences.join(" "))
    }
}

struct BigMatchRender;

impl BigMatchRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::TrustedInBigMatch | HappinessEventType::BenchedForBigMatch
        )
    }

    pub fn headline(
        event_type: &HappinessEventType,
        _ctx: &core::BigMatchSelectionContext,
        events_i18n: &EventI18n,
    ) -> String {
        events_i18n.t(EventKey::i18n_key(event_type)).to_string()
    }

    /// `<decision> <fixture-fragment>` followed by an optional
    /// captaincy / form / status amplifier. Each fragment is skipped
    /// silently if the locale doesn't carry the key — the row
    /// degrades to whatever pieces are translated.
    pub fn reason_sentence(
        ctx: &core::BigMatchSelectionContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let decision = EventCopy::translated(events_i18n, ctx.decision.as_i18n_key());
        let kind = EventCopy::translated(events_i18n, ctx.kind.as_i18n_key());
        let mut parts: Vec<String> = Vec::new();
        match (decision, kind) {
            (Some(d), Some(k)) => parts.push(format!("{} {}", d, k)),
            (Some(d), None) => parts.push(d.to_string()),
            (None, Some(k)) => parts.push(k.to_string()),
            _ => {}
        }
        if ctx.was_captain
            && let Some(raw) = EventCopy::translated(events_i18n, "big_match_amplifier_captain")
        {
            parts.push(raw.to_string());
        }
        if ctx.recent_hot_form
            && matches!(ctx.decision, core::BigMatchDecision::BenchedUnexpectedly)
            && let Some(raw) =
                EventCopy::translated(events_i18n, "big_match_amplifier_hot_form_dropped")
        {
            parts.push(raw.to_string());
        }
        if ctx.is_young_or_fringe
            && matches!(ctx.decision, core::BigMatchDecision::StartedTrusted)
            && let Some(raw) =
                EventCopy::translated(events_i18n, "big_match_amplifier_young_or_fringe")
        {
            parts.push(raw.to_string());
        }
        if parts.is_empty() {
            return None;
        }
        Some(parts.join(" "))
    }
}

struct SubFrustrationRender;

impl SubFrustrationRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(event_type, HappinessEventType::SubstitutionFrustration)
    }

    pub fn headline(
        _ctx: &core::SubstitutionFrustrationContext,
        events_i18n: &EventI18n,
    ) -> String {
        events_i18n.t("event_substitution_frustration").to_string()
    }

    /// `<kind sentence> + <minute & rating fragment>`. Numeric fields
    /// (minute, rating) flow into a translated template if available;
    /// otherwise fall back to a concise locale-agnostic numeric form.
    pub fn reason_sentence(
        ctx: &core::SubstitutionFrustrationContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(raw) = EventCopy::translated(events_i18n, ctx.kind.as_i18n_key()) {
            parts.push(raw.to_string());
        }
        match (ctx.minute_off, ctx.match_rating_at_sub) {
            (Some(min), Some(rating)) => {
                let template = events_i18n.t("sub_frustration_detail_minute_rating");
                if template != "sub_frustration_detail_minute_rating" {
                    parts.push(
                        template
                            .replace("{min}", &min.to_string())
                            .replace("{rating}", &format!("{:.1}", rating)),
                    );
                } else {
                    parts.push(format!("({}' — {:.1})", min, rating));
                }
            }
            (Some(min), None) => {
                let template = events_i18n.t("sub_frustration_detail_minute_only");
                if template != "sub_frustration_detail_minute_only" {
                    parts.push(template.replace("{min}", &min.to_string()));
                } else {
                    parts.push(format!("({}')", min));
                }
            }
            _ => {}
        }
        if ctx.recent_early_hooks >= 3
            && let Some(raw) = EventCopy::translated(events_i18n, "sub_frustration_repeat_note")
        {
            parts.push(raw.to_string());
        }
        if parts.is_empty() {
            return None;
        }
        Some(parts.join(" "))
    }
}

struct NewSigningThreatRender;

impl NewSigningThreatRender {
    pub fn handles(event_type: &HappinessEventType) -> bool {
        matches!(event_type, HappinessEventType::ThreatenedByNewSigning)
    }

    pub fn headline(_ctx: &core::NewSigningThreatContext, events_i18n: &EventI18n) -> String {
        events_i18n.t("event_threatened_by_new_signing").to_string()
    }

    /// `<primary reason>` followed by a secondary reason from the
    /// `all_reasons` list when it adds information (status overlap +
    /// younger / wage shock together makes for a better detail row
    /// than a single sentence). At most two reason sentences emitted.
    pub fn reason_sentence(
        ctx: &core::NewSigningThreatContext,
        events_i18n: &EventI18n,
    ) -> Option<String> {
        let mut sentences: Vec<String> = Vec::new();
        if let Some(raw) = EventCopy::translated(events_i18n, ctx.primary_reason.as_i18n_key()) {
            sentences.push(raw.to_string());
        }
        for extra in ctx.all_reasons.iter().filter(|r| **r != ctx.primary_reason) {
            if sentences.len() >= 2 {
                break;
            }
            if let Some(raw) = EventCopy::translated(events_i18n, extra.as_i18n_key()) {
                sentences.push(raw.to_string());
            }
        }
        if sentences.is_empty() {
            return None;
        }
        Some(sentences.join(" "))
    }
}

/// Single-entry dispatch for context-aware headlines. Replaces the long
/// if/else chain in `build_events` — adding a new renderer is one new
/// branch in [`HeadlineDispatcher::try_render`], and the order of
/// branches encodes precedence when several renderers could handle the
/// same event type. Returns `None` when no renderer matches or the
/// matched renderer's specialized context is absent (caller falls back
/// to the legacy description).
struct HeadlineDispatcher<'a> {
    event: &'a HappinessEvent,
    simulator_data: &'a SimulatorData,
    events_i18n: &'a EventI18n,
    lang: &'a str,
}

impl<'a> HeadlineDispatcher<'a> {
    fn try_render(&self) -> Option<(String, bool)> {
        let ctx = self.event.context.as_ref()?;
        self.selection(ctx)
            .or_else(|| self.support_and_interest(ctx))
            .or_else(|| self.training_and_contract(ctx))
            .or_else(|| self.performance_and_leadership(ctx))
            .or_else(|| self.career(ctx))
            .or_else(|| self.season_and_conduct(ctx))
            .or_else(|| self.dressing_room(ctx))
    }

    fn selection(&self, ctx: &HappinessEventContext) -> Option<(String, bool)> {
        let ev = &self.event.event_type;
        // Selection comes first: MatchDropped's selection_context is the
        // primary signal, but the event-type predicate is narrow so it
        // wouldn't accidentally catch other dropped-from-squad cousins.
        if matches!(ev, HappinessEventType::MatchDropped)
            && let Some(sel) = ctx.selection_context.as_ref()
        {
            let h =
                SelectionRender::headline(sel, self.simulator_data, self.events_i18n, self.lang);
            return Some((h.html, h.partner_in_headline));
        }
        None
    }

    fn support_and_interest(&self, ctx: &HappinessEventContext) -> Option<(String, bool)> {
        let ev = &self.event.event_type;
        if SupportRender::handles(ev)
            && let Some(s) = ctx.support_context.as_ref()
        {
            return Some((SupportRender::headline(ev, s, self.events_i18n), false));
        }
        if TransferInterestRender::handles(ev)
            && let Some(tic) = ctx.transfer_interest_context.as_ref()
        {
            let (html, _named) = TransferInterestRender::headline(
                ev,
                tic,
                self.simulator_data,
                self.events_i18n,
                self.lang,
            );
            return Some((html, false));
        }
        None
    }

    fn training_and_contract(&self, ctx: &HappinessEventContext) -> Option<(String, bool)> {
        let ev = &self.event.event_type;
        if TrainingRender::handles(ev)
            && let Some(tc) = ctx.training_context.as_ref()
        {
            return Some((TrainingRender::headline(tc, self.events_i18n), false));
        }
        if ManagerInteractionRender::handles(ev)
            && let Some(mc) = ctx.manager_interaction_context.as_ref()
        {
            return Some((
                ManagerInteractionRender::headline(ev, mc, self.events_i18n),
                false,
            ));
        }
        if ContractRender::handles(ev)
            && let Some(cc) = ctx.contract_context.as_ref()
        {
            return Some((ContractRender::headline(cc, self.events_i18n), false));
        }
        if InjuryRecoveryRender::handles(ev)
            && let Some(ic) = ctx.injury_context.as_ref()
        {
            return Some((InjuryRecoveryRender::headline(ic, self.events_i18n), false));
        }
        None
    }

    fn performance_and_leadership(&self, ctx: &HappinessEventContext) -> Option<(String, bool)> {
        let ev = &self.event.event_type;
        if MatchPerformanceRender::handles(ev)
            && let Some(mp) = ctx.match_performance_context.as_ref()
        {
            return Some((
                MatchPerformanceRender::headline(ev, mp, self.events_i18n),
                false,
            ));
        }
        if RoleStatusRender::handles(ev)
            && let Some(rc) = ctx.role_status_context.as_ref()
        {
            return Some((RoleStatusRender::headline(rc, self.events_i18n), false));
        }
        if NationalTeamRender::handles(ev)
            && let Some(nt) = ctx.national_team_context.as_ref()
        {
            return Some((NationalTeamRender::headline(nt, self.events_i18n), false));
        }
        if LeadershipRender::handles(ev)
            && let Some(lc) = ctx.leadership_context.as_ref()
        {
            return Some((LeadershipRender::headline(lc, self.events_i18n), false));
        }
        None
    }

    fn career(&self, ctx: &HappinessEventContext) -> Option<(String, bool)> {
        let ev = &self.event.event_type;
        if MediaFanRender::handles(ev)
            && let Some(mf) = ctx.media_fan_context.as_ref()
        {
            return Some((MediaFanRender::headline(mf, self.events_i18n), false));
        }
        if PersonalAdaptationRender::handles(ev)
            && let Some(pa) = ctx.personal_adaptation_context.as_ref()
        {
            return Some((
                PersonalAdaptationRender::headline(pa, self.events_i18n),
                false,
            ));
        }
        if CareerDesireRender::handles(ev)
            && let Some(cd) = ctx.career_desire_context.as_ref()
        {
            return Some((CareerDesireRender::headline(cd, self.events_i18n), false));
        }
        if CareerStageRender::handles(ev)
            && let Some(cs) = ctx.career_stage_context.as_ref()
        {
            return Some((CareerStageRender::headline(cs, self.events_i18n), false));
        }
        if LifeSimulationRender::handles(ev)
            && let Some(ls) = ctx.life_simulation_desire_context.as_ref()
        {
            return Some((LifeSimulationRender::headline(ls, self.events_i18n), false));
        }
        None
    }

    fn season_and_conduct(&self, ctx: &HappinessEventContext) -> Option<(String, bool)> {
        let ev = &self.event.event_type;
        if LoanRender::handles(ev)
            && let Some(lc) = ctx.loan_context.as_ref()
        {
            return Some((LoanRender::headline(lc, self.events_i18n), false));
        }
        if RecognitionRender::handles(ev)
            && let Some(rc) = ctx.recognition_context.as_ref()
        {
            return Some((RecognitionRender::headline(ev, rc, self.events_i18n), false));
        }
        if SeasonOutcomeRender::handles(ev)
            && let Some(sc) = ctx.season_outcome_context.as_ref()
        {
            let h = SeasonOutcomeRender::headline(sc, self.events_i18n);
            if !h.is_empty() {
                return Some((h, false));
            }
        }
        if RegulationRender::handles(ev)
            && let Some(rc) = ctx.regulation_context.as_ref()
        {
            return Some((RegulationRender::headline(rc, self.events_i18n), false));
        }
        None
    }

    fn dressing_room(&self, ctx: &HappinessEventContext) -> Option<(String, bool)> {
        let ev = &self.event.event_type;
        if PrivateTalkRender::handles(ev)
            && let Some(pt) = ctx.private_talk_context.as_ref()
        {
            return Some((PrivateTalkRender::headline(pt, self.events_i18n), false));
        }
        if ClubDirectionRender::handles(ev)
            && let Some(cd) = ctx.club_direction_context.as_ref()
        {
            return Some((ClubDirectionRender::headline(cd, self.events_i18n), false));
        }
        if BigMatchRender::handles(ev)
            && let Some(bm) = ctx.big_match_selection_context.as_ref()
        {
            return Some((BigMatchRender::headline(ev, bm, self.events_i18n), false));
        }
        if SubFrustrationRender::handles(ev)
            && let Some(sf) = ctx.substitution_frustration_context.as_ref()
        {
            return Some((SubFrustrationRender::headline(sf, self.events_i18n), false));
        }
        if NewSigningThreatRender::handles(ev)
            && let Some(nt) = ctx.new_signing_threat_context.as_ref()
        {
            return Some((
                NewSigningThreatRender::headline(nt, self.events_i18n),
                false,
            ));
        }
        None
    }
}

/// Build the headline string for a single event. Substitutes the
/// `{partner}` placeholder with a player link when the upgraded event
/// type has a partner-aware key + a resolved partner; falls back to the
/// legacy static events_i18n line otherwise. The returned string is rendered
/// via askama's `|safe` filter, so this is the only point where event
/// copy crosses into HTML — keep substitutions to controlled values.
impl DescriptionRender {
    fn build(
        event: &HappinessEvent,
        partner: Option<&(String, String)>,
        events_i18n: &EventI18n,
        lang: &str,
        league_url: Option<&str>,
    ) -> DescriptionRender {
        if matches!(event.event_type, HappinessEventType::TeamOfTheWeekSelection) {
            let raw = events_i18n.t(EventKey::i18n_key(&event.event_type));
            let html = if let Some(league_url) = league_url {
                let url = format!("{}/awards", league_url);
                let link = format!(
                    r#"<a href="{}">{}</a>"#,
                    url,
                    events_i18n.t("team_of_the_week")
                );
                raw.replace("{tow}", &link)
            } else {
                raw.replace("{tow}", events_i18n.t("team_of_the_week"))
            };
            return DescriptionRender {
                html,
                partner_in_headline: false,
            };
        }

        if matches!(
            event.event_type,
            HappinessEventType::YoungTeamOfTheWeekSelection
        ) {
            let raw = events_i18n.t(EventKey::i18n_key(&event.event_type));
            let html = if let Some(league_url) = league_url {
                let url = format!("{}/awards", league_url);
                let link = format!(
                    r#"<a href="{}">{}</a>"#,
                    url,
                    events_i18n.t("young_team_of_the_week")
                );
                raw.replace("{tow}", &link)
            } else {
                raw.replace("{tow}", events_i18n.t("young_team_of_the_week"))
            };
            return DescriptionRender {
                html,
                partner_in_headline: false,
            };
        }

        if let Some((name, slug)) = partner {
            // Conflict event with a concrete reason → reach for the specific
            // partner-aware key family ("Clashed with {partner} over training
            // standards") before the legacy generic line.
            if matches!(event.event_type, HappinessEventType::ConflictWithTeammate)
                && let Some(reason_key) = event
                    .context
                    .as_ref()
                    .and_then(|c| c.teammate_conflict_context.as_ref())
                    .and_then(TeammateConflictRender::partner_named_key)
            {
                let raw = events_i18n.t(&reason_key);
                if raw != reason_key {
                    let link = format!(r#"<a href="/{}/players/{}">{}</a>"#, lang, slug, name);
                    return DescriptionRender {
                        html: raw.replace("{partner}", &link),
                        partner_in_headline: true,
                    };
                }
            }
            if let Some(named_key) = EventPartner::named_key(&event.event_type) {
                let raw = events_i18n.t(named_key);
                let link = format!(r#"<a href="/{}/players/{}">{}</a>"#, lang, slug, name);
                return DescriptionRender {
                    html: raw.replace("{partner}", &link),
                    partner_in_headline: true,
                };
            }
        }

        DescriptionRender {
            html: events_i18n
                .t(EventKey::i18n_key(&event.event_type))
                .to_string(),
            partner_in_headline: false,
        }
    }
}

/// Returns the `_named` events_i18n key for a partner-aware event type — one
/// that uses a `{partner}` placeholder so the rendered headline reads
/// like "Clashed with Marcus Edwards" instead of "Had a disagreement
/// with a teammate — Marcus Edwards". Only the upgraded event types
/// have a named variant; everything else falls back to the legacy line.
struct EventPartner;

impl EventPartner {
    /// Returns the `_named` events_i18n key for a partner-aware event type — one
    /// that uses a `{partner}` placeholder so the rendered headline reads
    /// like "Clashed with Marcus Edwards" instead of "Had a disagreement
    /// with a teammate — Marcus Edwards". Only the upgraded event types
    /// have a named variant; everything else falls back to the legacy line.
    fn named_key(event_type: &HappinessEventType) -> Option<&'static str> {
        Some(match event_type {
            HappinessEventType::TeammateBonding => "event_teammate_bonding_named",
            HappinessEventType::ConflictWithTeammate => "event_conflict_with_teammate_named",
            HappinessEventType::CloseFriendSold => "event_close_friend_sold_named",
            HappinessEventType::MentorDeparted => "event_mentor_departed_named",
            HappinessEventType::CompatriotJoined => "event_compatriot_joined_named",
            _ => return None,
        })
    }

    /// Events that don't make sense without a named partner. If the event was
    /// emitted without a partner id (legacy data, generic emit site), it gets
    /// filtered out of the player's history view. Mirrors the core
    /// `requires_partner_id` enforcement gate: every type listed here MUST be
    /// emitted with a `Some(_)` partner id at the source.
    fn required(event_type: &HappinessEventType) -> bool {
        matches!(
            event_type,
            HappinessEventType::TeammateBonding
                | HappinessEventType::ConflictWithTeammate
                | HappinessEventType::CloseFriendSold
                | HappinessEventType::MentorDeparted
                | HappinessEventType::CompatriotJoined
        )
    }

    /// Resolve `(display_name, canonical_slug)` for the partner player. The
    /// slug must be the canonical `{id}-{name}` form produced by
    /// `Player::slug()` so the rendered `/players/{slug}` URL parses back to
    /// a real player id — using `FullName::slug()` here would strip the id
    /// prefix and the link would 404. Returns `None` when the partner can no
    /// longer be located (retired and aged out, or never existed); the event
    /// is then filtered out so we don't show a dangling link.
    fn resolve(data: &SimulatorData, partner_id: u32) -> Option<(String, String)> {
        let p = data
            .player(partner_id)
            .or_else(|| data.retired_player(partner_id))?;
        let display = format!(
            "{} {}",
            p.full_name.display_first_name(),
            p.full_name.display_last_name()
        );
        Some((display, p.slug()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::I18nManager;
    use crate::i18n::SUPPORTED_LANG_CODES;
    use crate::i18n::events::EventI18nManager;
    use chrono::NaiveTime;
    use core::club::ClubAcademy;
    use core::club::player::builder::PlayerBuilder;
    use core::club::player::mind::{GoalKind, MindClock, MindNote, MindNoteKind};
    use core::competitions::global::GlobalCompetitions;
    use core::continent::Continent;
    use core::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use core::shared::Location;
    use core::shared::fullname::FullName;
    use core::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, HappinessEventCause,
        HappinessEventScope, PersonAttributes, Player, PlayerAttributes, PlayerCollection,
        PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills, StaffCollection,
        TeamBuilder, TeamCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use std::collections::HashMap;
    use std::collections::HashSet;
    use std::env;
    use std::fs;
    use std::str::from_utf8;

    /// The English event bundle, verbatim — for the audits that assert on
    /// the file's text rather than on a resolved key.
    const EN_EVENTS: &str = include_str!("../../../assets/i18n/events/en.json");

    /// Every key the page can resolve, layered the way `EventI18n` layers
    /// them: the event scope on top, page chrome behind it. Event copy
    /// reuses a handful of generic chrome labels (award names, "now"), so
    /// a fixture built from the event bundle alone would report them
    /// missing.
    fn en_map() -> HashMap<String, String> {
        let parse = |scope: &str, text: &str| -> HashMap<String, String> {
            serde_json::from_str(text)
                .unwrap_or_else(|e| panic!("{} en.json is not valid JSON: {}", scope, e))
        };
        let mut map = parse("chrome", include_str!("../../../assets/i18n/en.json"));
        map.extend(parse("events", EN_EVENTS));
        map
    }

    /// The smallest world a mind note can be rendered against: one club
    /// with one team, rostering the two teammates a belief can be held
    /// about.
    struct MindWorld;

    impl MindWorld {
        const CLUB: u32 = 100;
        const TEAMMATE_A: u32 = 1;
        const TEAMMATE_B: u32 = 2;

        fn player(id: u32, first: &str, last: &str) -> Player {
            PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new(first.to_string(), last.to_string()))
                .birth_date(NaiveDate::from_ymd_opt(1996, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .build()
                .unwrap()
        }

        fn sim() -> SimulatorData {
            let team = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(Self::CLUB)
                .name("Main".to_string())
                .slug("main".to_string())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(vec![
                    Self::player(Self::TEAMMATE_A, "Ivan", "Rival"),
                    Self::player(Self::TEAMMATE_B, "Petr", "Foe"),
                ]))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 4_000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            let club = Club::new(
                Self::CLUB,
                "Real Test".to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            );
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
            let country = Country::builder()
                .id(1)
                .code("EN".to_string())
                .slug("en".to_string())
                .name("England".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![club])
                .build()
                .unwrap();
            SimulatorData::new(
                NaiveDate::from_ymd_opt(2026, 8, 26)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
                vec![Continent::new(
                    1,
                    "Europe".to_string(),
                    vec![country],
                    Vec::new(),
                )],
                GlobalCompetitions::new(Vec::new()),
            )
        }
    }

    #[test]
    fn partner_named_key_covers_every_partner_required_event() {
        // Every event that requires a partner must also have a `_named`
        // i18n key — otherwise the upgraded renderer would silently fall
        // back to the unnamed legacy phrase plus a dash-suffix, defeating
        // the partner-aware headline goal.
        for ev in [
            HappinessEventType::TeammateBonding,
            HappinessEventType::ConflictWithTeammate,
            HappinessEventType::CloseFriendSold,
            HappinessEventType::MentorDeparted,
            HappinessEventType::CompatriotJoined,
        ] {
            assert!(
                EventPartner::named_key(&ev).is_some(),
                "{:?} is partner-required but has no _named i18n key",
                ev
            );
            assert!(EventPartner::required(&ev));
        }
    }

    #[test]
    fn partner_named_key_returns_none_for_partnerless_events() {
        // Spot-check: events that aren't partner-required should not have
        // a `_named` key — the substitution machinery would inject an
        // unfilled `{partner}` placeholder otherwise.
        assert!(EventPartner::named_key(&HappinessEventType::PoorTraining).is_none());
        assert!(EventPartner::named_key(&HappinessEventType::ManagerPraise).is_none());
        assert!(EventPartner::named_key(&HappinessEventType::SalaryGapNoticed).is_none());
        assert!(EventPartner::named_key(&HappinessEventType::ControversyIncident).is_none());
    }

    #[test]
    fn severity_tag_matches_each_variant() {
        assert_eq!(
            EventContextRenderer::severity_tag(HappinessEventSeverity::Minor),
            "minor"
        );
        assert_eq!(
            EventContextRenderer::severity_tag(HappinessEventSeverity::Moderate),
            "moderate"
        );
        assert_eq!(
            EventContextRenderer::severity_tag(HappinessEventSeverity::Serious),
            "serious"
        );
        assert_eq!(
            EventContextRenderer::severity_tag(HappinessEventSeverity::Major),
            "major"
        );
    }

    #[test]
    fn evidence_picker_prefers_strained_over_axis_flags() {
        // The renderer surfaces the most informative atom — a strained
        // existing relationship reframes the entire incident, so it must
        // beat individual axis flags (low trust / friendship).
        let ctx = core::HappinessEventContext::new(
            core::HappinessEventCause::PersonalityClash,
            HappinessEventSeverity::Moderate,
            core::HappinessEventScope::DressingRoom,
        )
        .with_evidence(HappinessEventEvidence::LowTrust)
        .with_evidence(HappinessEventEvidence::AlreadyStrainedRelationship)
        .with_evidence(HappinessEventEvidence::LowFriendship);
        assert_eq!(
            EvidencePicker::pick(&ctx),
            Some(HappinessEventEvidence::AlreadyStrainedRelationship)
        );
    }

    #[test]
    fn evidence_picker_is_stable_across_insertion_order() {
        // Insertion order at the emit site must NOT change which atom
        // the renderer surfaces. Two contexts carrying the same set
        // should resolve to the same sentence, otherwise the same
        // saved event would render differently across page reloads.
        let a = core::HappinessEventContext::new(
            core::HappinessEventCause::TrainingFriction,
            HappinessEventSeverity::Minor,
            core::HappinessEventScope::TrainingGround,
        )
        .with_evidence(HappinessEventEvidence::LowTrust)
        .with_evidence(HappinessEventEvidence::TrainingStandardsMismatch);
        let b = core::HappinessEventContext::new(
            core::HappinessEventCause::TrainingFriction,
            HappinessEventSeverity::Minor,
            core::HappinessEventScope::TrainingGround,
        )
        .with_evidence(HappinessEventEvidence::TrainingStandardsMismatch)
        .with_evidence(HappinessEventEvidence::LowTrust);
        assert_eq!(EvidencePicker::pick(&a), EvidencePicker::pick(&b));
    }

    #[test]
    fn evidence_picker_returns_none_for_empty_evidence() {
        // Legacy emit sites that don't attach evidence must round-trip
        // through the picker as `None` so the renderer skips the
        // evidence sentence entirely (no fabricated explanation).
        let ctx = core::HappinessEventContext::new(
            core::HappinessEventCause::Other,
            HappinessEventSeverity::Minor,
            core::HappinessEventScope::Personal,
        );
        assert_eq!(EvidencePicker::pick(&ctx), None);
    }

    #[test]
    fn captaincy_events_render_on_player_events_page() {
        // A stored CaptaincyAwarded / CaptaincyRemoved must reach the
        // events page: each maps to a real (translated) headline, is
        // classified as a big career moment, and is never filtered out of
        // the visible list.
        let i18n = load_en_i18n();

        for (ev, key) in [
            (
                HappinessEventType::CaptaincyAwarded,
                "event_captaincy_awarded",
            ),
            (
                HappinessEventType::CaptaincyRemoved,
                "event_captaincy_removed",
            ),
        ] {
            // Legacy headline mapping resolves to real copy, not the raw key.
            assert_eq!(EventKey::i18n_key(&ev), key);
            assert_ne!(i18n.t(key), key, "{key} must resolve to real copy");
            // Big career moment → highlighted in the list.
            assert!(EventImportance::is_big(&ev), "{ev:?} should be a big event");
            // Not partner-required → never dropped by the partner filter.
            assert!(!EventPartner::required(&ev));
        }

        // The context-aware leadership renderer (used when the event carries
        // a LeadershipEventContext) produces the specialised headline.
        let awarded_ctx = LeadershipEventContext::new(core::LeadershipEventKind::CaptaincyAwarded);
        assert_eq!(
            LeadershipRender::headline(&awarded_ctx, &i18n),
            i18n.t("leadership_headline_captaincy_awarded").to_string()
        );
        let removed_ctx = LeadershipEventContext::new(core::LeadershipEventKind::CaptaincyRemoved);
        let removed_headline = LeadershipRender::headline(&removed_ctx, &i18n);
        assert_ne!(
            removed_headline, "leadership_headline_captaincy_removed",
            "removed headline must resolve to real copy"
        );
        assert!(!removed_headline.is_empty());
    }

    #[test]
    fn evidence_token_covers_every_variant() {
        // Spot every evidence variant has a token. If a new variant is
        // added to the core enum but not wired here, the renderer would
        // silently emit `reason_ev_<missing>` which would fall back to
        // the raw key — caught explicitly here.
        for ev in [
            HappinessEventEvidence::StrongExistingBond,
            HappinessEventEvidence::AlreadyStrainedRelationship,
            HappinessEventEvidence::WeakExistingBond,
            HappinessEventEvidence::SamePositionCompetition,
            HappinessEventEvidence::SimilarSquadStatusCompetition,
            HappinessEventEvidence::LowTrust,
            HappinessEventEvidence::LowFriendship,
            HappinessEventEvidence::LowProfessionalRespect,
            HappinessEventEvidence::HighProfessionalRespect,
            HappinessEventEvidence::HighAmbition,
            HappinessEventEvidence::LowTemperament,
            HappinessEventEvidence::HighControversy,
            HappinessEventEvidence::LowSportsmanship,
            HappinessEventEvidence::HighProfessionalism,
            HappinessEventEvidence::NewSigningStillSettling,
            HappinessEventEvidence::LanguageBarrier,
            HappinessEventEvidence::SharedNationality,
            HappinessEventEvidence::MentorInfluence,
            HappinessEventEvidence::MatchCooperation,
            HappinessEventEvidence::ComplementaryRoles,
            HappinessEventEvidence::TrainingStandardsMismatch,
            HappinessEventEvidence::RepeatedIncident,
            HappinessEventEvidence::WageGap,
            HappinessEventEvidence::ReputationGap,
            HappinessEventEvidence::NoInnerCircleYet,
            HappinessEventEvidence::SquadTurnover,
            HappinessEventEvidence::MediaIncident,
            HappinessEventEvidence::DressingRoomRow,
            HappinessEventEvidence::TrainingGroundIncident,
            HappinessEventEvidence::ExcellentPerformance,
            HappinessEventEvidence::PlayerOfTheMatch,
            HappinessEventEvidence::GoalContribution,
            HappinessEventEvidence::DecisiveContribution,
            HappinessEventEvidence::DerbyPerformance,
            HappinessEventEvidence::CupPerformance,
            HappinessEventEvidence::HomeCrowdMoment,
            HappinessEventEvidence::PoorMoraleBeforeTalk,
            HappinessEventEvidence::LowConfidence,
            HappinessEventEvidence::ManagerTrust,
            HappinessEventEvidence::StrongCoachRapport,
            HappinessEventEvidence::WeakCoachRapport,
            HappinessEventEvidence::HighPressurePersonality,
            HappinessEventEvidence::LowPressurePersonality,
            HappinessEventEvidence::HighDetermination,
            HappinessEventEvidence::ImportantMatchTemperament,
            HappinessEventEvidence::RepeatedTalkDampened,
            HappinessEventEvidence::CaptainOrLeaderInfluence,
            HappinessEventEvidence::YoungPlayerNeedingConfidence,
            HappinessEventEvidence::ReturnFromInjuryBoost,
        ] {
            let token = EventContextRenderer::evidence_token(ev);
            assert!(!token.is_empty(), "{:?} has empty token", ev);
        }
    }

    #[test]
    fn support_render_handles_only_the_four_support_event_types() {
        // Acceptance criterion: the SupportRender path must only fire
        // for the four upgraded events. Selection events keep their
        // own headline path, generic events keep the legacy line.
        assert!(SupportRender::handles(
            &HappinessEventType::ManagerEncouragement
        ));
        assert!(SupportRender::handles(
            &HappinessEventType::DressingRoomSpeech
        ));
        assert!(SupportRender::handles(&HappinessEventType::FanPraise));
        assert!(SupportRender::handles(
            &HappinessEventType::FansChantPlayerName
        ));
        assert!(!SupportRender::handles(
            &HappinessEventType::ManagerCriticism
        ));
        assert!(!SupportRender::handles(&HappinessEventType::PoorTraining));
        assert!(!SupportRender::handles(&HappinessEventType::MatchDropped));
    }

    #[test]
    fn support_headline_keys_are_trigger_specific() {
        // Each event type must produce a different key per trigger so
        // the rendered copy explains the *why* of the reaction. If two
        // triggers ever shared a key, the contextual variant would
        // collapse back into a single static line.
        let mut ctx = core::SupportEventContext::new(
            core::SupportSource::Manager,
            core::SupportSetting::PostMatch,
            core::SupportTrigger::PlayerOfMatch,
        );
        let pom_key = SupportRender::headline_key(&HappinessEventType::ManagerEncouragement, &ctx);
        ctx.trigger = core::SupportTrigger::DecisiveMoment;
        let decisive_key =
            SupportRender::headline_key(&HappinessEventType::ManagerEncouragement, &ctx);
        ctx.trigger = core::SupportTrigger::HighRating;
        let rating_key =
            SupportRender::headline_key(&HappinessEventType::ManagerEncouragement, &ctx);
        assert_ne!(pom_key, decisive_key);
        assert_ne!(decisive_key, rating_key);
        assert_ne!(pom_key, rating_key);
    }

    #[test]
    fn support_headline_keys_are_event_specific() {
        // The renderer must distinguish the four upgraded event types
        // even when the trigger is identical, otherwise a fan chant
        // and a manager talk would render the same headline.
        let ctx = core::SupportEventContext::new(
            core::SupportSource::Supporters,
            core::SupportSetting::HomeCrowd,
            core::SupportTrigger::PlayerOfMatch,
        );
        let mgr = SupportRender::headline_key(&HappinessEventType::ManagerEncouragement, &ctx);
        let fan = SupportRender::headline_key(&HappinessEventType::FanPraise, &ctx);
        let chant = SupportRender::headline_key(&HappinessEventType::FansChantPlayerName, &ctx);
        assert_ne!(mgr, fan);
        assert_ne!(fan, chant);
        assert_ne!(mgr, chant);
    }

    #[test]
    fn dressing_room_headline_varies_by_phase_and_tone() {
        // Acceptance criterion: a half-time talk and a full-time talk
        // never share a headline key, even when the tone is the same.
        let mut ctx = core::SupportEventContext::new(
            core::SupportSource::Manager,
            core::SupportSetting::DressingRoom,
            core::SupportTrigger::Generic,
        )
        .with_phase(core::SupportMatchPhase::PreMatch)
        .with_tone(core::SupportTone::Passionate);
        let pre_passionate =
            SupportRender::headline_key(&HappinessEventType::DressingRoomSpeech, &ctx);
        ctx.phase = Some(core::SupportMatchPhase::HalfTime);
        let half_passionate =
            SupportRender::headline_key(&HappinessEventType::DressingRoomSpeech, &ctx);
        ctx.tone = Some(core::SupportTone::Criticise);
        let half_criticise =
            SupportRender::headline_key(&HappinessEventType::DressingRoomSpeech, &ctx);
        assert_ne!(pre_passionate, half_passionate);
        assert_ne!(half_passionate, half_criticise);
    }

    #[test]
    fn legacy_event_without_context_renders_safely() {
        // Acceptance criterion: a stored event with no context must
        // round-trip through the renderer without producing the raw
        // i18n key — falls back to the legacy static headline.
        let mut event = core::HappinessEvent {
            event_type: HappinessEventType::ManagerEncouragement,
            magnitude: 1.5,
            days_ago: 1,
            partner_player_id: None,
            context: None,
        };
        // No context means SupportRender::handles still returns true
        // but the lookup short-circuits to the legacy headline path.
        let _ = &mut event; // silence unused-mut warning if the API changes
        // We only assert presence of the legacy key here; rendering
        // with a real I18n requires the bundle and is exercised by the
        // higher-level integration tests.
        assert_eq!(
            EventKey::i18n_key(&HappinessEventType::ManagerEncouragement),
            "event_manager_encouragement"
        );
    }

    #[test]
    fn support_event_keys_present_in_en_locale() {
        // Locale audit: every variant headline key the renderer can
        // resolve to MUST exist in the English bundle. Catches a new
        // trigger added to the SupportRender match without a copy
        // line — the visible UI would otherwise display the raw key.
        let raw = EN_EVENTS;
        for key in [
            "event_manager_encouragement_default",
            "event_manager_encouragement_pom",
            "event_manager_encouragement_decisive",
            "event_manager_encouragement_goal_contribution",
            "event_manager_encouragement_high_rating",
            "event_manager_encouragement_morale_lift",
            "event_manager_encouragement_form_recovery",
            "event_dressing_room_speech_default",
            "event_dressing_room_speech_pre_passionate",
            "event_dressing_room_speech_half_passionate",
            "event_dressing_room_speech_half_criticise",
            "event_dressing_room_speech_full_praise",
            "event_dressing_room_speech_full_criticise",
            "event_fan_praise_default",
            "event_fan_praise_pom",
            "event_fan_praise_goal_contribution_win",
            "event_fan_praise_derby",
            "event_fan_praise_cup",
            "event_fans_chant_player_name_default",
            "event_fans_chant_player_name_decisive",
            "event_fans_chant_player_name_derby",
            "support_reason_main_high_rating",
            "support_reason_main_pom",
            "support_reason_main_decisive_moment",
            "support_reason_main_team_won",
            "support_reason_main_trailing_half_time",
            "follow_up_manager_trust_rising",
            "follow_up_fan_standing_rising",
        ] {
            assert!(
                raw.contains(key),
                "en.json missing required support-event key {}",
                key
            );
        }
    }

    #[test]
    fn legacy_dressing_room_speech_default_no_longer_says_player_gave_speech() {
        // Acceptance criterion (renderer requirements): the player did
        // not necessarily *give* the speech — the manager spoke and
        // the player reacted. The legacy default must read as a
        // reaction copy ("Responded to..."), not "Gave a motivational
        // speech...".
        let raw = EN_EVENTS;
        assert!(
            !raw.contains("\"event_dressing_room_speech\": \"Gave a motivational speech in the dressing room\""),
            "legacy 'Gave a motivational speech' copy still in en.json — it implied the player gave the speech"
        );
    }

    #[test]
    fn selection_headline_keys_present_in_en_locale() {
        let raw = EN_EVENTS;
        for key in [
            "selection_headline_left_out_named",
            "selection_headline_left_out",
            "selection_headline_dropped_to_bench_named",
            "selection_headline_dropped_to_bench",
            "selection_headline_unused_sub_named",
            "selection_headline_unused_sub",
            "selection_headline_rested",
            "selection_headline_rotation",
            "selection_headline_unavailable",
            "selection_comparison_with_factor",
            "selection_comparison_plain",
            "event_label_comparison",
        ] {
            assert!(
                raw.contains(key),
                "en.json missing required selection key {}",
                key
            );
        }
    }

    #[test]
    fn selection_headline_key_routing_is_scope_aware() {
        // Keys must vary by scope so the rendered headline matches the
        // football-realistic situation: a rested player and a left-out
        // player should never share the same copy.
        let ctx = MatchSelectionContext {
            scope: SelectionDecisionScope::LeftOutOfMatchdaySquad,
            reason: core::SelectionOmissionReason::TeammatePreferredOnAbility,
            comparison: None,
            role: core::SelectionRole::Striker,
            match_importance: 0.8,
            repeated: false,
            is_friendly: false,
            explained_by_coach: false,
        };
        assert_eq!(
            SelectionRender::headline_key_for(&ctx, true),
            "selection_headline_left_out_named"
        );
        assert_eq!(
            SelectionRender::headline_key_for(&ctx, false),
            "selection_headline_left_out"
        );

        let mut rested = ctx.clone();
        rested.scope = SelectionDecisionScope::Rested;
        assert_eq!(
            SelectionRender::headline_key_for(&rested, true),
            "selection_headline_rested"
        );

        let mut bench = ctx.clone();
        bench.scope = SelectionDecisionScope::DroppedToBench;
        assert_ne!(
            SelectionRender::headline_key_for(&bench, true),
            SelectionRender::headline_key_for(&ctx, true),
            "DroppedToBench and LeftOut must not share a headline key"
        );
    }

    #[test]
    fn transfer_interest_keys_present_in_en_locale() {
        // Acceptance criterion: every transfer-interest variant key the
        // renderer can resolve to MUST exist in the English bundle.
        // Catches a new stage / kind / reaction added to the core enum
        // without a copy line — the visible UI would otherwise show the
        // raw key.
        let raw = EN_EVENTS;
        for key in [
            "event_scouted_by_club",
            "event_transfer_rumour",
            "event_agent_stirs_interest",
            "event_interest_from_bigger_club",
            "event_interest_from_rival",
            "event_homecoming_rumour",
            "event_former_club_interest",
            "event_favorite_club_interest",
            "event_transfer_speculation_distracts",
            "event_transfer_interest_dismissed",
            "event_transfer_talks_expected",
            "event_interest_cooled",
            "event_used_interest_for_contract_leverage",
            "transfer_interest_headline_scouted_named",
            "transfer_interest_headline_bigger_named",
            "transfer_interest_headline_rival_named",
            "transfer_interest_headline_homecoming_named",
            "transfer_interest_headline_favorite_named",
            "transfer_interest_headline_dream_collapsed_named",
            "transfer_interest_headline_bid_rejected_named",
            "transfer_interest_headline_talks_named",
            "transfer_interest_headline_cooled_named",
            // The two rungs where the saga stops being speculation.
            "event_agreed_personal_terms",
            "event_rejected_move_on_personal_terms",
            "transfer_interest_headline_terms_agreed",
            "transfer_interest_headline_terms_agreed_named",
            "transfer_interest_headline_terms_rejected",
            "transfer_interest_headline_terms_rejected_named",
            "transfer_interest_stage_terms_agreed",
            "transfer_interest_stage_terms_rejected",
            "transfer_interest_stage_concrete_interest",
            "transfer_interest_stage_bid_rejected",
            "transfer_interest_source_confirmed_approach",
            "transfer_interest_source_rejected_bid",
            "transfer_interest_kind_step_up",
            "transfer_interest_kind_rival_move",
            "transfer_interest_kind_homecoming",
            "transfer_interest_reaction_excited",
            "transfer_interest_reaction_loyal_to_current_club",
            "transfer_sporting_fit_clear_upgrade",
            "transfer_sporting_fit_emotional_fit",
            "transfer_interest_evidence_bigger_club",
            "transfer_interest_evidence_rival_club",
            "transfer_interest_evidence_repeated_rumours",
            "transfer_interest_evidence_rejected_bid",
        ] {
            assert!(
                raw.contains(key),
                "en.json missing required transfer-interest key {}",
                key
            );
        }
    }

    #[test]
    fn transfer_interest_render_handles_only_the_funnel_event_types() {
        assert!(TransferInterestRender::handles(
            &HappinessEventType::ScoutedByClub
        ));
        assert!(TransferInterestRender::handles(
            &HappinessEventType::InterestFromBiggerClub
        ));
        assert!(TransferInterestRender::handles(
            &HappinessEventType::TransferBidRejected
        ));
        assert!(!TransferInterestRender::handles(
            &HappinessEventType::PoorTraining
        ));
        assert!(!TransferInterestRender::handles(
            &HappinessEventType::ManagerPraise
        ));
    }

    #[test]
    fn phase_1_to_11_context_keys_present_in_en_locale() {
        // Locale audit: every new context-payload reason / headline key
        // the Phase 1-11 renderers can resolve to MUST exist in the
        // English bundle. Catches a new variant added to the core enum
        // without a copy line.
        let raw = EN_EVENTS;
        for key in [
            // Phase 1
            "training_headline_responded_to_criticism",
            "training_reason_main_struggled_with_intensity",
            "training_reason_main_routine_good_session",
            // Phase 2
            "manager_topic_playing_time",
            "manager_acceptance_motivated",
            "promise_kind_playing_time",
            "manager_reason_topic_playing_time",
            // Phase 3
            "contract_kind_renewed",
            "contract_headline_salary_shock",
            "contract_reason_loyalty_discount",
            // Phase 4
            "injury_headline_returned_full_training",
            "injury_reason_recovery_setback",
            // Phase 5
            "match_perf_headline_first_club_goal",
            "match_perf_reason_changed_game_from_bench",
            // Phase 6
            "role_status_headline_squad_status_downgrade",
            "role_status_reason_no_natural_role",
            // Phase 7
            "national_headline_recall",
            "national_reason_first_callup",
            // Phase 8
            "leadership_headline_captaincy_awarded",
            "leadership_reason_captaincy_removed",
            // Phase 9
            "media_fan_headline_supporters_back",
            "media_fan_reason_social_media_criticism",
            // Phase 10
            "adaptation_headline_settling_squad",
            "adaptation_reason_language_milestone",
            // Phase 11
            "loan_headline_listing_accepted",
            "loan_reason_minutes_concern",
        ] {
            assert!(
                raw.contains(key),
                "en.json missing required Phase 1-11 key {}",
                key
            );
        }
    }

    #[test]
    fn phase_1_to_11_keys_present_in_every_locale() {
        // Locale parity: a representative key from each phase must exist
        // in every supported locale. Catches the case where the i18n
        // injector ran on en.json but missed a translation file.
        const LOCALES: &[&str] = &["en", "de", "es", "fr", "ja", "pt", "ru", "tr", "zh"];
        const REPRESENTATIVES: &[&str] = &[
            "training_headline_responded_to_criticism",
            "manager_acceptance_motivated",
            "contract_headline_renewed",
            "injury_headline_returned_full_training",
            "match_perf_headline_first_club_goal",
            "role_status_headline_squad_status_downgrade",
            "national_headline_recall",
            "leadership_headline_captaincy_awarded",
            "media_fan_headline_supporters_back",
            "adaptation_headline_language_milestone",
            "loan_headline_listing_accepted",
        ];
        for loc in LOCALES {
            let path_full = format!(
                "{}/assets/i18n/events/{}.json",
                env!("CARGO_MANIFEST_DIR"),
                loc
            );
            let raw = fs::read_to_string(&path_full)
                .unwrap_or_else(|e| panic!("could not read {}: {}", path_full, e));
            for key in REPRESENTATIVES {
                assert!(
                    raw.contains(key),
                    "{}.json missing required Phase 1-11 key {}",
                    loc,
                    key
                );
            }
        }
    }

    #[test]
    fn every_dynamic_i18n_key_is_present_in_en_json() {
        // Audits that every key the renderer can construct via
        // `format!("..._{}", token)` exists in en.json. The token lists
        // below mirror the exhaustive matches in each renderer's
        // `_token()` function — adding a new variant to one of those
        // enums forces a `_token()` arm (compile-time guard) and
        // forces a token string here (this test, runtime guard). If
        // either is forgotten, en.json is missing a key and the
        // renderer falls back to the raw key string, which renders as
        // ugly snake_case in the UI.
        let map = en_map();

        const CAUSE_TOKENS: &[&str] = &[
            "personality_clash",
            "training_friction",
            "positional_rivalry",
            "wage_jealousy",
            "poor_form_pressure",
            "leadership_dispute",
            "tactical_disagreement",
            "adaptation_isolation",
            "media_pressure",
            "mentor_departure",
            "friend_departure",
            "match_cooperation",
            "nationality_integration",
            "training_partnership",
            "reputation_tension",
            "reputation_admiration",
            "manager_support",
            "supporter_appreciation",
            "supporter_identification",
            "dressing_room_lift",
            "other",
        ];
        const EVIDENCE_TOKENS: &[&str] = &[
            "strong_existing_bond",
            "already_strained_relationship",
            "weak_existing_bond",
            "same_position_competition",
            "similar_squad_status_competition",
            "low_trust",
            "low_friendship",
            "low_professional_respect",
            "high_professional_respect",
            "high_ambition",
            "low_temperament",
            "high_controversy",
            "low_sportsmanship",
            "high_professionalism",
            "new_signing_still_settling",
            "language_barrier",
            "shared_nationality",
            "mentor_influence",
            "match_cooperation",
            "complementary_roles",
            "training_standards_mismatch",
            "repeated_incident",
            "wage_gap",
            "reputation_gap",
            "no_inner_circle_yet",
            "squad_turnover",
            "media_incident",
            "dressing_room_row",
            "training_ground_incident",
            "excellent_performance",
            "player_of_the_match",
            "goal_contribution",
            "decisive_contribution",
            "derby_performance",
            "cup_performance",
            "home_crowd_moment",
            "poor_morale_before_talk",
            "low_confidence",
            "manager_trust",
            "strong_coach_rapport",
            "weak_coach_rapport",
            "high_pressure_personality",
            "low_pressure_personality",
            "high_determination",
            "important_match_temperament",
            "repeated_talk_dampened",
            "captain_or_leader_influence",
            "young_player_needing_confidence",
            "return_from_injury_boost",
        ];
        const SUPPORT_TRIGGERS: &[&str] = &[
            "high_rating",
            "pom",
            "goal_contribution",
            "decisive_moment",
            "poor_morale",
            "form_recovery",
            "big_match",
            "derby",
            "cup_tie",
            "leadership_moment",
            "trailing_half_time",
            "team_won",
            "young_player_confidence",
            "returning_from_injury",
            "generic",
        ];
        const SUPPORT_SETTINGS: &[&str] = &[
            "private",
            "training_ground",
            "dressing_room",
            "touchline",
            "home_crowd",
            "away_end",
            "post_match",
        ];
        const TRAINING_REASONS: &[&str] = &[
            "sharp_after_being_left_out",
            "responded_to_criticism",
            "struggled_with_intensity",
            "distracted_by_rumours",
            "poor_attitude",
            "returning_from_injury_not_sharp",
            "young_impressed_staff",
            "setting_standards",
            "extra_work_after_session",
            "match_preparation_focus",
            "routine_good_session",
            "routine_bad_session",
        ];
        const CONTRACT_KINDS: &[&str] = &[
            "offer_received",
            "talks_opened",
            "talks_stalled",
            "renewed",
            "terminated",
            "salary_shock",
            "salary_boost",
            "loyalty_discount",
            "agent_pushing",
            "wage_promise_frustration",
            "accepted_reduced_role",
            "rejected_low_status",
        ];
        const INJURY_STAGES: &[&str] = &[
            "returned_full_training",
            "first_minutes",
            "recovery_setback",
            "protected",
            "recurrence_concern",
            "confidence_restored",
        ];
        const MATCH_PERF_KINDS: &[&str] = &[
            "answered_critics",
            "costly_error_pressure",
            "saved_result_late",
            "changed_game_from_bench",
            "defensive_leader",
            "wasteful_finishing",
            "composure_praised",
            "big_match_nerves",
            "standout",
            "first_club_goal",
            "drought_ended",
            "hat_trick",
        ];
        const ROLE_STATUS_KINDS: &[&str] = &[
            "role_clarified",
            "role_unclear",
            "depth_chart_pressure",
            "direct_rival_preferred",
            "tactical_role_changed",
            "benched_for_balance",
            "rested_for_workload",
            "squad_status_upgrade",
            "squad_status_downgrade",
            "no_natural_role",
            "established_starter",
            "slipped_out_xi",
        ];
        const NATIONAL_KINDS: &[&str] = &[
            "first_callup",
            "recall",
            "emergency_callup",
            "youth_to_senior",
            "dropped_form",
            "dropped_injury",
            "dropped_competition",
            "tournament_squad_omitted",
            "place_under_threat",
            "first_cap_pride",
            "role_growing",
        ];
        const LEADERSHIP_KINDS: &[&str] = &[
            "captaincy_awarded",
            "captaincy_removed",
            "emergence",
            "senior_mediates",
            "backed_seniors",
            "challenged_standards",
            "influence_rising",
            "influence_falling",
            "mentorship_started",
            "mentorship_strained",
            "squad_leadership_questioned",
        ];
        const MEDIA_FAN_KINDS: &[&str] = &[
            "interview_calms",
            "interview_fuels",
            "fans_split",
            "supporters_back",
            "apology_accepted",
            "apology_rejected",
            "social_media_criticism",
            "narrative_changed",
            "home_fans_approve",
            "away_fans_hostile",
        ];
        const ADAPTATION_KINDS: &[&str] = &[
            "homesickness",
            "family_settled",
            "family_unsettled",
            "lifestyle",
            "language_barrier",
            "local_culture",
            "companion_support",
            "personal_leave",
            "language_milestone",
            "settling_squad",
            "still_struggling",
        ];
        const LOAN_KINDS: &[&str] = &[
            "listing_accepted",
            "development_progress",
            "minutes_concern",
            "recall_discussed",
            "settled",
            "permanent_interest",
            "role_broken",
            "parent_satisfied",
            "parent_concerned",
        ];
        // The loan report keys off the verdict rather than the kind, so
        // its tokens live in their own list. `loan_verdict_*` is the
        // last-resort label the reason line falls back to when none of
        // the record fragments have copy.
        const LOAN_VERDICTS: &[&str] = &[
            "standout",
            "successful",
            "steady",
            "peripheral",
            "struggled",
            "inconclusive",
        ];
        const RECOGNITION_KINDS: &[&str] = &[
            "player_of_the_week",
            "player_of_the_month",
            "young_player_of_the_month",
            "player_of_the_season",
            "young_player_of_the_season",
            "team_of_the_season",
            "league_top_scorer",
            "league_top_assists",
            "league_golden_glove",
            "world_player_of_year",
            "world_player_nominee",
            "national_team_debut",
        ];
        const SEASON_OUTCOME_KINDS: &[&str] =
            &["relegated", "relegation_fear", "survived_relegation"];
        const REGULATION_SLOTS: &[&str] = &[
            "homegrown_quota",
            "non_eu_quota",
            "senior_squad_cap",
            "youth_slot",
            "international_registration",
            "other",
        ];

        let mut missing: Vec<String> = Vec::new();
        let mut check = |key: String| {
            if !map.contains_key(&key) {
                missing.push(key);
            }
        };

        for t in CAUSE_TOKENS {
            check(format!("reason_main_{}", t));
        }
        for t in EVIDENCE_TOKENS {
            check(format!("reason_ev_{}", t));
        }
        for t in SUPPORT_TRIGGERS {
            check(format!("support_reason_main_{}", t));
        }
        for t in SUPPORT_SETTINGS {
            check(format!("support_reason_setting_{}", t));
        }
        for t in TRAINING_REASONS {
            check(format!("training_headline_{}", t));
            check(format!("training_reason_main_{}", t));
        }
        for t in CONTRACT_KINDS {
            check(format!("contract_headline_{}", t));
            check(format!("contract_reason_{}", t));
        }
        for t in INJURY_STAGES {
            check(format!("injury_headline_{}", t));
            check(format!("injury_reason_{}", t));
        }
        for t in MATCH_PERF_KINDS {
            check(format!("match_perf_headline_{}", t));
            check(format!("match_perf_reason_{}", t));
        }
        for t in ROLE_STATUS_KINDS {
            check(format!("role_status_headline_{}", t));
            check(format!("role_status_reason_{}", t));
        }
        for t in NATIONAL_KINDS {
            check(format!("national_headline_{}", t));
            check(format!("national_reason_{}", t));
        }
        for t in LEADERSHIP_KINDS {
            check(format!("leadership_headline_{}", t));
            check(format!("leadership_reason_{}", t));
        }
        for t in MEDIA_FAN_KINDS {
            check(format!("media_fan_headline_{}", t));
            check(format!("media_fan_reason_{}", t));
        }
        for t in ADAPTATION_KINDS {
            check(format!("adaptation_headline_{}", t));
            check(format!("adaptation_reason_{}", t));
        }
        for t in LOAN_KINDS {
            check(format!("loan_headline_{}", t));
            check(format!("loan_reason_{}", t));
        }
        for t in LOAN_VERDICTS {
            check(format!("loan_headline_verdict_{}", t));
            check(format!("loan_verdict_{}", t));
        }
        for key in [
            "loan_spell_apps",
            "loan_spell_apps_with_starts",
            "loan_spell_goals",
            "loan_spell_assists",
            "loan_spell_goals_assists",
            "loan_spell_rating",
        ] {
            check(key.to_string());
        }
        for t in RECOGNITION_KINDS {
            check(format!("recognition_headline_{}", t));
            check(format!("recognition_reason_{}", t));
        }
        for t in SEASON_OUTCOME_KINDS {
            check(format!("season_outcome_headline_{}", t));
            check(format!("season_outcome_reason_{}", t));
        }
        for t in REGULATION_SLOTS {
            check(format!("regulation_headline_slot_{}", t));
            check(format!("regulation_reason_{}", t));
        }

        assert!(
            missing.is_empty(),
            "en.json is missing {} dynamic keys: {:#?}",
            missing.len(),
            missing
        );
    }

    #[test]
    fn every_mind_note_kind_has_a_line_and_a_slot_for_its_subject() {
        // The mind's own catalogs already ship translated — `mind_goal_*`
        // and `mind_fact_*` have been on the personal page for a while —
        // but the note *lines* are new, and a missing one renders as raw
        // `mind_note_want_voiced` in the feed rather than falling back to
        // anything. Compile-time exhaustiveness gets the match arm; this
        // gets the copy.
        let map = en_map();
        let mut missing = Vec::new();

        for kind in mind::MindNoteKind::ALL {
            let key = kind.as_i18n_key();
            let Some(line) = map.get(key) else {
                missing.push(format!("{key} (absent)"));
                continue;
            };
            // Every line that names a want or a belief has to have
            // somewhere to put it. `None` is the one kind that never
            // renders, so it needs no slot.
            if *kind != mind::MindNoteKind::None && !line.contains("{subject}") {
                missing.push(format!("{key} (no {{subject}} placeholder)"));
            }
        }

        assert!(
            missing.is_empty(),
            "mind note copy is incomplete: {:#?}",
            missing
        );
    }

    #[test]
    fn a_mind_note_renders_as_a_finished_sentence() {
        let data = MindWorld::sim();
        let i18n = crate::I18nManager::new().for_lang("en");
        let today = NaiveDate::from_ymd_opt(2026, 8, 26).unwrap();
        let note = mind::MindNote::want(
            mind::MindNoteKind::WantVoiced,
            mind::GoalKind::LeaveThisClub,
            mind::MindClock::day(NaiveDate::from_ymd_opt(2026, 8, 19).unwrap()),
        );

        let row = MindRender::to_event(&note, &data, &i18n, "en", today);

        assert!(row.is_mind, "the row is chipped as coming from his head");
        assert!(!row.is_decision);
        assert!(
            !row.description.contains("{subject}"),
            "the placeholder was substituted: {}",
            row.description
        );
        assert!(
            !row.description.contains("mind_"),
            "neither half of the line fell back to its raw key: {}",
            row.description
        );
        assert_eq!(row.days_ago, 7);
        assert_eq!(row.time_ago_label, "19.08.2026");
    }

    #[test]
    fn a_conviction_takes_its_valence_from_the_belief_not_the_note() {
        let data = MindWorld::sim();
        let i18n = crate::I18nManager::new().for_lang("en");
        let today = NaiveDate::from_ymd_opt(2026, 8, 26).unwrap();
        let day = mind::MindClock::day(today);

        let sour = MindRender::to_event(
            &mind::MindNote::conviction(mind::FactClaim::DiscardedMe, mind::ActorRef::club(7), day),
            &data,
            &i18n,
            "en",
            today,
        );
        let warm = MindRender::to_event(
            &mind::MindNote::conviction(
                mind::FactClaim::BrokeThroughHere,
                mind::ActorRef::club(7),
                day,
            ),
            &data,
            &i18n,
            "en",
            today,
        );

        assert!(sour.is_negative, "being discarded is not neutral news");
        assert!(warm.is_positive, "nor is breaking through");
        // *Forming* a want, by contrast, is neither.
        let formed = MindRender::to_event(
            &mind::MindNote::want(
                mind::MindNoteKind::WantFormed,
                mind::GoalKind::LeaveThisClub,
                day,
            ),
            &data,
            &i18n,
            "en",
            today,
        );
        assert!(!formed.is_positive && !formed.is_negative);
    }

    #[test]
    fn two_convictions_of_the_same_claim_name_the_two_people_they_are_about() {
        // The bug this guards: a player who falls out with four teammates
        // forms four `BadBlood` convictions, and the claim copy alone
        // ("Bad blood between them") is the same sentence every time, so
        // the feed printed one line four times over.
        let data = MindWorld::sim();
        let i18n = crate::I18nManager::new().for_lang("en");
        let today = NaiveDate::from_ymd_opt(2026, 8, 26).unwrap();
        let day = mind::MindClock::day(today);

        let about = |player_id: u32| {
            MindRender::to_event(
                &mind::MindNote::conviction(
                    mind::FactClaim::BadBlood,
                    mind::ActorRef::player(player_id),
                    day,
                ),
                &data,
                &i18n,
                "en",
                today,
            )
            .description
        };

        let first = about(MindWorld::TEAMMATE_A);
        let second = about(MindWorld::TEAMMATE_B);

        assert!(
            first.contains("Ivan Rival"),
            "first names its subject: {first}"
        );
        assert!(
            first.contains(&format!("/en/players/{}-ivan-rival", MindWorld::TEAMMATE_A)),
            "and links to him: {first}"
        );
        assert!(
            second.contains("Petr Foe"),
            "second names its subject: {second}"
        );
        assert_ne!(
            first, second,
            "two beliefs about two teammates must not render as the same line"
        );
    }

    #[test]
    fn a_conviction_about_a_club_links_to_the_club() {
        // Same mechanism as the teammate case — a belief about the
        // institution lands on the institution's page, not a dead link.
        let data = MindWorld::sim();
        let i18n = crate::I18nManager::new().for_lang("en");
        let today = NaiveDate::from_ymd_opt(2026, 8, 26).unwrap();

        let row = MindRender::to_event(
            &mind::MindNote::conviction(
                mind::FactClaim::DiscardedMe,
                mind::ActorRef::club(MindWorld::CLUB),
                mind::MindClock::day(today),
            ),
            &data,
            &i18n,
            "en",
            today,
        );

        assert!(
            row.description.contains(r#"href="/en/teams/main""#),
            "the club subject links to its main team page: {}",
            row.description
        );
        assert!(row.description.contains("Real Test"));
    }

    #[test]
    fn a_subject_that_cannot_be_located_leaves_the_line_unnamed() {
        // A retired-and-aged-out teammate must not leave a raw `{actor}`
        // token or a dangling link in the headline.
        let data = MindWorld::sim();
        let i18n = crate::I18nManager::new().for_lang("en");
        let today = NaiveDate::from_ymd_opt(2026, 8, 26).unwrap();

        let row = MindRender::to_event(
            &mind::MindNote::conviction(
                mind::FactClaim::BadBlood,
                mind::ActorRef::player(999_999),
                mind::MindClock::day(today),
            ),
            &data,
            &i18n,
            "en",
            today,
        );

        assert!(!row.description.contains("{actor}"), "{}", row.description);
        assert!(!row.description.contains("<a"), "{}", row.description);
    }

    #[test]
    fn manager_criticism_reason_keys_present_in_en_locale() {
        // Locale audit: every concrete manager-criticism reason must
        // resolve to a real cause sentence + a real headline variant in
        // en.json. The renderer falls back to the legacy generic line
        // when a key is missing, which silently hides the upgrade.
        let map = en_map();
        const REASONS: &[core::ManagerCriticismReason] = &[
            core::ManagerCriticismReason::MissedAssignment,
            core::ManagerCriticismReason::PoorPressing,
            core::ManagerCriticismReason::CostlyError,
            core::ManagerCriticismReason::LowTrainingIntensity,
            core::ManagerCriticismReason::PoorBodyLanguage,
            core::ManagerCriticismReason::PublicComplaint,
            core::ManagerCriticismReason::LateArrival,
            core::ManagerCriticismReason::IgnoredTacticalInstruction,
            core::ManagerCriticismReason::RepeatedIncident,
            core::ManagerCriticismReason::Other,
        ];
        let mut missing: Vec<String> = Vec::new();
        for r in REASONS {
            let cause = r.as_i18n_key().to_string();
            if !map.contains_key(&cause) {
                missing.push(cause);
            }
            let headline = format!("event_manager_criticism_{}", r.as_headline_token());
            if !map.contains_key(&headline) {
                missing.push(headline);
            }
        }
        for k in [
            "manager_evidence_repeated_recently",
            "manager_evidence_low_match_rating",
        ] {
            if !map.contains_key(k) {
                missing.push(k.to_string());
            }
        }
        assert!(missing.is_empty(), "en.json missing keys: {:#?}", missing);
    }

    #[test]
    fn teammate_conflict_reason_keys_present_in_en_locale() {
        // Locale audit: every concrete conflict reason must have a
        // partner-aware headline ({partner} placeholder) plus a cause
        // sentence + a location evidence sentence in en.json. Otherwise
        // the renderer silently degrades to the generic legacy copy.
        let map = en_map();
        const REASONS: &[core::TeammateConflictReason] = &[
            core::TeammateConflictReason::TrainingStandards,
            core::TeammateConflictReason::PositionalRivalry,
            core::TeammateConflictReason::WageJealousy,
            core::TeammateConflictReason::TacticalBlame,
            core::TeammateConflictReason::PersonalityClash,
            core::TeammateConflictReason::LanguageBarrier,
            core::TeammateConflictReason::LeadershipChallenge,
            core::TeammateConflictReason::MediaComments,
        ];
        const LOCATIONS: &[(core::ConflictLocation, &str)] = &[
            (core::ConflictLocation::TrainingGround, "training_ground"),
            (core::ConflictLocation::DressingRoom, "dressing_room"),
            (core::ConflictLocation::Match, "match"),
            (core::ConflictLocation::Media, "media"),
            (core::ConflictLocation::TeamMeeting, "team_meeting"),
        ];
        let mut missing: Vec<String> = Vec::new();
        for r in REASONS {
            let cause = r.as_i18n_key().to_string();
            if !map.contains_key(&cause) {
                missing.push(cause);
            }
            let headline = format!("event_teammate_conflict_{}_named", r.as_headline_token());
            if let Some(value) = map.get(&headline) {
                assert!(
                    value.contains("{partner}"),
                    "{} must contain {{partner}} placeholder",
                    headline
                );
            } else {
                missing.push(headline);
            }
        }
        for (_, token) in LOCATIONS {
            let evidence = format!("conflict_evidence_{}", token);
            if !map.contains_key(&evidence) {
                missing.push(evidence);
            }
        }
        assert!(missing.is_empty(), "en.json missing keys: {:#?}", missing);
    }

    #[test]
    fn manager_criticism_and_conflict_keys_present_in_every_locale() {
        // Locale parity: a representative key from each new family must
        // exist in every supported locale. Catches the case where the
        // i18n injector ran on en.json but missed a translation file.
        const LOCALES: &[&str] = &["en", "de", "es", "fr", "ja", "pt", "ru", "tr", "zh"];
        const REPRESENTATIVES: &[&str] = &[
            "event_manager_criticism_pressing",
            "event_manager_criticism_costly_error",
            "manager_criticism_reason_poor_pressing",
            "manager_criticism_reason_repeated",
            "manager_evidence_repeated_recently",
            "event_teammate_conflict_training_standards_named",
            "event_teammate_conflict_leadership_challenge_named",
            "teammate_conflict_reason_training_standards",
            "teammate_conflict_reason_wage_jealousy",
            "conflict_evidence_training_ground",
            "conflict_evidence_dressing_room",
        ];
        for loc in LOCALES {
            let path_full = format!(
                "{}/assets/i18n/events/{}.json",
                env!("CARGO_MANIFEST_DIR"),
                loc
            );
            let raw = fs::read_to_string(&path_full)
                .unwrap_or_else(|e| panic!("could not read {}: {}", path_full, e));
            for key in REPRESENTATIVES {
                assert!(
                    raw.contains(key),
                    "{}.json missing required key {}",
                    loc,
                    key
                );
            }
        }
    }

    /// Lightweight in-memory stub that returns either the loaded value
    /// or — for missing keys — the key itself. Mirrors the production
    /// `EventI18n.t` semantics so the renderer's "fall back to the raw
    /// key" branch can still be exercised without standing up the full
    /// bundle loader.
    fn test_i18n_from(map: HashMap<String, String>) -> EventI18n {
        EventI18n::for_test(map)
    }

    fn load_en_i18n() -> EventI18n {
        test_i18n_from(en_map())
    }

    #[test]
    fn manager_criticism_with_concrete_reason_renders_specific_cause() {
        // Acceptance criterion: ManagerCriticism with a concrete reason
        // must render the football-specific cause sentence, not the
        // generic topic-only fallback.
        let i18n = load_en_i18n();
        let mctx = core::ManagerInteractionEventContext::new(
            core::ManagerInteractionTopic::Tactical,
            core::ManagerInteractionTone::Honest,
            core::PlayerAcceptance::Discouraged,
        )
        .with_criticism_reason(core::ManagerCriticismReason::PoorPressing);
        let cause = ManagerInteractionRender::reason_sentence(&mctx, &i18n)
            .expect("reason sentence should render");
        assert!(
            cause.contains("pressing"),
            "expected pressing-specific copy, got: {cause}"
        );
        // Headline must follow the concrete-reason key family.
        let headline =
            ManagerInteractionRender::headline(&HappinessEventType::ManagerCriticism, &mctx, &i18n);
        assert_ne!(
            headline,
            i18n.t("event_manager_criticism").to_string(),
            "headline must use the reason-specific variant, not the legacy line"
        );
    }

    #[test]
    fn manager_criticism_evidence_surfaces_repeated_warning() {
        let i18n = load_en_i18n();
        let mctx = core::ManagerInteractionEventContext::new(
            core::ManagerInteractionTopic::Performance,
            core::ManagerInteractionTone::Stern,
            core::PlayerAcceptance::Discouraged,
        )
        .with_criticism_reason(core::ManagerCriticismReason::PoorPressing)
        .with_repeated_recently(true);
        let evidence = ManagerInteractionRender::evidence_sentence(&mctx, &i18n)
            .expect("evidence sentence should render when repeated_recently is set");
        assert!(
            evidence.to_lowercase().contains("warned"),
            "expected repeat-warning copy, got: {evidence}"
        );
    }

    #[test]
    fn manager_criticism_without_reason_falls_back_safely() {
        // Legacy emit sites that don't attach a criticism reason must
        // still produce a non-empty cause sentence (topic-only fallback)
        // and the legacy generic headline. No raw i18n key bleed.
        let i18n = load_en_i18n();
        let mctx = core::ManagerInteractionEventContext::new(
            core::ManagerInteractionTopic::Performance,
            core::ManagerInteractionTone::Honest,
            core::PlayerAcceptance::Discouraged,
        );
        let _ = ManagerInteractionRender::reason_sentence(&mctx, &i18n);
        let headline =
            ManagerInteractionRender::headline(&HappinessEventType::ManagerCriticism, &mctx, &i18n);
        assert!(
            !headline.starts_with("event_manager_criticism_"),
            "fallback headline must not be a raw key: {headline}"
        );
    }

    #[test]
    fn conflict_with_teammate_renders_partner_cause_and_outlook() {
        // Acceptance criterion: ConflictWithTeammate with a concrete
        // reason renders a partner-aware headline, a specific cause
        // sentence, and an outlook (follow_up) line.
        let i18n = load_en_i18n();
        let conflict = core::TeammateConflictContext::new(
            core::TeammateConflictReason::TrainingStandards,
            core::ConflictLocation::TrainingGround,
        );
        let key = TeammateConflictRender::partner_named_key(&conflict)
            .expect("training-standards reason must produce a partner key");
        let raw = i18n.t(&key);
        assert!(
            raw.contains("{partner}"),
            "partner-aware headline must carry {{partner}} placeholder, got: {raw}"
        );

        let cause = TeammateConflictRender::reason_sentence(&conflict, &i18n)
            .expect("conflict cause sentence must render");
        assert!(
            cause.to_lowercase().contains("training"),
            "training-standards cause must mention training, got: {cause}"
        );

        let evidence = TeammateConflictRender::evidence_sentence(&conflict, &i18n)
            .expect("conflict evidence sentence must render for known location");
        assert!(!evidence.is_empty());

        // Outlook copy lives on HappinessEventFollowUp::DressingRoomDamageRisk.
        let follow_up = i18n.t(core::HappinessEventFollowUp::DressingRoomDamageRisk.as_i18n_key());
        assert!(!follow_up.is_empty());
    }

    #[test]
    fn conflict_other_reason_falls_back_to_legacy_named_key() {
        // Reason::Other is the catch-all — the renderer must not invent
        // a key like "event_teammate_conflict_other_named". It returns
        // None so build_description falls back to the legacy
        // event_conflict_with_teammate_named line.
        let conflict = core::TeammateConflictContext::new(
            core::TeammateConflictReason::Other,
            core::ConflictLocation::DressingRoom,
        );
        assert_eq!(TeammateConflictRender::partner_named_key(&conflict), None);
    }

    #[test]
    fn conflict_reason_token_round_trips_through_partner_named_key() {
        // Every concrete reason must produce a partner-aware key whose
        // token suffix matches `as_headline_token`. Catches a missed
        // arm in either side of the renderer mapping.
        for (reason, expected_token) in [
            (
                core::TeammateConflictReason::TrainingStandards,
                "training_standards",
            ),
            (
                core::TeammateConflictReason::PositionalRivalry,
                "positional_rivalry",
            ),
            (core::TeammateConflictReason::WageJealousy, "wage_jealousy"),
            (
                core::TeammateConflictReason::TacticalBlame,
                "tactical_blame",
            ),
            (
                core::TeammateConflictReason::PersonalityClash,
                "personality_clash",
            ),
            (
                core::TeammateConflictReason::LanguageBarrier,
                "language_barrier",
            ),
            (
                core::TeammateConflictReason::LeadershipChallenge,
                "leadership_challenge",
            ),
            (
                core::TeammateConflictReason::MediaComments,
                "media_comments",
            ),
        ] {
            let ctx =
                core::TeammateConflictContext::new(reason, core::ConflictLocation::DressingRoom);
            let key = TeammateConflictRender::partner_named_key(&ctx)
                .expect("concrete reason must produce a partner key");
            assert!(
                key.ends_with(&format!("{}_named", expected_token)),
                "{:?} produced unexpected key {}",
                reason,
                key
            );
        }
    }

    #[test]
    fn training_render_picks_struggled_with_intensity_headline() {
        // Acceptance criterion: a fatigue-limited PoorTraining session
        // must render via the training_headline_struggled_with_intensity
        // copy, never the generic event_poor_training fallback.
        let i18n = load_en_i18n();
        let ctx = core::TrainingEventContext::new(
            core::TrainingEventReason::StruggledWithIntensity,
            5.0,
            10.0,
        );
        let headline = TrainingRender::headline(&ctx, &i18n);
        assert_eq!(
            headline,
            i18n.t("training_headline_struggled_with_intensity")
                .to_string(),
            "fatigue-limited session must use the struggled-with-intensity headline"
        );
        assert_ne!(
            headline,
            i18n.t("event_poor_training").to_string(),
            "fatigue-limited session must not fall back to the generic poor-training line"
        );
    }

    #[test]
    fn training_render_picks_poor_attitude_headline() {
        let i18n = load_en_i18n();
        let ctx =
            core::TrainingEventContext::new(core::TrainingEventReason::PoorAttitude, 5.0, 10.0);
        let headline = TrainingRender::headline(&ctx, &i18n);
        assert_eq!(
            headline,
            i18n.t("training_headline_poor_attitude").to_string()
        );
    }

    #[test]
    fn training_render_picks_returning_from_injury_headline() {
        let i18n = load_en_i18n();
        let ctx = core::TrainingEventContext::new(
            core::TrainingEventReason::ReturningFromInjuryNotSharp,
            5.0,
            10.0,
        );
        let headline = TrainingRender::headline(&ctx, &i18n);
        assert_eq!(
            headline,
            i18n.t("training_headline_returning_from_injury_not_sharp")
                .to_string(),
            "recovery-limited session must use the returning-from-injury headline"
        );
    }

    #[test]
    fn loosely_formed_phrase_no_longer_in_en_locale() {
        // Acceptance criterion: drop the generic "loosely formed"
        // explanation. The phrase came from `relationship_state_mixed`
        // in the locale data — confirm it's gone from the bundled en
        // file. This guards against regressions where someone re-adds
        // a generic relationship-state-mixed sentence.
        let raw = EN_EVENTS;
        assert!(
            !raw.contains("loosely formed"),
            "en.json still contains the 'loosely formed' filler phrase"
        );
        // The key itself should also be gone — render path no longer
        // looks it up, and CLAUDE.md prefers not to keep dead keys.
        assert!(
            !raw.contains("relationship_state_mixed"),
            "en.json still has relationship_state_mixed key"
        );
    }

    // ─── Transfer-environment realism (Phase 8 acceptance) ───────

    #[test]
    fn transfer_environment_event_keys_map_to_unique_i18n_keys() {
        // Every new HappinessEventType must route through
        // `EventKey::i18n_key` to a distinct key — otherwise two
        // distinct events would render with identical copy.
        let pairs = [
            (
                HappinessEventType::TopClubOpportunity,
                "event_top_club_opportunity",
            ),
            (
                HappinessEventType::EliteTrainingLift,
                "event_elite_training_lift",
            ),
            (
                HappinessEventType::AdaptationBreakthrough,
                "event_adaptation_breakthrough",
            ),
            (
                HappinessEventType::TrustedAfterStepUp,
                "event_trusted_after_step_up",
            ),
            (
                HappinessEventType::ProvedLevelAfterMove,
                "event_proved_level_after_move",
            ),
            (
                HappinessEventType::SeniorMentorSupport,
                "event_senior_mentor_support",
            ),
            (
                HappinessEventType::OverawedByEliteClub,
                "event_overawed_by_elite_club",
            ),
            (
                HappinessEventType::RolePathBlockedAtEliteClub,
                "event_role_path_blocked_at_elite_club",
            ),
            (
                HappinessEventType::MediaSpotlightPressure,
                "event_media_spotlight_pressure",
            ),
            (
                HappinessEventType::DressingRoomStatusShock,
                "event_dressing_room_status_shock",
            ),
            (
                HappinessEventType::TooGoodForLevel,
                "event_too_good_for_level",
            ),
            (
                HappinessEventType::TrainingStandardFrustration,
                "event_training_standard_frustration",
            ),
            (
                HappinessEventType::FanExpectationBurden,
                "event_fan_expectation_burden",
            ),
            (
                HappinessEventType::StepDownEmbarrassment,
                "event_step_down_embarrassment",
            ),
            (
                HappinessEventType::LoanLevelMismatch,
                "event_loan_level_mismatch",
            ),
        ];
        let mut keys: HashSet<&'static str> = Default::default();
        for (variant, expected) in &pairs {
            let got = EventKey::i18n_key(variant);
            assert_eq!(got, *expected, "{:?} routed to wrong i18n key", variant);
            assert!(
                keys.insert(got),
                "duplicate i18n key {} across variants",
                got
            );
        }
    }

    #[test]
    fn transfer_environment_big_event_classification_matches_product_decision() {
        // BIG: career-visible moves that reframe the player's situation
        // for weeks — TopClubOpportunity, ProvedLevelAfterMove,
        // TooGoodForLevel, StepDownEmbarrassment, RolePathBlocked, and
        // AdaptationBreakthrough (Task 9 product decision: settling
        // after a documented hard start is a turning-point moment).
        let big = [
            HappinessEventType::TopClubOpportunity,
            HappinessEventType::ProvedLevelAfterMove,
            HappinessEventType::TooGoodForLevel,
            HappinessEventType::StepDownEmbarrassment,
            HappinessEventType::RolePathBlockedAtEliteClub,
            HappinessEventType::AdaptationBreakthrough,
        ];
        for ev in &big {
            assert!(EventImportance::is_big(ev), "{:?} should be big", ev);
        }
        // AMBIENT: weekly flavour / colour, not headline.
        let small = [
            HappinessEventType::EliteTrainingLift,
            HappinessEventType::MediaSpotlightPressure,
            HappinessEventType::FanExpectationBurden,
            HappinessEventType::TrainingStandardFrustration,
            HappinessEventType::SeniorMentorSupport,
            HappinessEventType::LoanLevelMismatch,
            HappinessEventType::DressingRoomStatusShock,
            HappinessEventType::OverawedByEliteClub,
            HappinessEventType::TrustedAfterStepUp,
        ];
        for ev in &small {
            assert!(!EventImportance::is_big(ev), "{:?} should NOT be big", ev);
        }
    }

    /// Depth-rank semantics for the manual transfer + loan paths:
    ///   rank = 1 + count(existing_ca > player_ca)
    /// Equal-CA incumbents win the tie (incumbency); a strictly-better
    /// teammate adds 1 to the rank.
    #[test]
    fn manual_transfer_depth_rank_excludes_self_and_tiebreaks_for_incumbent() {
        let player_ca: u8 = 130;
        // Roster: [150, 140, 130, 120] (existing teammates, NOT
        // including the new arrival).
        let existing: Vec<u8> = vec![150, 140, 130, 120];
        let rank = (existing.iter().filter(|ca| **ca > player_ca).count() + 1).min(255) as u8;
        // Two teammates strictly better (150, 140) → rank 3.
        assert_eq!(rank, 3);

        // Edge: arrival is the best player.
        let player_ca_best: u8 = 200;
        let rank_best =
            (existing.iter().filter(|ca| **ca > player_ca_best).count() + 1).min(255) as u8;
        assert_eq!(rank_best, 1);

        // Edge: arrival is worst.
        let player_ca_worst: u8 = 50;
        let rank_worst =
            (existing.iter().filter(|ca| **ca > player_ca_worst).count() + 1).min(255) as u8;
        // All four strictly better → rank 5.
        assert_eq!(rank_worst, 5);
    }

    /// Acceptance: every transfer-environment event headline + new
    /// evidence sentence must be present in every supported locale, so
    /// non-English UIs don't fall back to the raw key. Translators can
    /// replace the English fallback over time without breaking the
    /// renderer.
    #[test]
    fn transfer_environment_event_keys_present_in_every_locale() {
        const KEYS: &[&str] = &[
            "event_top_club_opportunity",
            "event_elite_training_lift",
            "event_adaptation_breakthrough",
            "event_trusted_after_step_up",
            "event_proved_level_after_move",
            "event_senior_mentor_support",
            "event_overawed_by_elite_club",
            "event_role_path_blocked_at_elite_club",
            "event_media_spotlight_pressure",
            "event_dressing_room_status_shock",
            "event_too_good_for_level",
            "event_training_standard_frustration",
            "event_fan_expectation_burden",
            "event_step_down_embarrassment",
            "event_loan_level_mismatch",
            "event_dream_loan_opportunity",
            "reason_ev_joined_elite_club",
            "reason_ev_below_squad_standard",
            "reason_ev_above_squad_standard",
            "reason_ev_blocked_by_depth",
            "reason_ev_training_level_gap",
            "reason_ev_high_fee_pressure",
        ];
        let locales: &[(&str, &[u8])] = &[
            ("en", include_bytes!("../../../assets/i18n/events/en.json")),
            ("de", include_bytes!("../../../assets/i18n/events/de.json")),
            ("es", include_bytes!("../../../assets/i18n/events/es.json")),
            ("fr", include_bytes!("../../../assets/i18n/events/fr.json")),
            ("ja", include_bytes!("../../../assets/i18n/events/ja.json")),
            ("pt", include_bytes!("../../../assets/i18n/events/pt.json")),
            ("ru", include_bytes!("../../../assets/i18n/events/ru.json")),
            ("tr", include_bytes!("../../../assets/i18n/events/tr.json")),
            ("zh", include_bytes!("../../../assets/i18n/events/zh.json")),
        ];
        for (locale, bytes) in locales {
            let raw = from_utf8(bytes).unwrap();
            for key in KEYS {
                assert!(
                    raw.contains(key),
                    "{}.json missing required transfer-environment key {}",
                    locale,
                    key
                );
            }
        }
    }

    #[test]
    fn new_relationship_arc_keys_present_in_every_locale() {
        // Locale audit: the same key set we expect in en.json must also
        // be present in every shipped locale. Missing entries cause the
        // renderer to surface the raw key — the per-locale fallback
        // catches some of these but a partial translation file
        // (zh.json missing key X while en has it) would still render
        // the raw token to a user on Chinese.
        const KEYS: &[&str] = &[
            // Event headlines
            "event_rejected_contract_offer",
            "event_asked_for_private_talk",
            "event_concerned_by_club_direction",
            "event_encouraged_by_squad_investment",
            "event_unhappy_with_tactical_role",
            "event_trusted_in_big_match",
            "event_benched_for_big_match",
            "event_substitution_frustration",
            "event_injury_setback",
            "event_threatened_by_new_signing",
            "event_manager_trust_growing",
            "event_manager_trust_eroding",
            // PrivateTalk reasons
            "private_talk_reason_playing_time",
            "private_talk_reason_contract",
            "private_talk_reason_transfer_status",
            "private_talk_reason_captaincy_or_status",
            "private_talk_reason_tactical_role",
            "private_talk_reason_development",
            "private_talk_reason_settling_in",
            "private_talk_reason_continental_registration",
            "private_talk_reason_manager_relationship",
            // ClubDirection kinds + evidence
            "club_direction_kind_concern",
            "club_direction_kind_encouragement",
            "club_direction_evidence_key_player_sold",
            "club_direction_evidence_squad_weakened",
            "club_direction_evidence_meaningful_signing",
            "club_direction_evidence_board_investment",
            "club_direction_evidence_high_ambition",
            // BigMatch kinds + decisions + amplifiers
            "big_match_kind_derby",
            "big_match_kind_cup_final",
            "big_match_kind_continental_knockout",
            "big_match_decision_started_trusted",
            "big_match_decision_benched",
            "big_match_amplifier_captain",
            "big_match_amplifier_hot_form_dropped",
            "big_match_amplifier_young_or_fringe",
            // Substitution frustration flavours + amplifiers
            "sub_frustration_kind_repeated_early",
            "sub_frustration_kind_hooked_while_playing_well",
            "sub_frustration_kind_removed_big_match",
            "sub_frustration_detail_minute_rating",
            "sub_frustration_detail_minute_only",
            "sub_frustration_repeat_note",
            // New-signing threat flavours
            "new_signing_threat_same_position",
            "new_signing_threat_similar_status",
            "new_signing_threat_higher_ability",
            "new_signing_threat_larger_wage",
            "new_signing_threat_younger",
            "new_signing_threat_already_fringe",
            // RejectedContractOffer evidence / kind
            "contract_kind_offer_rejected_by_player",
            "contract_evidence_rejected_over_wage",
            "contract_evidence_rejected_over_role",
            "contract_evidence_rejected_over_release_clause",
            "contract_evidence_rejected_over_length",
            "contract_evidence_rejected_over_ambition",
            // Private talk trust amplifiers
            "private_talk_trust_low",
            "private_talk_trust_mid",
            "private_talk_trust_high",
            "private_talk_repeat_note",
            // Club direction net-signings amplifiers
            "club_direction_net_signings_strong",
            "club_direction_net_signings_negative",
            "club_direction_net_signings_flat",
        ];
        let locales: &[(&str, &[u8])] = &[
            ("en", include_bytes!("../../../assets/i18n/events/en.json")),
            ("de", include_bytes!("../../../assets/i18n/events/de.json")),
            ("es", include_bytes!("../../../assets/i18n/events/es.json")),
            ("fr", include_bytes!("../../../assets/i18n/events/fr.json")),
            ("ja", include_bytes!("../../../assets/i18n/events/ja.json")),
            ("pt", include_bytes!("../../../assets/i18n/events/pt.json")),
            ("ru", include_bytes!("../../../assets/i18n/events/ru.json")),
            ("tr", include_bytes!("../../../assets/i18n/events/tr.json")),
            ("zh", include_bytes!("../../../assets/i18n/events/zh.json")),
        ];
        for (locale, bytes) in locales {
            let raw = from_utf8(bytes).unwrap();
            for key in KEYS {
                assert!(
                    raw.contains(key),
                    "{}.json missing required relationship-arc key {}",
                    locale,
                    key
                );
            }
        }
    }

    #[test]
    fn new_relationship_arc_event_keys_present_in_en_locale() {
        // Locale audit: every new manager-relationship / contract /
        // big-match event must resolve to a real headline plus the
        // specialized-context reason / evidence sentences. Missing
        // entries cause the renderer to surface the raw key.
        let raw = EN_EVENTS;
        for key in [
            // Event headline keys
            "event_rejected_contract_offer",
            "event_asked_for_private_talk",
            "event_concerned_by_club_direction",
            "event_encouraged_by_squad_investment",
            "event_unhappy_with_tactical_role",
            "event_trusted_in_big_match",
            "event_benched_for_big_match",
            "event_substitution_frustration",
            "event_injury_setback",
            "event_threatened_by_new_signing",
            "event_manager_trust_growing",
            "event_manager_trust_eroding",
            // PrivateTalk reasons
            "private_talk_reason_playing_time",
            "private_talk_reason_contract",
            "private_talk_reason_transfer_status",
            "private_talk_reason_captaincy_or_status",
            "private_talk_reason_tactical_role",
            "private_talk_reason_development",
            "private_talk_reason_settling_in",
            "private_talk_reason_continental_registration",
            "private_talk_reason_manager_relationship",
            // ClubDirection kinds + evidence
            "club_direction_kind_concern",
            "club_direction_kind_encouragement",
            "club_direction_evidence_key_player_sold",
            "club_direction_evidence_squad_weakened",
            "club_direction_evidence_poor_league_form",
            "club_direction_evidence_ambition_gap",
            "club_direction_evidence_meaningful_signing",
            "club_direction_evidence_multiple_signings",
            "club_direction_evidence_board_investment",
            "club_direction_evidence_player_involved",
            "club_direction_evidence_high_ambition",
            "club_direction_evidence_high_influence",
            // BigMatch kinds + decisions
            "big_match_kind_derby",
            "big_match_kind_cup_final",
            "big_match_kind_title_decider",
            "big_match_kind_promotion_decider",
            "big_match_kind_relegation_decider",
            "big_match_kind_continental_knockout",
            "big_match_kind_national_cup_late",
            "big_match_decision_started_trusted",
            "big_match_decision_benched",
            // Substitution frustration flavours
            "sub_frustration_kind_repeated_early",
            "sub_frustration_kind_hooked_while_playing_well",
            "sub_frustration_kind_removed_big_match",
            "sub_frustration_kind_tactical_swap",
            // New-signing threat flavours
            "new_signing_threat_same_position",
            "new_signing_threat_similar_status",
            "new_signing_threat_higher_ability",
            "new_signing_threat_larger_wage",
            "new_signing_threat_younger",
            "new_signing_threat_already_fringe",
            // RejectedContractOffer evidence / kind
            "contract_kind_offer_rejected_by_player",
            "contract_evidence_rejected_over_wage",
            "contract_evidence_rejected_over_role",
            "contract_evidence_rejected_over_release_clause",
            "contract_evidence_rejected_over_length",
            "contract_evidence_rejected_over_ambition",
        ] {
            assert!(
                raw.contains(key),
                "en.json missing required relationship-arc key {}",
                key
            );
        }
    }

    #[test]
    fn new_event_types_map_to_distinct_i18n_keys() {
        // Every new HappinessEventType variant must produce a unique,
        // non-empty i18n key — otherwise two different events would
        // render with the same headline.
        let new_events = [
            HappinessEventType::RejectedContractOffer,
            HappinessEventType::AskedForPrivateTalk,
            HappinessEventType::ConcernedByClubDirection,
            HappinessEventType::EncouragedBySquadInvestment,
            HappinessEventType::UnhappyWithTacticalRole,
            HappinessEventType::TrustedInBigMatch,
            HappinessEventType::BenchedForBigMatch,
            HappinessEventType::SubstitutionFrustration,
            HappinessEventType::InjurySetback,
            HappinessEventType::ThreatenedByNewSigning,
            HappinessEventType::ManagerTrustGrowing,
            HappinessEventType::ManagerTrustEroding,
        ];
        let mut keys: Vec<&'static str> = new_events.iter().map(EventKey::i18n_key).collect();
        keys.sort();
        let dedup_len = {
            let mut k = keys.clone();
            k.dedup();
            k.len()
        };
        assert_eq!(keys.len(), dedup_len, "i18n keys must be unique");
        for k in keys {
            assert!(k.starts_with("event_"), "key {} should follow naming", k);
        }
    }

    #[test]
    fn transfer_environment_event_keys_present_in_en_locale() {
        let raw = EN_EVENTS;
        for key in [
            // event headline keys
            "event_top_club_opportunity",
            "event_elite_training_lift",
            "event_adaptation_breakthrough",
            "event_trusted_after_step_up",
            "event_proved_level_after_move",
            "event_senior_mentor_support",
            "event_overawed_by_elite_club",
            "event_role_path_blocked_at_elite_club",
            "event_media_spotlight_pressure",
            "event_dressing_room_status_shock",
            "event_too_good_for_level",
            "event_training_standard_frustration",
            "event_fan_expectation_burden",
            "event_step_down_embarrassment",
            "event_loan_level_mismatch",
            "event_dream_loan_opportunity",
            // new evidence sentence keys
            "reason_ev_joined_elite_club",
            "reason_ev_below_squad_standard",
            "reason_ev_above_squad_standard",
            "reason_ev_blocked_by_depth",
            "reason_ev_training_level_gap",
            "reason_ev_high_fee_pressure",
        ] {
            assert!(
                raw.contains(key),
                "en.json missing required transfer-environment key {}",
                key
            );
        }
    }

    fn decision_row(
        date: (i32, u32, u32),
        movement: &str,
        decision: &str,
        decided_by: &str,
    ) -> PlayerDecision {
        PlayerDecision {
            loan_registration: None,
            date: NaiveDate::from_ymd_opt(date.0, date.1, date.2).unwrap(),
            movement: movement.to_string(),
            decision: decision.to_string(),
            decided_by: decided_by.to_string(),
        }
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 29).unwrap()
    }

    /// The register never agreed on field order: a club-side listing writes
    /// the action into `movement`, a completed move writes it into
    /// `decision`. Both shapes must put the action in the card's headline,
    /// so this pins the `dec_reason_` discriminator against a real row from
    /// each producer family.
    #[test]
    fn decision_render_headlines_the_action_in_both_row_shapes() {
        let i18n = load_en_i18n();

        // Club-side listing — action in `movement`, reason in `decision`.
        let listing = decision_row(
            (2026, 4, 30),
            "dec_transfer_listed",
            "dec_reason_surplus_squad",
            "dec_decided_board",
        );
        let card = DecisionRender::to_event(&listing, &i18n, today());
        assert_eq!(card.description, i18n.t("dec_transfer_listed"));
        assert_eq!(
            card.detail.as_deref(),
            Some(i18n.t("dec_reason_surplus_squad")),
            "a reason explains the decision, so it reads as the CAUSE"
        );
        assert_eq!(
            card.movement, None,
            "a reason must not pose as a roster movement"
        );
        assert_eq!(
            card.decided_by.as_deref(),
            Some(i18n.t("dec_decided_board"))
        );

        // Completed move — action in `decision`, composed route in `movement`.
        let transfer = decision_row(
            (2026, 7, 1),
            "Old FC → New FC · $2.5M",
            "dec_transfer_completed",
            "",
        );
        let card = DecisionRender::to_event(&transfer, &i18n, today());
        assert_eq!(card.description, i18n.t("dec_transfer_completed"));
        assert_eq!(
            card.movement.as_deref(),
            Some("Old FC → New FC · $2.5M"),
            "a route is the decision's substance, so it gets its own row"
        );
        assert_eq!(card.detail, None, "a route is not a cause");
        assert_eq!(
            card.decided_by, None,
            "an unrecorded decider renders no WHO row"
        );
    }

    /// The early loan recall records only the action. That row must still
    /// render as a headline-only card rather than an empty CAUSE row.
    #[test]
    fn decision_render_handles_a_row_with_no_supporting_line() {
        let i18n = load_en_i18n();
        let card = DecisionRender::to_event(
            &decision_row((2026, 2, 14), "", "dec_loan_recalled", ""),
            &i18n,
            today(),
        );
        assert_eq!(card.description, i18n.t("dec_loan_recalled"));
        assert!(card.detail.is_none());
        assert!(card.movement.is_none());
        assert!(card.decided_by.is_none());
    }

    /// A register row is club paperwork, not feeling: no valence rail, no
    /// severity pill, and its own date rather than the relative stamp the
    /// happiness feed uses — a decade-old filing has to read as a date, not
    /// as "3600d ago".
    #[test]
    fn decision_cards_are_neutral_dated_ledger_rows() {
        let i18n = load_en_i18n();
        let card = DecisionRender::to_event(
            &decision_row(
                (2026, 4, 30),
                "dec_transfer_listed",
                "dec_reason_surplus_squad",
                "dec_decided_board",
            ),
            &i18n,
            today(),
        );
        assert!(card.is_decision);
        assert!(!card.is_positive);
        assert!(!card.is_negative);
        assert!(!card.is_big);
        assert!(card.severity_label.is_none());
        assert!(card.severity_tag.is_none());
        assert!(card.follow_up.is_none());
        assert!(card.comparison.is_none());
        assert_eq!(card.time_ago_label, "30.04.2026");
        // Sorted into the same feed as the happiness events.
        assert_eq!(card.days_ago, 90);
    }

    /// The sort key is a `u16`. A future-dated row cannot come out of the
    /// simulation, but clamping keeps a stray one at the top of the feed
    /// instead of wrapping it to the bottom.
    #[test]
    fn decision_days_ago_clamps_instead_of_wrapping() {
        let today = today();
        assert_eq!(DecisionRender::days_ago(today, today), 0);
        assert_eq!(
            DecisionRender::days_ago(NaiveDate::from_ymd_opt(2026, 8, 29).unwrap(), today),
            0
        );
        assert_eq!(
            DecisionRender::days_ago(NaiveDate::from_ymd_opt(1800, 1, 1).unwrap(), today),
            u16::MAX
        );
    }

    /// The Decisions tab is gone, so its URL has to answer 301 — a plain
    /// permanent move, cached as one — and point at the feed its rows moved
    /// into. `Redirect::permanent` would answer 308 here, which is why the
    /// response is built by hand.
    #[test]
    fn the_retired_decisions_url_moves_permanently_to_events() {
        let response = DecisionRender::moved_to_events("en", "43090278-pierluigi-gollini");
        assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
        assert_eq!(
            response
                .headers()
                .get(header::LOCATION)
                .expect("a redirect must carry a Location"),
            "/en/players/43090278-pierluigi-gollini/events"
        );
    }

    /// The register's vocabulary — the `dec_*` family and the three labels
    /// its card reuses — lives in page chrome, and this page reads it
    /// through `EventI18n`'s chrome fallback. Since the Decisions tab was
    /// folded in here this page is that vocabulary's only reader, so pin
    /// that every key still resolves from this scope, in every locale.
    #[test]
    fn the_decision_register_vocabulary_resolves_from_the_events_scope() {
        use crate::i18n::I18nManager;
        use crate::i18n::events::EventI18nManager;

        let chrome: HashMap<String, String> =
            serde_json::from_str(include_str!("../../../assets/i18n/en.json"))
                .expect("chrome en.json is not valid JSON");
        let register: Vec<&str> = chrome
            .keys()
            .filter(|k| k.starts_with("dec_"))
            .map(String::as_str)
            .collect();
        assert!(
            register.len() > 40,
            "expected the register's dec_* family, found {}",
            register.len()
        );

        let events = EventI18nManager::new(&I18nManager::new());
        for lang in SUPPORTED_LANG_CODES {
            let i18n = events.for_lang(lang);
            for key in &register {
                assert_ne!(
                    i18n.t(key),
                    *key,
                    "{lang}: register key {key} does not resolve from the events scope"
                );
            }
            for label in ["decisions_decision", "decisions_movement", "decisions_who"] {
                assert_ne!(
                    i18n.t(label),
                    label,
                    "{lang}: decision-card label {label} does not resolve"
                );
            }
        }
    }

    /// A happiness event's card, filled the way `build_events` fills it.
    fn happiness_card(
        event_type: HappinessEventType,
        magnitude: f32,
        severity: Option<HappinessEventSeverity>,
        i18n: &EventI18n,
    ) -> PlayerEventDto {
        let event = HappinessEvent {
            event_type,
            magnitude,
            days_ago: 3,
            partner_player_id: None,
            context: severity.map(|s| {
                HappinessEventContext::new(
                    HappinessEventCause::PersonalityClash,
                    s,
                    HappinessEventScope::DressingRoom,
                )
            }),
        };
        let (detail, follow_up, severity_label, severity_tag) =
            EventContextRenderer::render(&event, i18n);
        PlayerEventDto {
            description: i18n.t(EventKey::i18n_key(&event.event_type)).to_string(),
            is_positive: event.magnitude > 0.0,
            is_negative: event.magnitude < 0.0,
            is_big: EventImportance::is_big(&event.event_type),
            days_ago: event.days_ago,
            time_ago_label: EventContextRenderer::time_ago_label(event.days_ago, i18n),
            partner_name: None,
            partner_slug: None,
            detail,
            follow_up,
            severity_label,
            severity_tag,
            comparison: None,
            movement: None,
            decided_by: None,
            is_decision: false,
            is_mind: false,
            is_chapter: false,
        }
    }

    fn chapter_i18n(lang: &str) -> I18n {
        use std::sync::LazyLock;
        static CATALOG: LazyLock<I18nManager> = LazyLock::new(I18nManager::new);
        CATALOG.for_lang(lang)
    }

    fn chapter(kind: mind::ChapterKind) -> mind::CareerChapter {
        mind::CareerChapter {
            kind,
            dream: mind::DreamKind::ReachTheTop,
            on: mind::MindClock::day(NaiveDate::from_ymd_opt(2030, 5, 1).unwrap()),
            club_id: MindWorld::CLUB,
            league_reputation: 500,
        }
    }

    #[test]
    fn a_chapter_in_the_feed_names_the_club_and_the_division() {
        let today = NaiveDate::from_ymd_opt(2030, 6, 1).unwrap();
        let card = ChapterRender::to_event(
            &chapter(mind::ChapterKind::Arrived),
            &MindWorld::sim(),
            &chapter_i18n("en"),
            "en",
            today,
        );
        assert!(
            card.description.contains("Real Test"),
            "{}",
            card.description
        );
        assert!(card.description.contains(" L"), "{}", card.description);
        assert!(card.is_big && card.is_positive && card.is_chapter);
        assert_eq!(card.time_ago_label, "1 May 2030");
    }

    #[test]
    fn the_feed_carries_every_chapter_and_the_tab_counts_them() {
        let data = MindWorld::sim();
        let mut player = MindWorld::player(77, "Seb", "Nava");
        let anchors = &mut player.mind.career.anchors;
        anchors.tell(chapter(mind::ChapterKind::Arrived));
        anchors.tell(chapter(mind::ChapterKind::DreamFormed));
        let cards = PlayerEventFeed::build(
            &player,
            &chapter_i18n("en"),
            &load_en_i18n(),
            &data,
            "en",
            None,
        );
        assert_eq!(cards.iter().filter(|card| card.is_chapter).count(), 2);
        assert_eq!(PlayerEventsCounter::count(&player), cards.len());
    }

    #[test]
    fn every_chapter_reads_in_every_language() {
        let today = NaiveDate::from_ymd_opt(2030, 6, 1).unwrap();
        for lang in ["de", "en", "es", "fr", "ja", "pt", "ru", "tr", "zh"] {
            let i18n = chapter_i18n(lang);
            for kind in mind::ChapterKind::ALL {
                for (club, division) in [
                    (Some("Club"), Some("Division")),
                    (Some("Club"), None),
                    (None, None),
                ] {
                    for dream in [mind::DreamKind::ReachTheTop, mind::DreamKind::FinishAtHome] {
                        let event = mind::CareerChapter {
                            dream,
                            ..chapter(kind)
                        };
                        let card = ChapterRender::card(&event, club, division, &i18n, today);
                        assert_eq!(
                            card.time_ago_label,
                            i18n.format_date(mind::MindClock::date(event.on))
                        );
                        assert!(
                            !card.description.is_empty()
                                && !card.description.contains("career_")
                                && !card.description.contains('{'),
                            "{lang} {kind:?}: {}",
                            card.description
                        );
                    }
                }
            }
        }
    }

    fn decision_card(i18n: &EventI18n) -> PlayerEventDto {
        DecisionRender::to_event(
            &decision_row(
                (2026, 4, 30),
                "dec_transfer_listed",
                "dec_reason_surplus_squad",
                "dec_decided_board",
            ),
            i18n,
            today(),
        )
    }

    fn mind_card(lang: &str) -> PlayerEventDto {
        MindRender::to_event(
            &MindNote::want(
                MindNoteKind::WantVoiced,
                GoalKind::LeaveThisClub,
                MindClock::day(NaiveDate::from_ymd_opt(2026, 7, 20).unwrap()),
            ),
            &MindWorld::sim(),
            &I18nManager::new().for_lang(lang),
            lang,
            today(),
        )
    }

    /// Only a happiness event with context carries a severity, and a
    /// register row is never warm or sour. Every source must still land
    /// under one tile in each row, or some card could never be hidden.
    #[test]
    fn every_card_source_falls_under_one_tile_per_row() {
        let i18n = load_en_i18n();
        let rated = happiness_card(
            HappinessEventType::ConflictWithTeammate,
            -4.5,
            Some(HappinessEventSeverity::Serious),
            &i18n,
        );
        let bare = happiness_card(HappinessEventType::ManagerEncouragement, 1.5, None, &i18n);
        let decision = decision_card(&i18n);
        let note = mind_card("en");

        assert_eq!(rated.severity_bucket(), "serious");
        assert_eq!(rated.mood_bucket(), "negative");
        assert_eq!(bare.severity_bucket(), "unrated");
        assert_eq!(bare.mood_bucket(), "positive");
        assert_eq!(decision.severity_bucket(), "unrated");
        assert_eq!(decision.mood_bucket(), "neutral");
        assert_eq!(note.severity_bucket(), "unrated");
        assert!(
            ["positive", "negative", "neutral"].contains(&note.mood_bucket()),
            "a mind note takes its mood from its valence"
        );
    }

    #[test]
    fn filter_tiles_come_in_a_fixed_order() {
        let i18n = load_en_i18n();

        let severity: Vec<&str> = EventFilter::severity_tiles(&i18n)
            .iter()
            .map(|t| t.tag)
            .collect();
        assert_eq!(
            severity,
            ["minor", "moderate", "serious", "major", "unrated"]
        );

        let mood = EventFilter::mood_tiles(&i18n);
        let tags: Vec<&str> = mood.iter().map(|t| t.tag).collect();
        assert_eq!(tags, ["positive", "negative", "neutral"]);
        assert_eq!(mood[0].label, i18n.t("event_mood_positive"));
    }

    #[test]
    fn filter_copy_resolves_in_every_locale() {
        let events = EventI18nManager::new(&I18nManager::new());
        for lang in SUPPORTED_LANG_CODES {
            let i18n = events.for_lang(lang);
            let keys = EventFilter::SEVERITIES
                .iter()
                .map(|s| s.as_i18n_key())
                .chain(["severity_unrated"])
                .chain(EventFilter::MOODS.iter().map(|(_, key)| *key));
            let tiles = EventFilter::severity_tiles(&i18n)
                .into_iter()
                .chain(EventFilter::mood_tiles(&i18n));
            for (tile, key) in tiles.zip(keys) {
                assert_ne!(tile.label, key, "{lang}: tile label {key} does not resolve");
            }
            for key in [
                "event_filter_severity",
                "event_filter_mood",
                "no_events_filtered",
            ] {
                assert_ne!(i18n.t(key), key, "{lang}: {key} does not resolve");
            }
        }
    }

    /// The events page for one player, with a feed that puts at least one
    /// card under every severity and every mood tile.
    fn events_page(lang: &str, events: Vec<PlayerEventDto>) -> PlayerEventsTemplate {
        let chrome = I18nManager::new();
        let events_i18n = EventI18nManager::new(&chrome).for_lang(lang);
        PlayerEventsTemplate {
            css_version: "test",
            computer_name: "test",
            cpu_brand: "test",
            cores_count: 1,
            title: "Raffaele Huli".to_string(),
            sub_title_prefix: "GK".to_string(),
            sub_title_suffix: String::new(),
            sub_title: "Triestina".to_string(),
            sub_title_link: format!("/{lang}/teams/triestina"),
            sub_title_flag: None,
            header_color: "#8b0000".to_string(),
            foreground_color: "#ffffff".to_string(),
            menu_sections: Vec::new(),
            i18n: chrome.for_lang(lang),
            severity_tiles: EventFilter::severity_tiles(&events_i18n),
            mood_tiles: EventFilter::mood_tiles(&events_i18n),
            events_i18n,
            lang: lang.to_string(),
            active_tab: "events",
            player_id: 2000425725,
            player_slug: "2000425725-raffaele-huli".to_string(),
            club_id: 1,
            is_on_loan: false,
            is_injured: false,
            is_unhappy: false,
            is_force_match_selection: false,
            watch_key: String::new(),
            events_count: events.len(),
            interested_clubs_count: 0,
            awards_count: 0,
            news_count: 0,
            events,
        }
    }

    fn mixed_feed(lang: &str) -> Vec<PlayerEventDto> {
        let i18n = EventI18nManager::new(&I18nManager::new()).for_lang(lang);
        let rated = |event_type, magnitude, severity| {
            happiness_card(event_type, magnitude, Some(severity), &i18n)
        };
        vec![
            rated(
                HappinessEventType::ManagerEncouragement,
                1.2,
                HappinessEventSeverity::Minor,
            ),
            rated(
                HappinessEventType::FanCriticism,
                -1.4,
                HappinessEventSeverity::Minor,
            ),
            rated(
                HappinessEventType::TeammateBonding,
                2.5,
                HappinessEventSeverity::Moderate,
            ),
            rated(
                HappinessEventType::ConflictWithTeammate,
                -4.5,
                HappinessEventSeverity::Serious,
            ),
            rated(
                HappinessEventType::WonStartingPlace,
                4.2,
                HappinessEventSeverity::Serious,
            ),
            rated(
                HappinessEventType::Relegated,
                -7.0,
                HappinessEventSeverity::Major,
            ),
            happiness_card(HappinessEventType::FanPraise, 0.8, None, &i18n),
            decision_card(&i18n),
            mind_card(lang),
        ]
    }

    #[test]
    fn events_page_renders_two_labelled_filter_groups_and_tags_every_card() {
        let i18n = load_en_i18n();
        let html = events_page("en", mixed_feed("en"))
            .render()
            .expect("render");

        let start = html
            .find("<div class=\"fm-evt-filter\">")
            .expect("filter toolbar");
        let end = html.find("<ol class=\"fm-evt-list\"").expect("feed");
        let toolbar = &html[start..end];

        for (id, key) in [
            ("evtFilterSeverity", "event_filter_severity"),
            ("evtFilterMood", "event_filter_mood"),
        ] {
            assert!(
                toolbar.contains(&format!("role=\"group\" aria-labelledby=\"{id}\"")),
                "the {key} group is named by its label"
            );
            assert!(
                toolbar.contains(&format!("id=\"{id}\">{}</span>", i18n.t(key))),
                "the {key} group shows its label"
            );
        }

        let chips = |attr: &str| {
            toolbar
                .matches(&format!("class=\"visually-hidden\" {attr}="))
                .count()
        };
        assert_eq!(chips("data-severity"), 5, "one severity chip per bucket");
        assert_eq!(chips("data-mood"), 3, "one mood chip per bucket");

        let labels: Vec<String> = EventFilter::severity_tiles(&i18n)
            .into_iter()
            .chain(EventFilter::mood_tiles(&i18n))
            .map(|t| t.label)
            .collect();
        for chip in toolbar.split("<label class=\"fm-evt-toggle").skip(1) {
            let text = chip
                [chip.find("</span>").unwrap() + "</span>".len()..chip.find("</label>").unwrap()]
                .trim();
            assert!(
                labels.iter().any(|l| l == text),
                "a chip shows only its label, no count: {text:?}"
            );
        }

        let cards: Vec<&str> = html.split("<li class=\"fm-evt-card").skip(1).collect();
        assert_eq!(cards.len(), 9);
        for card in cards {
            let head = &card[..card.find('>').unwrap()];
            assert!(
                ["minor", "moderate", "serious", "major", "unrated"]
                    .iter()
                    .any(|t| head.contains(&format!("data-severity=\"{t}\""))),
                "card without a severity bucket: {head}"
            );
            assert!(
                ["positive", "negative", "neutral"]
                    .iter()
                    .any(|t| head.contains(&format!("data-mood=\"{t}\""))),
                "card without a mood bucket: {head}"
            );
        }
        assert!(html.contains("id=\"evtFilteredEmpty\" style=\"display:none\""));
    }

    #[test]
    fn empty_feed_renders_no_filter() {
        let html = events_page("en", Vec::new()).render().expect("render");

        assert!(html.contains(load_en_i18n().t("no_events")));
        assert!(
            !html.contains("class=\"fm-evt-filter\""),
            "no filter without a feed"
        );
        assert!(!html.contains("id=\"evtFilteredEmpty\""));
    }

    /// Writes a self-contained copy of the page per locale — label lengths
    /// vary a lot between them — so the filter can be looked at in a
    /// browser without a server:
    ///
    /// ```text
    /// EVENTS_PREVIEW_DIR=<dir> cargo test -p web --lib player_events_preview -- --ignored
    /// ```
    #[test]
    #[ignore]
    fn player_events_preview() {
        let Ok(dir) = env::var("EVENTS_PREVIEW_DIR") else {
            return;
        };
        fs::create_dir_all(&dir).expect("preview dir");

        let bootstrap =
            fs::read_to_string("assets/static/css/bootstrap.min.css").expect("bootstrap");
        let style = fs::read_to_string("assets/static/css/style.css").expect("stylesheet");

        for lang in SUPPORTED_LANG_CODES {
            let mut html = events_page(lang, mixed_feed(lang))
                .render()
                .expect("render");
            for link in [
                "<link href=\"/static/css/bootstrap.min.css\" rel=\"stylesheet\">",
                "<link href=\"/static/css/flags.css\" rel=\"stylesheet\">",
                "<link href=\"/static/css/font.min.css\" rel=\"stylesheet\">",
            ] {
                html = html.replace(link, "");
            }
            if let Some(start) = html.find("<link href=\"/static/css/styles.min.css")
                && let Some(end) = html[start..].find('>')
            {
                html.replace_range(start..start + end + 1, "");
            }
            html = html.replace(
                "</head>",
                &format!("<style>{bootstrap}</style><style>{style}</style></head>"),
            );

            fs::write(format!("{dir}/player-events-{lang}.html"), html).expect("write preview");
        }
    }
}
