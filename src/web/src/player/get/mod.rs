pub mod routes;
#[cfg(test)]
pub(crate) mod tests;

use crate::player::competition::PlayerCompetitionLabel;
use crate::player::{PlayerPageChrome, PlayerPageColors};
use crate::shared::potential_stars::{PotentialStarsView, StarRating};
use crate::shared::slug::{PlayerPage, PlayerSlug};
use crate::views::{ContractTeam, MenuSection, SubTitleFlag};
use crate::{ApiError, ApiResult, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use core::club::player::development::SkillKey;
use core::utils::FormattingUtils;
// Aliased: this module defines its own `PlayerStatistics` DTO, and the
// two would otherwise collide.
use core::PlayerStatistics as SeasonStatistics;
use core::{
    DomesticCupOverride, InternationalStatistics, LiveCupSlice, Person, Player, PlayerClubContract,
    PlayerLiveStatsInput, PlayerPositionType, PlayerStatCompetitionKind,
    PlayerStatisticsProjection, PlayerStatusType, SimulatorData, Team,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct PlayerGetRequest {
    pub lang: String,
    pub player_slug: String,
}

#[derive(Deserialize, Default)]
pub struct PlayerGetQuery {
    #[serde(default)]
    pub debug: Option<String>,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "player/get/index.html")]
pub struct PlayerGetTemplate {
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
    pub lang: String,
    pub active_tab: &'static str,
    pub player_id: u32,
    pub player_slug: String,
    pub club_id: u32,
    pub player: PlayerViewModel,
    pub is_goalkeeper: bool,
    pub is_on_loan: bool,
    pub is_injured: bool,
    pub is_unhappy: bool,
    pub is_force_match_selection: bool,
    pub watch_key: String,
    pub events_count: usize,
    pub interested_clubs_count: usize,
    pub awards_count: u32,
    pub news_count: usize,
    pub debug: Option<PlayerDebugDto>,
}

pub struct PlayerDebugDto {
    pub current_reputation: i16,
    pub home_reputation: i16,
    pub world_reputation: i16,
    pub condition_raw: i16,
    pub condition_pct: u32,
    pub fitness_raw: i16,
    pub jadedness_raw: i16,
    pub natural_fitness: f32,
    pub match_readiness_skill: f32,
    pub days_since_last_match: u16,
    pub sharpness_derived: f32,
    pub is_injured: bool,
    pub injury_days_remaining: u16,
    pub recovery_days_remaining: u16,
    pub is_in_recovery: bool,
    pub injury_proneness: u8,
    pub injury_count: u8,
    pub form_rating: f32,
    pub form_bonus_derived: f32,
    pub minutes_last_7: f32,
    pub minutes_last_30: f32,
    pub matches_last_14: u8,
    pub is_fatigued: bool,
    pub is_overloaded: bool,
    pub played: u16,
    pub played_subs: u16,
    pub average_rating: f32,
    pub squad_status: String,
    pub last_transfer_date: String,
    pub training_performance: f32,
    pub sessions_completed: u16,
    pub work_rate: f32,
    pub determination: f32,
    pub teamwork: f32,
    pub position_primary: String,
    pub position_primary_level: u8,
    pub statuses: String,
}

pub struct PlayerViewModel {
    pub id: u32,
    pub contract: Option<PlayerContractDto>,
    pub age: u8,
    pub contract_team: Option<ContractTeam>,
    pub team_name: String,
    pub country_slug: String,
    pub country_code: String,
    pub country_name: String,
    pub skills: PlayerSkillsDto,
    pub conditions: u8,
    pub current_ability: StarRating,
    pub potential_ability: StarRating,
    pub value: String,
    pub preferred_foot: String,
    pub player_attributes: PlayerAttributesDto,
    /// The Statistics panel's rows, already in display order:
    /// League → domestic cup(s) → continental cup(s) → Friendly.
    pub statistics_rows: Vec<CompetitionStatisticsRow>,
    #[allow(dead_code)]
    pub status: PlayerStatusDto,
    pub position_map: PositionMapDto,
    pub loan_status: Option<PlayerLoanDto>,
    pub injury_days: Option<u16>,
    pub generated: bool,
}

pub struct PlayerLoanDto {
    pub is_loan_in: bool,
    pub club_name: String,
    pub club_slug: String,
}

pub struct PositionMapDto {
    pub gk: bool,
    pub sw: bool,
    pub dl: bool,
    pub dcl: bool,
    pub dc: bool,
    pub dcr: bool,
    pub dr: bool,
    pub dm: bool,
    pub wl: bool,
    pub wr: bool,
    pub ml: bool,
    pub mcl: bool,
    pub mc: bool,
    pub mcr: bool,
    pub mr: bool,
    pub aml: bool,
    pub amc: bool,
    pub amr: bool,
    pub fl: bool,
    pub fc: bool,
    pub fr: bool,
    pub st: bool,
    pub primary: String,
}

pub struct PlayerStatistics {
    pub played: u16,
    pub played_subs: u16,
    pub goals: u16,
    pub assists: u16,
    pub penalties: u16,
    pub player_of_the_match: u8,
    pub yellow_cards: u8,
    pub red_cards: u8,
    pub shots_on_target: f32,
    pub tackling: f32,
    pub passes: u8,
    pub average_rating: String,
    pub conceded: u16,
    pub clean_sheets: u16,
}

/// One competition's localized label and current-season statistics.
pub struct CompetitionStatisticsRow {
    pub competition_name: String,
    pub stats: PlayerStatistics,
}

pub struct PlayerContractDto {
    pub salary: String,
    pub expiration: String,
    pub squad_status: String,
}

/// Only the whole rating and direction cross the template boundary.
pub struct SkillRating {
    pub value: u8,
    pub direction: i8,
}

impl SkillRating {
    fn new(raw: f32, start: Option<f32>) -> Self {
        let value = raw.floor() as u8;
        let mut direction = 0;
        if let Some(old) = start.filter(|v| *v > 0. && raw > 0.) {
            // At a decimal boundary the stored pair can differ from 0.10
            // by up to one unit of precision on the 1–20 scale.
            let tolerance = f32::EPSILON * raw.max(old);
            if value != old.floor() as u8 || (raw - old).abs() + tolerance >= 0.10 {
                direction = if raw > old { 1 } else { -1 };
            }
        }
        Self { value, direction }
    }
}

pub struct PlayerSkillsDto {
    pub explanation: Option<String>,
    pub technical: TechnicalDto,
    pub mental: MentalDto,
    pub physical: PhysicalDto,
    pub goalkeeping: GoalkeepingDto,
    pub is_goalkeeper: bool,
}

pub struct TechnicalDto {
    pub corners: SkillRating,
    pub crossing: SkillRating,
    pub dribbling: SkillRating,
    pub finishing: SkillRating,
    pub first_touch: SkillRating,
    pub free_kick_taking: SkillRating,
    pub heading: SkillRating,
    pub long_shots: SkillRating,
    pub long_throws: SkillRating,
    pub marking: SkillRating,
    pub passing: SkillRating,
    pub penalty_taking: SkillRating,
    pub tackling: SkillRating,
    pub technique: SkillRating,
}

pub struct MentalDto {
    pub aggression: SkillRating,
    pub anticipation: SkillRating,
    pub bravery: SkillRating,
    pub composure: SkillRating,
    pub concentration: SkillRating,
    pub decisions: SkillRating,
    pub determination: SkillRating,
    pub flair: SkillRating,
    pub leadership: SkillRating,
    pub off_the_ball: SkillRating,
    pub positioning: SkillRating,
    pub teamwork: SkillRating,
    pub vision: SkillRating,
    pub work_rate: SkillRating,
}

pub struct PhysicalDto {
    pub acceleration: SkillRating,
    pub agility: SkillRating,
    pub jumping_reach: SkillRating,
    pub natural_fitness: SkillRating,
    pub pace: SkillRating,
    pub stamina: SkillRating,
    pub strength: SkillRating,
}

pub struct GoalkeepingDto {
    pub aerial_reach: SkillRating,
    pub command_of_area: SkillRating,
    pub communication: SkillRating,
    pub eccentricity: SkillRating,
    pub first_touch: SkillRating,
    pub handling: SkillRating,
    pub kicking: SkillRating,
    pub one_on_ones: SkillRating,
    pub passing: SkillRating,
    pub punching: SkillRating,
    pub reflexes: SkillRating,
    pub rushing_out: SkillRating,
    pub throwing: SkillRating,
}

pub struct PlayerAttributesDto {
    pub international_apps: u16,
    pub international_goals: u16,
    pub under_21_international_apps: u16,
    pub under_21_international_goals: u16,
}

#[allow(dead_code)]
pub struct PlayerStatusDto {
    pub statuses: Vec<PlayerStatusType>,
}

impl PlayerStatusDto {
    pub fn new(statuses: Vec<PlayerStatusType>) -> Self {
        PlayerStatusDto { statuses }
    }

    #[allow(dead_code)]
    pub fn is_wanted(&self) -> bool {
        self.statuses.contains(&PlayerStatusType::Wnt)
    }
}

pub struct PlayerGetPage;

impl PlayerGetPage {
    pub async fn action(
        State(state): State<GameAppData>,
        Path(route_params): Path<PlayerGetRequest>,
        Query(query): Query<PlayerGetQuery>,
    ) -> ApiResult<Response> {
        let i18n = state.i18n.for_lang(&route_params.lang);
        let world = state.world.snapshot();
        let debug_enabled = query.debug.is_some();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        let (player, team_opt, canonical) = match PlayerSlug::resolve_page(
            simulator_data,
            &route_params.player_slug,
            &route_params.lang,
            "",
        )? {
            PlayerPage::Found {
                player,
                team,
                canonical_slug,
            } => (player, team, canonical_slug),
            PlayerPage::Redirect(r) => return Ok(r),
        };

        let now = simulator_data.date.date();
        // Active player branch (team is Some) uses the full country+neighbors flow;
        // retired players (team is None) follow the compact flow below.
        let template = match team_opt {
            Some(team) => {
                let player_vm =
                    PlayerViewModel::for_active(simulator_data, &i18n, player, team, now);
                let is_goalkeeper = player.position().is_goalkeeper();
                let debug = debug_enabled.then(|| PlayerDebugDto::build(player));
                let chrome = PlayerPageChrome::build(
                    simulator_data,
                    i18n,
                    player,
                    Some(team),
                    &route_params.lang,
                    &canonical,
                    "overview",
                    PlayerPageColors::Empty,
                )?;
                Self::active_template(player_vm, is_goalkeeper, debug, chrome)
            }
            None => {
                let player_vm = PlayerViewModel::for_retired(simulator_data, &i18n, player, now);
                let is_goalkeeper = player.position().is_goalkeeper();
                let debug = debug_enabled.then(|| PlayerDebugDto::build(player));
                let chrome = PlayerPageChrome::build(
                    simulator_data,
                    i18n,
                    player,
                    None,
                    &route_params.lang,
                    &canonical,
                    "overview",
                    PlayerPageColors::Grey,
                )?
                .without_club_activity();
                Self::retired_template(player_vm, is_goalkeeper, debug, chrome)
            }
        };

        Ok(template.into_response())
    }

    fn active_template(
        player: PlayerViewModel,
        is_goalkeeper: bool,
        debug: Option<PlayerDebugDto>,
        chrome: PlayerPageChrome,
    ) -> PlayerGetTemplate {
        PlayerGetTemplate {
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
            lang: chrome.lang,
            active_tab: chrome.active_tab,
            player_id: chrome.player_id,
            player_slug: chrome.player_slug,
            club_id: chrome.club_id,
            player,
            is_goalkeeper,
            is_on_loan: chrome.is_on_loan,
            is_injured: chrome.is_injured,
            is_unhappy: chrome.is_unhappy,
            is_force_match_selection: chrome.is_force_match_selection,
            watch_key: chrome.watch_key,
            events_count: chrome.events_count,
            interested_clubs_count: chrome.interested_clubs_count,
            awards_count: chrome.awards_count,
            news_count: chrome.news_count,
            debug,
        }
    }

    fn retired_template(
        player: PlayerViewModel,
        is_goalkeeper: bool,
        debug: Option<PlayerDebugDto>,
        chrome: PlayerPageChrome,
    ) -> PlayerGetTemplate {
        PlayerGetTemplate {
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
            lang: chrome.lang,
            active_tab: chrome.active_tab,
            player_id: chrome.player_id,
            player_slug: chrome.player_slug,
            club_id: chrome.club_id,
            player,
            is_goalkeeper,
            is_on_loan: chrome.is_on_loan,
            is_injured: chrome.is_injured,
            is_unhappy: chrome.is_unhappy,
            is_force_match_selection: chrome.is_force_match_selection,
            watch_key: chrome.watch_key,
            events_count: chrome.events_count,
            interested_clubs_count: chrome.interested_clubs_count,
            awards_count: chrome.awards_count,
            news_count: chrome.news_count,
            debug,
        }
    }
}

impl PlayerDebugDto {
    fn build(player: &Player) -> PlayerDebugDto {
        let attrs = &player.player_attributes;
        let load = &player.load;

        let days_since = attrs.days_since_last_match as f32;
        let sharpness = if days_since <= 3.0 {
            1.0
        } else if days_since <= 7.0 {
            0.95
        } else if days_since <= 14.0 {
            0.85
        } else if days_since <= 28.0 {
            0.70
        } else {
            0.55
        };

        let apps = player.statistics.played + player.statistics.played_subs;
        let form_bonus = if load.form_rating > 0.0 {
            (load.form_rating - 6.5).clamp(-1.5, 1.5)
        } else if apps > 3 {
            // Pre-form-EMA fallback: use the sample-size-regressed season
            // average so a 9-app 8.2 prospect doesn't show a +1.5 form
            // bonus when the engine has no rolling form reading yet.
            let pos = player.position().position_group();
            (player.statistics.average_rating_realistic(pos) - 6.5).clamp(-1.5, 1.5)
        } else {
            0.0
        };

        let squad_status = player
            .contract
            .as_ref()
            .map(|c| format!("{:?}", c.squad_status))
            .unwrap_or_else(|| "None".to_string());

        let last_transfer_date = player
            .last_transfer_date()
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| "-".to_string());

        let primary = player.position();
        let primary_level = player
            .positions
            .positions
            .iter()
            .find(|p| p.position == primary)
            .map(|p| p.level)
            .unwrap_or(0);

        let statuses = player
            .statuses
            .get()
            .iter()
            .map(|s| format!("{:?}", s))
            .collect::<Vec<_>>()
            .join(",");

        PlayerDebugDto {
            current_reputation: attrs.current_reputation,
            home_reputation: attrs.home_reputation,
            world_reputation: attrs.world_reputation,
            condition_raw: attrs.condition,
            condition_pct: attrs.condition_percentage(),
            fitness_raw: attrs.fitness,
            jadedness_raw: attrs.jadedness,
            natural_fitness: player.skills.physical.natural_fitness,
            match_readiness_skill: player.skills.physical.match_readiness,
            days_since_last_match: attrs.days_since_last_match,
            sharpness_derived: sharpness,
            is_injured: attrs.is_injured,
            injury_days_remaining: attrs.injury_days_remaining,
            recovery_days_remaining: attrs.recovery_days_remaining,
            is_in_recovery: attrs.is_in_recovery(),
            injury_proneness: attrs.injury_proneness,
            injury_count: attrs.injury_count,
            form_rating: load.form_rating,
            form_bonus_derived: form_bonus,
            minutes_last_7: load.minutes_last_7,
            minutes_last_30: load.minutes_last_30,
            matches_last_14: load.matches_last_14(),
            is_fatigued: load.is_fatigued(),
            is_overloaded: load.is_overloaded(),
            played: player.statistics.played,
            played_subs: player.statistics.played_subs,
            average_rating: player.statistics.average_rating,
            squad_status,
            last_transfer_date,
            training_performance: player.training.training_performance,
            sessions_completed: player.training.sessions_completed,
            work_rate: player.skills.mental.work_rate,
            determination: player.skills.mental.determination,
            teamwork: player.skills.mental.teamwork,
            position_primary: primary.get_short_name().to_string(),
            position_primary_level: primary_level,
            statuses,
        }
    }
}

impl PlayerAttributesDto {
    fn build(player: &Player) -> PlayerAttributesDto {
        PlayerAttributesDto {
            international_apps: player.player_attributes.international_apps,
            international_goals: player.player_attributes.international_goals,
            under_21_international_apps: player.player_attributes.under_21_international_apps,
            under_21_international_goals: player.player_attributes.under_21_international_goals,
        }
    }
}

impl PlayerSkillsDto {
    fn build(player: &Player, now: NaiveDate, i18n: &I18n) -> PlayerSkillsDto {
        let comparison = player.development_comparison(now);
        let rating = |key: SkillKey, raw| {
            SkillRating::new(raw, comparison.map(|(_, values)| values[key.idx()]))
        };
        PlayerSkillsDto {
            explanation: comparison.map(|(since, _)| {
                i18n.t("skill_movement_since")
                    .replace("{date}", &i18n.format_date(since))
            }),
            technical: TechnicalDto {
                corners: rating(SkillKey::Corners, player.skills.technical.corners),
                crossing: rating(SkillKey::Crossing, player.skills.technical.crossing),
                dribbling: rating(SkillKey::Dribbling, player.skills.technical.dribbling),
                finishing: rating(SkillKey::Finishing, player.skills.technical.finishing),
                first_touch: rating(SkillKey::FirstTouch, player.skills.technical.first_touch),
                free_kick_taking: rating(SkillKey::FreeKicks, player.skills.technical.free_kicks),
                heading: rating(SkillKey::Heading, player.skills.technical.heading),
                long_shots: rating(SkillKey::LongShots, player.skills.technical.long_shots),
                long_throws: rating(SkillKey::LongThrows, player.skills.technical.long_throws),
                marking: rating(SkillKey::Marking, player.skills.technical.marking),
                passing: rating(SkillKey::Passing, player.skills.technical.passing),
                penalty_taking: rating(
                    SkillKey::PenaltyTaking,
                    player.skills.technical.penalty_taking,
                ),
                tackling: rating(SkillKey::Tackling, player.skills.technical.tackling),
                technique: rating(SkillKey::Technique, player.skills.technical.technique),
            },
            mental: MentalDto {
                aggression: rating(SkillKey::Aggression, player.skills.mental.aggression),
                anticipation: rating(SkillKey::Anticipation, player.skills.mental.anticipation),
                bravery: rating(SkillKey::Bravery, player.skills.mental.bravery),
                composure: rating(SkillKey::Composure, player.skills.mental.composure),
                concentration: rating(SkillKey::Concentration, player.skills.mental.concentration),
                decisions: rating(SkillKey::Decisions, player.skills.mental.decisions),
                determination: rating(SkillKey::Determination, player.skills.mental.determination),
                flair: rating(SkillKey::Flair, player.skills.mental.flair),
                leadership: rating(SkillKey::Leadership, player.skills.mental.leadership),
                off_the_ball: rating(SkillKey::OffTheBall, player.skills.mental.off_the_ball),
                positioning: rating(SkillKey::Positioning, player.skills.mental.positioning),
                teamwork: rating(SkillKey::Teamwork, player.skills.mental.teamwork),
                vision: rating(SkillKey::Vision, player.skills.mental.vision),
                work_rate: rating(SkillKey::WorkRate, player.skills.mental.work_rate),
            },
            physical: PhysicalDto {
                acceleration: rating(SkillKey::Acceleration, player.skills.physical.acceleration),
                agility: rating(SkillKey::Agility, player.skills.physical.agility),
                jumping_reach: rating(SkillKey::Jumping, player.skills.physical.jumping),
                natural_fitness: rating(
                    SkillKey::NaturalFitness,
                    player.skills.physical.natural_fitness,
                ),
                pace: rating(SkillKey::Pace, player.skills.physical.pace),
                stamina: rating(SkillKey::Stamina, player.skills.physical.stamina),
                strength: rating(SkillKey::Strength, player.skills.physical.strength),
            },
            goalkeeping: GoalkeepingDto {
                aerial_reach: rating(
                    SkillKey::GkAerialReach,
                    player.skills.goalkeeping.aerial_reach,
                ),
                command_of_area: rating(
                    SkillKey::GkCommandOfArea,
                    player.skills.goalkeeping.command_of_area,
                ),
                communication: rating(
                    SkillKey::GkCommunication,
                    player.skills.goalkeeping.communication,
                ),
                eccentricity: rating(
                    SkillKey::GkEccentricity,
                    player.skills.goalkeeping.eccentricity,
                ),
                first_touch: rating(
                    SkillKey::GkFirstTouch,
                    player.skills.goalkeeping.first_touch,
                ),
                handling: rating(SkillKey::GkHandling, player.skills.goalkeeping.handling),
                kicking: rating(SkillKey::GkKicking, player.skills.goalkeeping.kicking),
                one_on_ones: rating(SkillKey::GkOneOnOnes, player.skills.goalkeeping.one_on_ones),
                passing: rating(SkillKey::GkPassing, player.skills.goalkeeping.passing),
                punching: rating(SkillKey::GkPunching, player.skills.goalkeeping.punching),
                reflexes: rating(SkillKey::GkReflexes, player.skills.goalkeeping.reflexes),
                rushing_out: rating(
                    SkillKey::GkRushingOut,
                    player.skills.goalkeeping.rushing_out,
                ),
                throwing: rating(SkillKey::GkThrowing, player.skills.goalkeeping.throwing),
            },
            is_goalkeeper: player.position().is_goalkeeper(),
        }
    }
}

/// Current-season competition rows for the player profile.
struct PlayerOverviewStatsBuilder<'a> {
    data: &'a SimulatorData,
    i18n: &'a I18n,
}

impl<'a> PlayerOverviewStatsBuilder<'a> {
    fn new(data: &'a SimulatorData, i18n: &'a I18n) -> Self {
        Self { data, i18n }
    }

    /// Youth and friendly competitions come first, followed by domestic
    /// and continental cups, senior leagues and finally international games.
    fn build(&self, player: &Player, team: Option<&Team>) -> Vec<CompetitionStatisticsRow> {
        let domestic_override = self.domestic_cup_override(player);
        let live_cups: Vec<LiveCupSlice<'_>> = player
            .cup_statistics_by_competition
            .iter()
            .map(|c| LiveCupSlice {
                competition_slug: c.competition_slug.as_str(),
                competition_name: String::new(),
                statistics: &c.statistics,
            })
            .collect();
        let live_input = PlayerLiveStatsInput {
            league: &player.statistics,
            friendly: &player.friendly_statistics,
            cups: &live_cups,
            friendly_source_slug: player.friendly_source_slug.as_deref().unwrap_or_default(),
        };
        let rows = PlayerStatisticsProjection::overview_for_player(
            player,
            team,
            self.data,
            &live_input,
            domestic_override.as_ref(),
        );
        let mut ordered = Vec::with_capacity(rows.len());
        let mut leagues = Vec::new();
        for row in rows {
            let item = CompetitionStatisticsRow {
                competition_name: PlayerCompetitionLabel::resolve(self.data, self.i18n, &row),
                stats: Self::to_dto(&row.statistics),
            };
            if row.competition_kind == PlayerStatCompetitionKind::League {
                leagues.push(item);
            } else {
                ordered.push(item);
            }
        }
        if leagues.is_empty() {
            ordered.push(CompetitionStatisticsRow {
                competition_name: self.i18n.t("league").to_string(),
                stats: Self::empty_dto(),
            });
        }
        ordered.extend(leagues);
        ordered.extend(self.international_rows(player));
        ordered
    }

    /// The player's national-team lines for the season in progress —
    /// one per (level, competition), merged across every side he turned
    /// out for in it. Senior above U21, then by competition, so a player
    /// called up at both levels reads in a stable order.
    ///
    /// **Season-scoped, exactly like the club rows above it.** These
    /// were career totals for one day and the reader saw a U21 line on
    /// a 26-year-old's current-season panel years after his last call-up
    /// (user: "I see U21 stats in player profile after few years of this
    /// games — it must be clear on new player season with other league
    /// statistics"). The panel answers one question — what has he done
    /// this campaign — and a row that never clears is not an answer to
    /// it. The career figure lives in the caps line at the top of the
    /// page, which is where a reader looks for a career figure.
    ///
    /// The cost is real and accepted: a national side plays in four
    /// windows a year, so a player whose last cap was in March shows no
    /// row here from August onwards while the caps line still reads 2.
    /// That is the same bargain the League row makes — this season, or
    /// nothing — and consistency across the panel beats a row that
    /// keeps a stale figure alive to stay agreeable.
    ///
    /// The boundary is `InternationalStatistics::season_of`, the stamp
    /// the write site uses, and never the projection's
    /// `current_season_year`: that one's frozen-league floor is a
    /// club-ledger correction for calendar-year leagues and would ask
    /// for a year no cap was ever stamped with.
    ///
    /// A competition with no appearances is skipped rather than shown at
    /// zero: unlike the League row, which tells the reader which
    /// competition the player is registered for, an empty international
    /// row says nothing a call-up hasn't already said.
    fn international_rows(&self, player: &Player) -> Vec<CompetitionStatisticsRow> {
        let season = InternationalStatistics::season_of(self.data.date.date());
        Self::international_slices(&player.international_statistics, season)
            .into_iter()
            .map(|(head, totals)| CompetitionStatisticsRow {
                competition_name: self.international_row_label(head),
                stats: Self::to_dto(&totals),
            })
            .collect()
    }

    /// The season filter and the grouping of [`international_rows`], split
    /// out from the label resolution so it can be tested without a world
    /// behind it: every slice stamped with `season`, merged into one entry
    /// per (level, competition), senior side first.
    ///
    /// Merging across `country_id` is deliberate. The slice key includes the
    /// country because a naturalised player can be capped by two of them, and
    /// two rows both reading "UEFA U21 Championship" would only puzzle the
    /// reader; the head slice keeps the first country, which is all the label
    /// fallback needs.
    fn international_slices(
        slices: &[InternationalStatistics],
        season: u16,
    ) -> Vec<(&InternationalStatistics, SeasonStatistics)> {
        let mut grouped: Vec<(&InternationalStatistics, SeasonStatistics)> = Vec::new();
        for slice in slices {
            if slice.season_start_year != season || slice.statistics.total_games() == 0 {
                continue;
            }
            match grouped.iter_mut().find(|(head, _)| {
                head.level == slice.level && head.competition_name == slice.competition_name
            }) {
                Some((_, totals)) => totals.merge_from(&slice.statistics),
                None => grouped.push((slice, slice.statistics.clone())),
            }
        }
        grouped.sort_by(|(a, _), (b, _)| {
            a.is_under21()
                .cmp(&b.is_under21())
                .then_with(|| a.competition_name.cmp(&b.competition_name))
        });
        grouped
    }

    /// Display label for a national-team line: the competition it was
    /// played in ("UEFA U21 Championship"). A fixture with no competition
    /// behind it falls back to naming the side itself — "Poland U21" —
    /// which still tells the reader who he turned out for.
    fn international_row_label(&self, slice: &InternationalStatistics) -> String {
        if !slice.competition_name.is_empty() {
            return slice.competition_name.clone();
        }
        let country = self
            .data
            .country(slice.country_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| self.i18n.t("national_team").to_string());
        if slice.is_under21() {
            format!("{} {}", country, self.i18n.t("u21"))
        } else {
            country
        }
    }

    /// Records-sourced domestic-cup row, used by the projection as the
    /// authoritative cup tally. Returning `None` lets the projection
    /// fall back to the live per-spell slice — fine for players whose
    /// current country has no modelled domestic cup.
    fn domestic_cup_override(&self, player: &Player) -> Option<DomesticCupOverride> {
        let cup = self
            .data
            .player_with_team(player.id)
            .map(|(_, team)| team.club_id)
            .and_then(|club_id| self.data.country_by_club(club_id))
            .and_then(|country| country.domestic_cup.as_ref())?;
        let stats = cup.league.aggregate_player_statistics(player.id)?;
        Some(DomesticCupOverride {
            competition_slug: cup.slug().to_string(),
            competition_name: cup.league.name.clone(),
            statistics: stats,
        })
    }

    fn to_dto(s: &SeasonStatistics) -> PlayerStatistics {
        PlayerStatistics {
            played: s.played,
            played_subs: s.played_subs,
            goals: s.goals,
            assists: s.assists,
            penalties: s.penalties,
            player_of_the_match: s.player_of_the_match,
            yellow_cards: s.yellow_cards,
            red_cards: s.red_cards,
            shots_on_target: s.shots_on_target,
            tackling: s.tackling,
            passes: s.passes,
            average_rating: s.display_average_rating(),
            conceded: s.conceded,
            clean_sheets: s.clean_sheets,
        }
    }

    fn empty_dto() -> PlayerStatistics {
        Self::to_dto(&SeasonStatistics::default())
    }
}

struct PlayerConditions;

impl PlayerConditions {
    fn of(player: &Player) -> u8 {
        (100f32 * ((player.player_attributes.condition as f32) / 10000.0)) as u8
    }
}

impl PlayerContractDto {
    fn from_contract(contract: &PlayerClubContract) -> PlayerContractDto {
        PlayerContractDto {
            salary: Self::format_salary(contract.salary),
            expiration: contract.expiration.format("%d.%m.%Y").to_string(),
            squad_status: contract.squad_status.i18n_key().to_string(),
        }
    }

    fn format_salary(salary: u32) -> String {
        if salary >= 1_000_000 {
            format!("{:.1}M", salary as f64 / 1_000_000.0)
        } else if salary >= 1_000 {
            format!("{}K", salary / 1_000)
        } else {
            format!("{}", salary)
        }
    }
}

impl PlayerLoanDto {
    fn from_player(player: &Player, team: &Team, data: &SimulatorData) -> Option<PlayerLoanDto> {
        let loan = player.contract_loan.as_ref()?;

        // Direction is decided by where the player currently sits. If the
        // player's team belongs to the lending club, it's a loan OUT (view
        // the destination). If it belongs to the borrowing club, loan IN
        // (view the origin). A contract with neither side set is malformed
        // and renders nothing.
        let at_borrower = loan.loan_to_club_id == Some(team.club_id);
        let at_parent = loan.loan_from_club_id == Some(team.club_id);

        let (target_club_id, is_loan_in) = if at_borrower {
            (loan.loan_from_club_id.or(Some(team.club_id)), true)
        } else if at_parent {
            (loan.loan_to_club_id, false)
        } else {
            let to_id = loan.loan_to_club_id?;
            // Fallback: no direction hint matches — treat `loan_to` as the
            // destination, which means this side is the parent.
            (Some(to_id), false)
        };

        let (club_name, club_slug) = target_club_id
            .and_then(|id| data.club(id))
            .and_then(|c| c.teams.main().or_else(|| c.teams.teams.first()))
            .map(|t| (t.name.clone(), t.slug.clone()))
            .unwrap_or_default();

        Some(PlayerLoanDto {
            is_loan_in,
            club_name,
            club_slug,
        })
    }
}

impl PositionMapDto {
    fn build(player: &Player) -> PositionMapDto {
        let active = player.positions();
        let primary = player.position().get_short_name().to_string();

        PositionMapDto {
            gk: active.contains(&PlayerPositionType::Goalkeeper),
            sw: active.contains(&PlayerPositionType::Sweeper),
            dl: active.contains(&PlayerPositionType::DefenderLeft),
            dcl: active.contains(&PlayerPositionType::DefenderCenterLeft),
            dc: active.contains(&PlayerPositionType::DefenderCenter),
            dcr: active.contains(&PlayerPositionType::DefenderCenterRight),
            dr: active.contains(&PlayerPositionType::DefenderRight),
            dm: active.contains(&PlayerPositionType::DefensiveMidfielder),
            wl: active.contains(&PlayerPositionType::WingbackLeft),
            wr: active.contains(&PlayerPositionType::WingbackRight),
            ml: active.contains(&PlayerPositionType::MidfielderLeft),
            mcl: active.contains(&PlayerPositionType::MidfielderCenterLeft),
            mc: active.contains(&PlayerPositionType::MidfielderCenter),
            mcr: active.contains(&PlayerPositionType::MidfielderCenterRight),
            mr: active.contains(&PlayerPositionType::MidfielderRight),
            aml: active.contains(&PlayerPositionType::AttackingMidfielderLeft),
            amc: active.contains(&PlayerPositionType::AttackingMidfielderCenter),
            amr: active.contains(&PlayerPositionType::AttackingMidfielderRight),
            fl: active.contains(&PlayerPositionType::ForwardLeft),
            fc: active.contains(&PlayerPositionType::ForwardCenter),
            fr: active.contains(&PlayerPositionType::ForwardRight),
            st: active.contains(&PlayerPositionType::Striker),
            primary,
        }
    }
}

impl PlayerViewModel {
    fn for_active(
        data: &SimulatorData,
        i18n: &I18n,
        player: &Player,
        team: &Team,
        now: chrono::NaiveDate,
    ) -> PlayerViewModel {
        let (country_slug, country_code, country_name) = Self::country(data, player);
        let stars = PotentialStarsView::for_team(player, team, now);
        let league_reputation = team
            .league_id
            .and_then(|lid| data.league(lid))
            .map(|l| l.reputation)
            .unwrap_or(0);

        PlayerViewModel {
            id: player.id,
            contract: player
                .contract
                .as_ref()
                .map(PlayerContractDto::from_contract),
            age: player.age(now),
            contract_team: ContractTeam::for_club(data, team.club_id),
            team_name: team.name.clone(),
            country_slug,
            country_code,
            country_name,
            skills: PlayerSkillsDto::build(player, now, i18n),
            conditions: PlayerConditions::of(player),
            current_ability: stars.current,
            potential_ability: stars.potential,
            value: FormattingUtils::format_money(player.value(
                now,
                league_reputation,
                team.reputation.market_value_score(),
            )),
            preferred_foot: i18n.t(player.preferred_foot.as_i18n_key()).to_string(),
            player_attributes: PlayerAttributesDto::build(player),
            statistics_rows: PlayerOverviewStatsBuilder::new(data, i18n).build(player, Some(team)),
            status: PlayerStatusDto::new(player.statuses.get()),
            position_map: PositionMapDto::build(player),
            loan_status: PlayerLoanDto::from_player(player, team, data),
            injury_days: if player.player_attributes.is_injured {
                Some(player.player_attributes.injury_days_remaining)
            } else {
                None
            },
            generated: player.is_generated(),
        }
    }

    fn for_retired(
        data: &SimulatorData,
        i18n: &I18n,
        player: &Player,
        now: chrono::NaiveDate,
    ) -> PlayerViewModel {
        let stars = PotentialStarsView::public(player, now);
        let (country_slug, country_code, country_name) = Self::country(data, player);

        PlayerViewModel {
            id: player.id,
            contract: None,
            age: player.age(now),
            contract_team: None,
            team_name: String::new(),
            country_slug,
            country_code,
            country_name,
            skills: PlayerSkillsDto::build(player, now, i18n),
            conditions: PlayerConditions::of(player),
            current_ability: stars.current,
            potential_ability: stars.potential,
            value: String::from("-"),
            preferred_foot: i18n.t(player.preferred_foot.as_i18n_key()).to_string(),
            player_attributes: PlayerAttributesDto::build(player),
            statistics_rows: PlayerOverviewStatsBuilder::new(data, i18n).build(player, None),
            status: PlayerStatusDto::new(player.statuses.get()),
            position_map: PositionMapDto::build(player),
            loan_status: None,
            injury_days: None,
            generated: player.is_generated(),
        }
    }

    fn country(data: &SimulatorData, player: &Player) -> (String, String, String) {
        if let Some(country) = data.country(player.country_id) {
            (
                country.slug.clone(),
                country.code.clone(),
                country.name.clone(),
            )
        } else if let Some(info) = data.country_info.get(&player.country_id) {
            (info.slug.clone(), info.code.clone(), info.name.clone())
        } else {
            (String::new(), String::new(), String::new())
        }
    }
}
