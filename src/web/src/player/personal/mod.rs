use std::f32::consts::FRAC_PI_2;
use std::f32::consts::PI;
pub mod routes;
use super::career::CareerNotes;

use crate::player::events::CareerPlace;
use crate::player::{PlayerPageChrome, PlayerPageColors};
use crate::shared::slug::{PlayerPage, PlayerSlug};
use crate::views::{ClubCountryFlag, MenuSection, SubTitleFlag};
use crate::{ApiError, ApiResult, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use core::HappinessFactors;
use core::PathwayStage;
use core::Person;
use core::Player;
use core::PlayerStatusType;
use core::SimulatorData;
use core::StaffPosition;
use core::Team;
use core::TeamType;
use core::club::player::mind;
use core::utils::FormattingUtils;
use serde::Deserialize;
use std::cmp::Reverse;

#[derive(Deserialize)]
pub struct PlayerPersonalRequest {
    pub lang: String,
    pub player_slug: String,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "player/personal/index.html")]
pub struct PlayerPersonalTemplate {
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
    pub is_on_loan: bool,
    pub is_injured: bool,
    pub is_unhappy: bool,
    pub is_force_match_selection: bool,
    pub watch_key: String,
    pub events_count: usize,
    pub interested_clubs_count: usize,
    pub awards_count: u32,
    pub news_count: usize,
    pub personality: PersonalityDto,
    pub morale: MoraleDto,
    /// The two halves of the happiness ledger, each sorted loudest first.
    /// Split rather than diverging: a reader should not have to decode a
    /// centre line to learn which way a factor pulls.
    pub weighing: Vec<HappinessFactorDto>,
    pub lifting: Vec<HappinessFactorDto>,
    pub concerns: Vec<String>,
    pub behaviour: String,
    pub manager_relationship: Option<ManagerRelationshipDto>,
    pub favorite_clubs: Vec<FavoriteClubDto>,
    pub player_info: PlayerInfoDto,
    pub reputation: ReputationDto,
    /// What a career has left him with, in sentences. `None` for a man it
    /// has left with nothing to say yet.
    pub career_anchors: Option<CareerAnchorsDto>,
    /// The arc he is living out — the thing that orders the wants
    /// below. `None` for a man who has decided nothing, which is most
    /// footballers most weeks.
    pub career_plan: Option<CareerPlanDto>,
    pub aims: Vec<String>,
    /// What he is after, loudest first.
    pub wants: Vec<MindWantDto>,
    /// What he remembers about this club. `None` for a player who has
    /// nothing to remember of the place yet.
    pub mind: Option<MindDto>,
}

pub struct FavoriteClubDto {
    pub name: String,
    pub slug: String,
}

pub struct PersonalityDto {
    /// Centre of the radar, where every axis starts.
    pub cx: f32,
    pub cy: f32,
    pub radar_points: String,
    pub radar_grid_4: String,
    pub radar_grid_3: String,
    pub radar_grid_2: String,
    pub radar_grid_1: String,
    pub radar_axes: Vec<RadarAxisDto>,
    pub radar_items: Vec<RadarLabelDto>,
}

pub struct RadarAxisDto {
    pub x2: f32,
    pub y2: f32,
}

pub struct RadarLabelDto {
    pub name: String,
    pub value: u8,
    pub x: f32,
    pub y: f32,
    pub anchor: String,
}

pub struct MoraleDto {
    pub value: u8,
    pub label: String,
    /// Colour class shared by the word and the bar.
    pub tone: &'static str,
    /// The ledger balance said as a sentence — the one part of the panel
    /// that reads without decoding anything.
    pub summary: String,
    /// The five named bands, in order, so the bar carries its own legend.
    pub bands: Vec<MoraleBandDto>,
}

pub struct MoraleBandDto {
    pub label: String,
    /// Share of the track this band covers, in grid `fr` units.
    pub weight: u8,
    pub active: bool,
}

pub struct HappinessFactorDto {
    pub name: String,
    pub value: i8,
    pub label: String,
    /// Bar length in percent of the row track, 0..=100 — see
    /// `HappinessLedger::bar`.
    pub bar: u8,
}

pub struct ManagerRelationshipDto {
    pub manager_name: String,
    /// `None` until the two of them have worked together long enough for a
    /// relation to exist. The manager is still named — an absent column
    /// tells the reader less than a stated absence.
    pub bond: Option<ManagerBondDto>,
}

pub struct ManagerBondDto {
    pub label: String,
    pub tone: &'static str,
    pub trust: u8,
    pub respect: u8,
}

pub struct ReputationDto {
    pub rows: Vec<ReputationRowDto>,
}

pub struct ReputationRowDto {
    pub name: String,
    /// How much of the six-tier track he has filled, in percent — see
    /// `ReputationLadder::fill`.
    pub fill: u8,
    pub label: String,
}

pub struct PlayerInfoDto {
    pub age: u8,
    pub birth_date: String,
    pub preferred_foot: String,
    pub leadership: u8,
    pub determination: u8,
    pub work_rate: u8,
    pub condition: u8,
    pub fitness: u8,
    pub squad_status: String,
    pub salary: String,
    pub contract_expiry: String,
    pub international_apps: u16,
    pub international_goals: u16,
    pub languages: Vec<PlayerLanguageDto>,
}

pub struct PlayerLanguageDto {
    pub name: String,
    pub level: String,
}

pub struct PlayerPersonalPage;

impl PlayerPersonalPage {
    pub async fn action(
        State(state): State<GameAppData>,
        Path(route_params): Path<PlayerPersonalRequest>,
    ) -> ApiResult<Response> {
        let i18n = state.i18n.for_lang(&route_params.lang);
        let world = state.world.snapshot();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        let (player, team_opt, canonical) = match PlayerSlug::resolve_page(
            simulator_data,
            &route_params.player_slug,
            &route_params.lang,
            "/personal",
        )? {
            PlayerPage::Found {
                player,
                team,
                canonical_slug,
            } => (player, team, canonical_slug),
            PlayerPage::Redirect(r) => return Ok(r),
        };

        let today = simulator_data.date.date();
        let view = PersonalView::build(player, team_opt, simulator_data, &i18n, today);
        let chrome = PlayerPageChrome::build(
            simulator_data,
            i18n,
            player,
            team_opt,
            &route_params.lang,
            &canonical,
            "personal",
            PlayerPageColors::Grey,
        )?;

        Ok(PlayerPersonalTemplate {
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
            is_on_loan: chrome.is_on_loan,
            is_injured: chrome.is_injured,
            is_unhappy: chrome.is_unhappy,
            is_force_match_selection: chrome.is_force_match_selection,
            watch_key: chrome.watch_key,
            events_count: chrome.events_count,
            interested_clubs_count: chrome.interested_clubs_count,
            awards_count: chrome.awards_count,
            news_count: chrome.news_count,
            personality: view.personality,
            morale: view.morale,
            weighing: view.weighing,
            lifting: view.lifting,
            concerns: view.concerns,
            behaviour: view.behaviour,
            manager_relationship: view.manager_relationship,
            favorite_clubs: view.favorite_clubs,
            player_info: view.player_info,
            reputation: view.reputation,
            career_anchors: view.career_anchors,
            career_plan: view.career_plan,
            aims: view.aims,
            wants: view.wants,
            mind: view.mind,
        }
        .into_response())
    }
}

struct PersonalView {
    personality: PersonalityDto,
    morale: MoraleDto,
    weighing: Vec<HappinessFactorDto>,
    lifting: Vec<HappinessFactorDto>,
    concerns: Vec<String>,
    behaviour: String,
    manager_relationship: Option<ManagerRelationshipDto>,
    favorite_clubs: Vec<FavoriteClubDto>,
    player_info: PlayerInfoDto,
    reputation: ReputationDto,
    career_anchors: Option<CareerAnchorsDto>,
    career_plan: Option<CareerPlanDto>,
    aims: Vec<String>,
    wants: Vec<MindWantDto>,
    mind: Option<MindDto>,
}

impl PersonalView {
    fn build(
        player: &Player,
        team_opt: Option<&Team>,
        data: &SimulatorData,
        i18n: &I18n,
        today: NaiveDate,
    ) -> Self {
        let personality = PersonalityDto::build(player);
        let (weighing, lifting) = HappinessLedger::for_player(player, i18n);
        let morale = MoraleScale::read(player.happiness.morale, &weighing, &lifting, i18n);
        let concerns = PlayerConcerns::of(player, i18n);
        let behaviour = i18n
            .t(&format!(
                "behaviour_{}",
                player.behaviour.as_str().to_lowercase()
            ))
            .to_string();
        let manager_relationship = team_opt
            .and_then(|team| {
                team.staffs.manager().or_else(|| {
                    team.staffs
                        .find_by_position(StaffPosition::AssistantManager)
                })
            })
            .map(|staff| ManagerBond::of(player, staff, i18n));
        let favorite_clubs = Self::favorite_clubs(player, data);
        let (wants, mind) = PlayerMindView::of(
            player,
            team_opt.map(|t| t.club_id).unwrap_or(0),
            today,
            i18n,
        );
        let career_plan = CareerPlanCard::of(player, today, i18n);
        let career_anchors = CareerAnchorsCard::of(player, team_opt, data, today, i18n);
        let player_info = PlayerInfoDto::build(player, today, i18n);
        let reputation = ReputationLadder::rows(player, i18n);

        Self {
            personality,
            morale,
            weighing,
            lifting,
            concerns,
            behaviour,
            manager_relationship,
            favorite_clubs,
            player_info,
            reputation,
            career_anchors,
            career_plan,
            aims: CareerNotes::aims(player, data, i18n),
            wants,
            mind,
        }
    }

    fn favorite_clubs(player: &Player, data: &SimulatorData) -> Vec<FavoriteClubDto> {
        player
            .favorite_clubs
            .iter()
            .filter_map(|&club_id| {
                data.club(club_id).map(|club| {
                    let slug = club
                        .teams
                        .teams
                        .iter()
                        .find(|t| t.team_type == TeamType::Main)
                        .map(|t| t.slug.clone())
                        .unwrap_or_default();
                    FavoriteClubDto {
                        name: club.name.clone(),
                        slug,
                    }
                })
            })
            .collect()
    }
}

impl PersonalityDto {
    fn build(player: &Player) -> PersonalityDto {
        let attrs = &player.attributes;

        PersonalityRadar::plot([
            attrs.adaptability.round().clamp(1.0, 20.0) as u8,
            attrs.ambition.round().clamp(1.0, 20.0) as u8,
            attrs.controversy.round().clamp(1.0, 20.0) as u8,
            attrs.loyalty.round().clamp(1.0, 20.0) as u8,
            attrs.pressure.round().clamp(1.0, 20.0) as u8,
            attrs.professionalism.round().clamp(1.0, 20.0) as u8,
            attrs.sportsmanship.round().clamp(1.0, 20.0) as u8,
            attrs.temperament.round().clamp(1.0, 20.0) as u8,
        ])
    }
}

/// Lays the eight hidden attributes out on the radar the personality
/// panel draws.
struct PersonalityRadar;

impl PersonalityRadar {
    const NAMES: [&'static str; 8] = [
        "adaptability",
        "ambition",
        "controversy",
        "loyalty",
        "pressure",
        "professionalism",
        "sportsmanship",
        "temperament",
    ];

    /// Centred in a 440x280 viewBox. The polygon is drawn at nearly the
    /// full height; the extra width is what keeps the longest label,
    /// "Sportsmanship", inside the left edge with its value after it.
    const CX: f32 = 220.0;
    const CY: f32 = 140.0;
    const MAX_R: f32 = 96.0;
    const LABEL_R: f32 = 114.0;

    fn angle_at(i: usize) -> f32 {
        PI * 2.0 * (i as f32) / (Self::NAMES.len() as f32) - FRAC_PI_2
    }

    fn grid_polygon(radius: f32) -> String {
        (0..Self::NAMES.len())
            .map(|i| {
                let a = Self::angle_at(i);
                format!(
                    "{:.1},{:.1}",
                    Self::CX + radius * a.cos(),
                    Self::CY + radius * a.sin()
                )
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn plot(values: [u8; 8]) -> PersonalityDto {
        let mut data_points = Vec::new();
        let mut radar_axes = Vec::new();
        let mut radar_items = Vec::new();

        for (i, name) in Self::NAMES.iter().enumerate() {
            let angle = Self::angle_at(i);
            let ratio = values[i] as f32 / 20.0;
            data_points.push(format!(
                "{:.1},{:.1}",
                Self::CX + Self::MAX_R * ratio * angle.cos(),
                Self::CY + Self::MAX_R * ratio * angle.sin()
            ));

            radar_axes.push(RadarAxisDto {
                x2: Self::CX + Self::MAX_R * angle.cos(),
                y2: Self::CY + Self::MAX_R * angle.sin(),
            });

            let anchor = if angle.cos().abs() < 0.01 {
                "middle"
            } else if angle.cos() > 0.0 {
                "start"
            } else {
                "end"
            };

            radar_items.push(RadarLabelDto {
                name: name.to_string(),
                value: values[i],
                x: Self::CX + Self::LABEL_R * angle.cos(),
                y: Self::CY + Self::LABEL_R * angle.sin(),
                anchor: anchor.to_string(),
            });
        }

        PersonalityDto {
            cx: Self::CX,
            cy: Self::CY,
            radar_points: data_points.join(" "),
            radar_grid_4: Self::grid_polygon(Self::MAX_R),
            radar_grid_3: Self::grid_polygon(Self::MAX_R * 0.75),
            radar_grid_2: Self::grid_polygon(Self::MAX_R * 0.5),
            radar_grid_1: Self::grid_polygon(Self::MAX_R * 0.25),
            radar_axes,
            radar_items,
        }
    }
}

impl PlayerInfoDto {
    fn build(player: &Player, today: NaiveDate, i18n: &I18n) -> PlayerInfoDto {
        let preferred_foot = i18n.t(player.preferred_foot.as_i18n_key());

        let mental = &player.skills.mental;
        let leadership = mental.leadership.round().clamp(1.0, 20.0) as u8;
        let determination = mental.determination.round().clamp(1.0, 20.0) as u8;
        let work_rate = mental.work_rate.round().clamp(1.0, 20.0) as u8;

        let pa = &player.player_attributes;
        let condition = (pa.condition as f32 / 100.0).round().clamp(0.0, 100.0) as u8;
        let fitness = (pa.fitness as f32 / 100.0).round().clamp(0.0, 100.0) as u8;

        let (squad_status, salary, contract_expiry) = if let Some(contract) = &player.contract {
            let status = i18n.t(contract.squad_status.i18n_key());
            let wage = format!(
                "{} {}",
                FormattingUtils::format_money(contract.salary as f64),
                i18n.t("per_year")
            );
            let expiry = i18n.format_date(contract.expiration);
            (status.to_string(), wage, expiry)
        } else {
            (String::new(), String::new(), String::new())
        };

        let languages: Vec<PlayerLanguageDto> = player
            .languages
            .iter()
            .filter(|l| l.proficiency >= 5 || l.is_native)
            .map(|l| PlayerLanguageDto {
                name: i18n.t(l.language.i18n_key()).to_string(),
                level: i18n.t(l.level_key()).to_string(),
            })
            .collect();

        PlayerInfoDto {
            age: player.age(today),
            birth_date: i18n.format_date(player.birth_date),
            preferred_foot: preferred_foot.to_string(),
            leadership,
            determination,
            work_rate,
            condition,
            fitness,
            squad_status,
            salary,
            contract_expiry,
            international_apps: pa.international_apps,
            international_goals: pa.international_goals,
            languages,
        }
    }
}

/// The morale bar and the word above it, read off one table of bands.
///
/// The bands are the widths the word actually changes at, so printing
/// their names under the track turns the bar into its own legend — a
/// reader can see where "Okay" ends instead of being told a number.
struct MoraleScale;

impl MoraleScale {
    /// `(floor, width, label key, colour)`, lowest first. The widths are
    /// the gaps between the floors, so they sum to the whole track.
    const BANDS: [(f32, u8, &'static str, &'static str); 5] = [
        (0.0, 25, "morale_very_poor", "is-poor"),
        (25.0, 20, "morale_poor", "is-poor"),
        (45.0, 20, "morale_okay", "is-okay"),
        (65.0, 15, "morale_good", "is-good"),
        (80.0, 20, "morale_superb", "is-good"),
    ];

    fn band_of(morale: f32) -> usize {
        Self::BANDS
            .iter()
            .rposition(|(floor, ..)| morale >= *floor)
            .unwrap_or(0)
    }

    fn read(
        morale: f32,
        weighing: &[HappinessFactorDto],
        lifting: &[HappinessFactorDto],
        i18n: &I18n,
    ) -> MoraleDto {
        let active = Self::band_of(morale);
        let (_, _, label, tone) = Self::BANDS[active];

        MoraleDto {
            value: morale.round().clamp(0.0, 100.0) as u8,
            label: i18n.t(label).to_string(),
            tone,
            summary: MoraleVerdict::summary(weighing, lifting, i18n),
            bands: Self::BANDS
                .iter()
                .enumerate()
                .map(|(i, (_, weight, key, _))| MoraleBandDto {
                    label: i18n.t(key).to_string(),
                    weight: *weight,
                    active: i == active,
                })
                .collect(),
        }
    }
}

/// Says in one sentence which way the ledger is pulling.
///
/// Deliberately about the balance rather than about any one factor: the
/// columns underneath already name the factors, and a sentence built by
/// splicing a factor name into a template breaks in every language that
/// declines nouns.
struct MoraleVerdict;

impl MoraleVerdict {
    /// Above this share of the total pull, one side is doing the talking.
    const DOMINANT: f32 = 0.65;

    fn summary(
        weighing: &[HappinessFactorDto],
        lifting: &[HappinessFactorDto],
        i18n: &I18n,
    ) -> String {
        let down: i32 = weighing.iter().map(|f| f.value.unsigned_abs() as i32).sum();
        let up: i32 = lifting.iter().map(|f| f.value as i32).sum();

        let key = match (down, up) {
            (0, 0) => "morale_summary_none",
            (0, _) => "morale_summary_all_good",
            (_, 0) => "morale_summary_all_bad",
            _ => {
                let share = up as f32 / (up + down) as f32;
                if share > Self::DOMINANT {
                    "morale_summary_mostly_good"
                } else if share < 1.0 - Self::DOMINANT {
                    "morale_summary_mostly_bad"
                } else {
                    "morale_summary_mixed"
                }
            }
        };

        i18n.t(key).to_string()
    }
}

/// Sentiment bucket for a single happiness *factor*. A factor is one
/// per-axis enrichment, not the player's overall verdict — so a lone axis
/// sitting at -5 is a "Major concern", never "Very Unhappy". The player's
/// overall mood is the morale label; the factors only explain *why*. Keeping
/// the factor labels in the concern/positive register (rather than the
/// happy/unhappy register the morale line uses) stops a single moderate axis
/// from reading as a dressing-room crisis when total morale is fine.
struct FactorSentiment;

impl FactorSentiment {
    /// At or below this a factor reads "major concern" — and only then is
    /// it a headline concern. A factor merely weighing on him stays in the
    /// ledger, so the headline and the ledger cannot disagree.
    const MAJOR_CONCERN: f32 = -5.0;

    /// i18n key for the label describing a factor of the given value.
    fn i18n_key(value: f32) -> &'static str {
        if value > 5.0 {
            "factor_strong_positive"
        } else if value > 1.0 {
            "factor_positive"
        } else if value >= -1.0 {
            "factor_neutral"
        } else if value > Self::MAJOR_CONCERN {
            "factor_concern"
        } else {
            "factor_major_concern"
        }
    }

    /// The happiness factors that are a headline concern, as i18n keys.
    fn concern_keys(f: &HappinessFactors) -> Vec<&'static str> {
        [
            (f.playing_time, "concern_lacking_playing_time"),
            (f.salary_satisfaction, "concern_unhappy_with_salary"),
            (f.ambition_fit, "concern_ambition_not_met"),
            (f.injury_frustration, "concern_frustrated_by_injuries"),
        ]
        .into_iter()
        .filter(|(value, _)| *value <= Self::MAJOR_CONCERN)
        .map(|(_, key)| key)
        .collect()
    }
}

/// The happiness factors as the morale panel lists them: two columns,
/// what is dragging him down and what is holding him up, each strongest
/// first.
struct HappinessLedger;

impl HappinessLedger {
    /// The player's ledger, split into what drags him down and what holds
    /// him up.
    fn for_player(
        player: &Player,
        i18n: &I18n,
    ) -> (Vec<HappinessFactorDto>, Vec<HappinessFactorDto>) {
        let f = &player.happiness.factors;
        // Core seven factors (existing) plus the six derived "life in the
        // team" factors. Surface them all so the user can answer "why is
        // Messi unhappy at this club?" without guessing.
        Self::split(
            &[
                ("factor_playing_time", f.playing_time),
                ("factor_salary", f.salary_satisfaction),
                ("factor_manager", f.manager_relationship),
                ("factor_ambition_fit", f.ambition_fit),
                ("factor_injury", f.injury_frustration),
                ("factor_role_clarity", f.role_clarity),
                ("factor_coach_credibility", f.coach_credibility),
                ("factor_dressing_room_status", f.dressing_room_status),
                ("factor_club_fit", f.club_fit),
                ("factor_pressure_load", f.pressure_load),
                ("factor_promise_trust", f.promise_trust),
            ],
            i18n,
        )
    }

    /// A factor this close to zero says nothing and is left off. It is
    /// `FactorSentiment`'s neutral band rather than a threshold of its
    /// own — a row reading "Neutral" under "Weighing on him" is the sign
    /// the two had drifted apart.
    const SILENT: f32 = 1.0;

    fn split(
        factors: &[(&str, f32)],
        i18n: &I18n,
    ) -> (Vec<HappinessFactorDto>, Vec<HappinessFactorDto>) {
        let mut weighing: Vec<(&str, f32)> = factors
            .iter()
            .copied()
            .filter(|(_, val)| *val < -Self::SILENT)
            .collect();
        weighing.sort_by(|a, b| a.1.total_cmp(&b.1));

        let mut lifting: Vec<(&str, f32)> = factors
            .iter()
            .copied()
            .filter(|(_, val)| *val > Self::SILENT)
            .collect();
        lifting.sort_by(|a, b| b.1.total_cmp(&a.1));

        (Self::rows(&weighing, i18n), Self::rows(&lifting, i18n))
    }

    fn rows(factors: &[(&str, f32)], i18n: &I18n) -> Vec<HappinessFactorDto> {
        factors
            .iter()
            .map(|(key, val)| HappinessFactorDto {
                name: i18n.t(key).to_string(),
                value: val.round().clamp(-10.0, 10.0) as i8,
                label: i18n.t(FactorSentiment::i18n_key(*val)).to_string(),
                bar: Self::bar(*val),
            })
            .collect()
    }

    /// Bar length in percent of the row track. The columns are already
    /// signed by which one a factor is in, so the whole track is
    /// available to show strength.
    fn bar(value: f32) -> u8 {
        (value.abs() * 10.0).round().clamp(0.0, 100.0) as u8
    }
}

struct PlayerConcerns;

impl PlayerConcerns {
    fn of(player: &Player, i18n: &I18n) -> Vec<String> {
        let statuses = player.statuses.get();
        let mut concerns = Vec::new();

        for status in &statuses {
            let key = match status {
                PlayerStatusType::Unh => Some("concern_unhappy"),
                PlayerStatusType::Req => Some("concern_transfer_request"),
                PlayerStatusType::Rst => Some("concern_needs_rest"),
                PlayerStatusType::Fut => Some("concern_future"),
                PlayerStatusType::Abs => Some("concern_absent"),
                PlayerStatusType::Slt => Some("concern_slight_concerns"),
                PlayerStatusType::Frt => Some("concern_wants_free_transfer"),
                _ => None,
            };
            if let Some(k) = key {
                concerns.push(i18n.t(k).to_string());
            }
        }

        // A formal unhappiness already says it louder than the minutes do.
        let unhappy = statuses.contains(&PlayerStatusType::Unh);
        for key in FactorSentiment::concern_keys(&player.happiness.factors) {
            if key == "concern_lacking_playing_time" && unhappy {
                continue;
            }
            concerns.push(i18n.t(key).to_string());
        }

        concerns
    }
}

/// Where the player stands with the man picking the side.
struct ManagerBond;

impl ManagerBond {
    fn of(player: &Player, head_coach: &core::Staff, i18n: &I18n) -> ManagerRelationshipDto {
        ManagerRelationshipDto {
            manager_name: format!(
                "{} {}",
                head_coach.full_name.display_first_name(),
                head_coach.full_name.display_last_name()
            ),
            bond: player.relations.get_staff(head_coach.id).map(|rel| {
                let (label, tone) = if rel.level > 50.0 {
                    ("rel_excellent", "is-good")
                } else if rel.level > 20.0 {
                    ("rel_good", "is-good")
                } else if rel.level > -20.0 {
                    ("rel_neutral", "")
                } else if rel.level > -50.0 {
                    ("rel_poor", "is-poor")
                } else {
                    ("rel_very_poor", "is-poor")
                };

                ManagerBondDto {
                    label: i18n.t(label).to_string(),
                    tone,
                    trust: (rel.trust_in_abilities.round().clamp(0.0, 100.0)) as u8,
                    respect: (rel.authority_respect.round().clamp(0.0, 100.0)) as u8,
                }
            }),
        }
    }
}

/// How big a name he is, on a ladder of six tiers.
///
/// Three reputations on the same six rungs: a reader can compare them by
/// counting, which a percentage of an invisible 0–10000 scale never
/// allowed.
struct ReputationLadder;

impl ReputationLadder {
    /// `(floor, label key)`, highest tier first.
    const TIERS: [(i16, &'static str); 6] = [
        (8000, "rep_world_class"),
        (6000, "rep_continental"),
        (4000, "rep_national"),
        (2000, "rep_regional"),
        (500, "rep_local"),
        (i16::MIN, "rep_unknown"),
    ];

    fn rows(player: &Player, i18n: &I18n) -> ReputationDto {
        let pa = &player.player_attributes;
        ReputationDto {
            rows: [
                ("rep_current", pa.current_reputation),
                ("rep_home", pa.home_reputation),
                ("rep_world", pa.world_reputation),
            ]
            .into_iter()
            .map(|(name, value)| Self::row(name, value, i18n))
            .collect(),
        }
    }

    fn row(name_key: &str, value: i16, i18n: &I18n) -> ReputationRowDto {
        let tier = Self::TIERS
            .iter()
            .position(|(floor, _)| value >= *floor)
            .unwrap_or(Self::TIERS.len() - 1);
        let reached = Self::TIERS.len() - tier;

        ReputationRowDto {
            name: i18n.t(name_key).to_string(),
            fill: Self::fill(reached),
            label: i18n.t(Self::TIERS[tier].1).to_string(),
        }
    }

    /// The track is cut into one slot per tier, so a fill has to land on
    /// a seam rather than a hair past it. The seams in `.fm-pp-rep-track`
    /// are drawn at these same rounded percentages.
    fn fill(reached: usize) -> u8 {
        (reached as f32 / Self::TIERS.len() as f32 * 100.0).round() as u8
    }
}

#[cfg(test)]
mod factor_sentiment_tests {
    use super::FactorSentiment;
    use core::HappinessFactors;

    #[test]
    fn only_a_major_concern_makes_the_headline() {
        let weighing = HappinessFactors {
            playing_time: -4.0,
            ..Default::default()
        };
        assert_eq!(FactorSentiment::i18n_key(-4.0), "factor_concern");
        assert!(
            FactorSentiment::concern_keys(&weighing).is_empty(),
            "a concern weighs on him in the ledger without making the headline"
        );

        let major = HappinessFactors {
            playing_time: -6.0,
            ..Default::default()
        };
        assert_eq!(
            FactorSentiment::concern_keys(&major),
            vec!["concern_lacking_playing_time"]
        );
    }

    // A single moderate negative factor must read as a "Concern", not as a
    // "Very Unhappy"-style verdict — that register is reserved for overall
    // morale, never one per-axis enrichment.
    #[test]
    fn moderate_negative_factor_is_a_concern_not_a_verdict() {
        assert_eq!(FactorSentiment::i18n_key(-3.0), "factor_concern");
        assert_eq!(FactorSentiment::i18n_key(-4.0), "factor_concern");
        // The factor labels never use the morale "very unhappy" register.
        for v in [-3.0_f32, -4.0, -4.9] {
            assert_ne!(FactorSentiment::i18n_key(v), "factor_very_unhappy");
        }
    }

    #[test]
    fn severe_negative_factor_is_a_major_concern() {
        assert_eq!(FactorSentiment::i18n_key(-5.0), "factor_major_concern");
        assert_eq!(FactorSentiment::i18n_key(-9.0), "factor_major_concern");
    }

    #[test]
    fn neutral_band_around_zero() {
        assert_eq!(FactorSentiment::i18n_key(0.0), "factor_neutral");
        assert_eq!(FactorSentiment::i18n_key(-1.0), "factor_neutral");
        assert_eq!(FactorSentiment::i18n_key(1.0), "factor_neutral");
    }

    #[test]
    fn positive_bands() {
        assert_eq!(FactorSentiment::i18n_key(3.0), "factor_positive");
        assert_eq!(FactorSentiment::i18n_key(6.0), "factor_strong_positive");
    }
}

/// The arc a player is living out, as the profile page shows it.
///
/// Read next to the wants rather than instead of them: the wants are
/// what he is after this month, and this is the shape they are in
/// service of. A reader who can see both can tell a boy asking for a
/// loan because he is sulking from one asking because he means to come
/// back and take the shirt.
pub struct CareerPlanDto {
    /// "Prove himself on loan", "Claim his place", …
    pub arc: String,
    /// How far along it he is, and whether anybody has heard him say it.
    pub stage: String,
    pub unspoken: bool,
    /// The date he privately gave it, when the deadline is close enough
    /// to be worth showing.
    pub deadline: Option<String>,
    /// What he will accept for the next move, in plain words.
    pub band_floor: String,
    /// What the club made of his last spell away, when there was one.
    pub last_verdict: Option<String>,
    /// Where the club has him on its own pathway — the other side of the
    /// same conversation.
    pub pathway: String,
    /// What the board signed the cheque FOR, when it signed one. Absent
    /// for everybody the club did not buy.
    pub purpose: Option<String>,
}

/// What a career has left him with, as the personal page says it.
pub struct CareerAnchorsDto {
    pub dream: Option<CareerDreamDto>,
    /// The last dream he gave up on, and when.
    pub given_up: Option<String>,
    pub summit: Option<String>,
    /// For a retired man, whether he lived it.
    pub ending: Option<String>,
    pub living: bool,
}

pub struct CareerDreamDto {
    pub sentence: String,
    pub state: String,
    pub conviction: String,
    pub turned: String,
}

/// The names the card's sentences use, already resolved.
struct CareerNames {
    playing_club: Option<String>,
    dream_club: String,
    summit_club: String,
    summit_division: String,
    country: String,
}

struct CareerAnchorsCard;

impl CareerAnchorsCard {
    fn of(
        player: &Player,
        team: Option<&Team>,
        data: &SimulatorData,
        today: NaiveDate,
        i18n: &I18n,
    ) -> Option<CareerAnchorsDto> {
        let anchors = &player.mind.career.anchors;
        let day = mind::MindClock::day(today);
        let club = team.and_then(|t| data.club(t.club_id));
        let assessment = anchors.dream.filter(|_| !player.is_retired()).map(|dream| {
            let country = club.and_then(|c| data.country_by_club(c.id));
            let mut s = player.dream_situation(
                today,
                country.map_or(0, |c| c.id),
                team.is_some_and(|t| t.team_type == TeamType::Main),
            );
            if let Some(main) = club.and_then(|c| c.teams.main()) {
                s.set_senior_reputation(main.reputation.market_value_score());
            }
            dream.assess(&s, club.map_or(0, |c| c.id), day)
        });
        let resolve = |id| CareerPlace::club_name(data, id);
        let names = CareerNames {
            playing_club: club.map(|c| c.name.clone()),
            dream_club: anchors
                .dream
                .and_then(|d| resolve(d.target_club))
                .unwrap_or_else(|| i18n.t("career_place_chosen_club").to_string()),
            summit_club: anchors
                .summit
                .and_then(|s| resolve(s.club_id))
                .unwrap_or_else(|| i18n.t("career_place_his_club").to_string()),
            summit_division: anchors
                .summit
                .and_then(|summit| {
                    CareerPlace::division_name(data, summit.club_id, summit.league_reputation)
                })
                .unwrap_or_else(|| i18n.t("career_place_his_division").to_string()),
            country: data
                .country(player.country_id)
                .map(|country| {
                    ClubCountryFlag::of(&country.code, &country.slug, i18n)
                        .map_or_else(|| country.name.clone(), |flag| flag.name)
                })
                .unwrap_or_else(|| i18n.t("career_place_his_country").to_string()),
        };
        Self::compose(
            anchors,
            player.is_retired(),
            &names,
            i18n,
            day,
            assessment,
            resolve,
        )
    }

    fn compose(
        anchors: &mind::CareerAnchors,
        retired: bool,
        names: &CareerNames,
        i18n: &I18n,
        today: mind::EpochDay,
        assessment: Option<mind::DreamAssessment>,
        resolve: impl Fn(u32) -> Option<String>,
    ) -> Option<CareerAnchorsDto> {
        if anchors.dream.is_none() && anchors.summit.is_none() {
            return None;
        }
        let short_dream = |kind: mind::DreamKind| i18n.t(kind.short_i18n_key());
        let dream = anchors
            .dream
            .filter(|_| !retired)
            .zip(assessment)
            .map(|(dream, progress)| CareerDreamDto {
                sentence: Self::sentence(&dream, progress, names, i18n),
                state: i18n
                    .t(
                        if dream.arrived && progress.destination == mind::DreamDestination::Unknown
                        {
                            "career_dream_state_achieved"
                        } else {
                            progress.state.as_i18n_key()
                        },
                    )
                    .to_string(),
                conviction: i18n.t(Self::conviction_key(dream.conviction)).to_string(),
                turned: anchors
                    .dream_last_turned(today)
                    .map(|turn| Self::turn(turn, resolve(turn.club_id), i18n))
                    .unwrap_or_default(),
            });
        let ending = anchors.dream.filter(|_| retired).map(|dream| {
            let key = if dream.arrived_on > 0 {
                "career_ending_lived_it"
            } else {
                "career_ending_never"
            };
            i18n.t(key).replace("{dream}", short_dream(dream.kind))
        });
        let given_up = anchors.last_given_up(today).map(|chapter| {
            i18n.t("career_dream_given_up")
                .replace("{dream}", short_dream(chapter.dream))
                .replace(
                    "{date}",
                    &i18n.format_date(mind::MindClock::date(chapter.on)),
                )
        });
        let summit = anchors.summit.map(|summit| {
            i18n.t("career_summit_line")
                .replace("{division}", &names.summit_division)
                .replace("{club}", &names.summit_club)
                .replace(
                    "{date}",
                    &i18n.format_date(mind::MindClock::date(summit.reached_on)),
                )
        });
        Some(CareerAnchorsDto {
            dream,
            given_up,
            summit,
            ending,
            living: !retired && assessment.is_some_and(|a| a.state == mind::DreamState::Arrived),
        })
    }

    fn sentence(
        dream: &mind::CareerDream,
        progress: mind::DreamAssessment,
        names: &CareerNames,
        i18n: &I18n,
    ) -> String {
        use mind::{DreamDestination, DreamKind, DreamState};
        if dream.kind == DreamKind::FinishAtHome {
            let key = match progress.destination {
                DreamDestination::Met => "career_dream_at_home",
                DreamDestination::Unmet => "career_dream_return_home",
                DreamDestination::Unknown => dream.kind.as_i18n_key(),
            };
            return i18n.t(key).replace("{country}", &names.country);
        }
        if progress.destination == DreamDestination::Met
            && let Some(club) = &names.playing_club
        {
            let key = match progress.state {
                DreamState::Arrived => "career_dream_keep_place",
                _ if progress.needs_service && !progress.needs_starts => "career_dream_service",
                DreamState::WantsItBack => "career_dream_regain_place",
                DreamState::Alive if progress.needs_service => "career_dream_earn_and_serve",
                DreamState::Alive => "career_dream_earn_place",
            };
            return i18n.t(key).replace("{club}", club);
        }
        i18n.t(dream.kind.as_i18n_key())
            .replace("{level}", i18n.t(Self::level_key(dream.target_standing)))
            .replace("{club}", &names.dream_club)
    }

    fn turn(turn: mind::CareerChapter, club: Option<String>, i18n: &I18n) -> String {
        use mind::ChapterKind;
        let key = match turn.kind {
            ChapterKind::DreamFormed => "career_dream_formed",
            ChapterKind::DreamRaised => "career_dream_raised",
            ChapterKind::DreamLowered => "career_dream_lowered",
            ChapterKind::Arrived => "career_dream_fulfilled",
            ChapterKind::LostIt if turn.dream == mind::DreamKind::FinishAtHome => {
                "career_dream_left_home"
            }
            ChapterKind::LostIt => "career_dream_lost",
            ChapterKind::Regained => "career_dream_regained",
            _ => return String::new(),
        };
        let label = i18n
            .t(key)
            .replace("{date}", &i18n.format_date(mind::MindClock::date(turn.on)));
        if matches!(
            turn.kind,
            ChapterKind::Arrived | ChapterKind::LostIt | ChapterKind::Regained
        ) && let Some(club) = club
        {
            return format!("{label} · {club}");
        }
        label
    }

    /// The club standing a dream names, said the way a reader thinks of it.
    fn level_key(standing: f32) -> &'static str {
        if standing >= 0.86 {
            "career_level_top_of_the_game"
        } else if standing >= 0.76 {
            "career_level_big"
        } else if standing >= 0.61 {
            "career_level_strong"
        } else if standing >= 0.44 {
            "career_level_solid"
        } else {
            "career_level_modest"
        }
    }

    fn conviction_key(conviction: f32) -> &'static str {
        if conviction >= 0.7 {
            "career_dream_conviction_sure"
        } else if conviction >= 0.45 {
            "career_dream_conviction_believes"
        } else if conviction >= 0.25 {
            "career_dream_conviction_doubting"
        } else {
            "career_dream_conviction_fading"
        }
    }
}

/// Builds it.
struct CareerPlanCard;

impl CareerPlanCard {
    /// Below this the deadline is too far off to be news.
    const DEADLINE_SHOWN_FROM: f32 = 0.25;

    /// The club's pathway as a fact about him today: a planned loan reads
    /// as a plan while he is still here, and as a loan only once he is away.
    fn pathway_key(player: &Player) -> &'static str {
        match player.pathway_stage() {
            PathwayStage::LoanOut if player.is_on_loan() => "pathway_stage_on_loan",
            stage => stage.as_i18n_key(),
        }
    }

    fn of(player: &Player, today: NaiveDate, i18n: &I18n) -> Option<CareerPlanDto> {
        let plan = player.mind.career.plan?;
        let day = mind::MindClock::day(today);
        Some(CareerPlanDto {
            arc: i18n.t(plan.arc.as_i18n_key()).to_string(),
            stage: i18n.t(plan.stage.as_i18n_key()).to_string(),
            unspoken: !plan.stage.is_asking(),
            deadline: (plan.deadline_pressure(day) >= Self::DEADLINE_SHOWN_FROM).then(|| {
                i18n.t("mind_deadline").replace(
                    "{date}",
                    &mind::MindClock::date(plan.review_on)
                        .format("%d.%m.%Y")
                        .to_string(),
                )
            }),
            band_floor: i18n.t(Self::band_key(plan.band_floor)).to_string(),
            last_verdict: player
                .plan
                .as_ref()
                .and_then(|p| p.last_verdict)
                .map(|verdict| i18n.t(verdict.as_i18n_key()).to_string()),
            pathway: i18n.t(Self::pathway_key(player)).to_string(),
            purpose: player
                .mandate()
                .filter(|mandate| mandate.is_purchase())
                .map(|mandate| i18n.t(mandate.purpose.as_i18n_key()).to_string()),
        })
    }

    /// The lowest level he will drop to, said the way a reader thinks
    /// about it rather than as a number.
    fn band_key(floor: f32) -> &'static str {
        if floor >= 0.85 {
            "career_band_floor_upward"
        } else if floor >= 0.5 {
            "career_band_floor_same_level"
        } else if floor >= 0.0 {
            "career_band_floor_one_level"
        } else {
            "career_band_floor_anywhere"
        }
    }
}

/// One thing a player is currently after, as the profile page shows it.
pub struct MindWantDto {
    /// What he wants.
    pub name: String,
    /// How far along the ladder it has climbed — "shapes every decision",
    /// "has said so", "demanding it".
    pub status: String,
    /// True while nobody has heard him say it. `Latent` and `Active` are
    /// designed to be the silent rungs, and showing them as silent is
    /// what makes the panel worth reading: a manager can see a want
    /// forming a season before it becomes a transfer request.
    pub unspoken: bool,
    /// A date he has privately given it, when he has given one.
    pub deadline: Option<String>,
    /// Something is stopping him acting on it at all.
    pub blocked: Option<String>,
    /// 0..100 — how hard it presses. Orders the list; the status
    /// phrase beside each want is what the reader sees of it.
    pub pressure: u8,
}

/// One conviction he holds about this club, as a sentence.
pub struct MindMemoryDto {
    pub text: String,
    /// True for the ones he is glad about.
    pub warm: bool,
}

/// What a player remembers about the place he is at.
pub struct MindDto {
    pub memories: Vec<MindMemoryDto>,
    /// −100..100, how he feels about this club overall.
    pub sentiment: i8,
    pub sentiment_label: String,
}

/// The two halves of `PlayerMind` that are worth a reader's time: the
/// goal stack, and a club-cued look at memory.
///
/// Deliberately built with `PlayerMind::inspect` rather than `recall` —
/// reading a man's memory on a web page must not rehearse it, or a
/// player who happens to be popular would never forget anything.
struct PlayerMindView;

impl PlayerMindView {
    fn of(
        player: &Player,
        club_id: u32,
        today: NaiveDate,
        i18n: &I18n,
    ) -> (Vec<MindWantDto>, Option<MindDto>) {
        let ctx = player.mind_context(today, Some(club_id).filter(|id| *id != 0));

        let mut wants: Vec<MindWantDto> = player
            .mind
            .goals()
            .live()
            .filter(|goal| goal.kind != mind::GoalKind::None)
            .map(|goal| MindWantDto {
                name: i18n.t(goal.kind.as_i18n_key()).to_string(),
                status: i18n.t(goal.status.as_i18n_key()).to_string(),
                unspoken: matches!(
                    goal.status,
                    mind::GoalStatus::Latent | mind::GoalStatus::Active
                ),
                deadline: (goal.deadline > 0).then(|| {
                    i18n.t("mind_deadline").replace(
                        "{date}",
                        &mind::MindClock::date(goal.deadline)
                            .format("%d.%m.%Y")
                            .to_string(),
                    )
                }),
                blocked: goal
                    .blocked_by
                    .is_blocked()
                    .then(|| i18n.t(goal.blocked_by.as_i18n_key()).to_string()),
                pressure: (goal.pressure() * 100.0).clamp(0.0, 100.0) as u8,
            })
            .collect();
        // Loudest first — the want that is actually driving him leads.
        wants.sort_by_key(|w| Reverse(w.pressure));

        // Club 0 is not a club. Cueing on it would match every episode
        // recorded while he had no club at all and present them as things he
        // remembers about *this* place, which for a free agent is the whole
        // set. He has no "here" to remember.
        let recalled = if club_id == 0 {
            Default::default()
        } else {
            player.mind.inspect(mind::RecallCue::Club(club_id), &ctx)
        };
        let memories: Vec<MindMemoryDto> = recalled
            .facts
            .iter()
            .filter(|fact| fact.claim != mind::FactClaim::None)
            .take(6)
            .map(|fact| MindMemoryDto {
                text: i18n.t(fact.claim.as_i18n_key()).to_string(),
                warm: fact.claim.valence() >= 0.0,
            })
            .collect();

        let sentiment = recalled.sentiment();
        let sentiment_label = if sentiment > 0.35 {
            "mind_sentiment_fond"
        } else if sentiment > 0.1 {
            "mind_sentiment_warm"
        } else if sentiment < -0.35 {
            "mind_sentiment_bitter"
        } else if sentiment < -0.1 {
            "mind_sentiment_cool"
        } else {
            "mind_sentiment_neutral"
        };

        let mind = (!memories.is_empty()).then(|| MindDto {
            memories,
            sentiment: (sentiment * 100.0).clamp(-100.0, 100.0) as i8,
            sentiment_label: i18n.t(sentiment_label).to_string(),
        });

        (wants, mind)
    }
}

#[cfg(test)]
mod pathway_view_tests {
    use super::*;
    use core::club::player::builder::PlayerBuilder;
    use core::shared::fullname::FullName;
    use core::{
        PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills,
    };

    #[test]
    fn a_planned_loan_reads_as_a_plan_until_he_is_away() {
        let today = NaiveDate::from_ymd_opt(2031, 11, 1).unwrap();
        let mut player = PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("Seb".to_string(), "Nava".to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2008, 5, 19).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::Goalkeeper,
                    level: 18,
                }],
            })
            .player_attributes(PlayerAttributes::default())
            .build()
            .unwrap();
        player.on_pathway_advanced(1, PathwayStage::LoanOut, 90, today);
        assert_eq!(
            CareerPlanCard::pathway_key(&player),
            "pathway_stage_loan_out"
        );

        player.contract_loan = Some(PlayerClubContract::new_loan(
            10_000,
            NaiveDate::from_ymd_opt(2032, 6, 30).unwrap(),
            1,
            10,
            2,
        ));
        assert_eq!(
            CareerPlanCard::pathway_key(&player),
            "pathway_stage_on_loan"
        );
    }
}

#[cfg(test)]
mod career_anchors_card_tests {
    use super::*;
    use crate::I18nManager;
    use crate::shared::performance_fixture::PerformanceFixture;
    use chrono::NaiveTime;
    use core::club::ClubAcademy;
    use core::club::player::mind::{
        CareerAnchors, CareerChapter, CareerDream, CareerSummit, ChapterKind, DreamKind, MindClock,
    };
    use core::competitions::global::GlobalCompetitions;
    use core::continent::Continent;
    use core::league::LeagueCollection;
    use core::shared::Location;
    use core::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, PlayerClubContract,
        PlayerCollection, PlayerPositionType, StaffCollection, TeamCollection, TeamReputation,
        TrainingSchedule,
    };
    use std::env::var;
    use std::fs::create_dir_all;
    use std::path::Path;
    use std::sync::LazyLock;

    const REAL: u32 = 7;

    fn i18n(lang: &str) -> I18n {
        static CATALOG: LazyLock<I18nManager> = LazyLock::new(I18nManager::new);
        CATALOG.for_lang(lang)
    }

    fn day(y: i32, m: u32, d: u32) -> u16 {
        MindClock::day(NaiveDate::from_ymd_opt(y, m, d).unwrap())
    }

    fn names() -> CareerNames {
        CareerNames {
            playing_club: Some("Real Madrid".to_string()),
            dream_club: "Real Madrid".to_string(),
            summit_club: "Dortmund".to_string(),
            summit_division: "Bundesliga".to_string(),
            country: "Spain".to_string(),
        }
    }

    fn dream(kind: DreamKind) -> CareerDream {
        CareerDream {
            kind,
            target_standing: 0.9,
            target_club: REAL,
            conviction: 0.8,
            arrived: false,
            arrived_on: 0,
            last_there_on: day(2030, 1, 1),
            formed_on: day(2030, 1, 1),
            reviewed_on: day(2030, 1, 1),
            windows_missed: 0,
            standing_at_review: 0.6,
        }
    }

    fn holding(kind: DreamKind) -> CareerAnchors {
        let mut anchors = CareerAnchors::default();
        anchors.dream = Some(dream(kind));
        anchors
    }

    fn with_summit(mut anchors: CareerAnchors) -> CareerAnchors {
        anchors.summit = Some(CareerSummit {
            league_reputation: 8_750,
            club_id: 9,
            club_standing: 0.88,
            reached_on: day(2031, 3, 2),
            last_regular_on: day(2032, 3, 2),
            level_then: 150,
        });
        anchors
    }

    fn card(anchors: &CareerAnchors, retired: bool, lang: &str) -> CareerAnchorsDto {
        preview(anchors, retired, &names(), lang).expect("a card")
    }

    fn preview(
        anchors: &CareerAnchors,
        retired: bool,
        names: &CareerNames,
        lang: &str,
    ) -> Option<CareerAnchorsDto> {
        let today = day(2034, 6, 1);
        let s = mind::MindSituation {
            club_reputation: 0.94,
            has_club_standing: true,
            ..mind::MindSituation::neutral()
        };
        let assessment = anchors
            .dream
            .map(|d| d.assess(&s, if d.arrived { REAL } else { 0 }, today));
        CareerAnchorsCard::compose(
            anchors,
            retired,
            names,
            &i18n(lang),
            today,
            assessment,
            |_| None,
        )
    }

    #[test]
    fn massalyga_on_25_june_2028_needs_starts_at_juventus() {
        let data = DreamWorld::snapshot();
        let mut player = DreamWorld::prospect();
        let original = player.mind.career.anchors;
        let today = data.date.date();
        let shown = |p: &Player, team, on| {
            PersonalView::build(p, data.team(team), &data, &i18n("en"), on)
                .career_anchors
                .unwrap()
                .dream
                .unwrap()
        };
        let now = shown(&player, 11, today);
        assert_eq!(now.sentence, "Become a first-team regular at Juventus");
        assert_eq!(now.turned, "Target raised on 2 Aug 2027");
        assert_eq!(now.state, "Still reaching for it");
        assert_eq!(now.conviction, "He is sure of it");
        player.happiness.starter_ratio = 1.0;
        assert_eq!(shown(&player, 11, today).sentence, now.sentence);
        player.happiness.appearances_tracked = 0;
        let returned = MindClock::date(day(2027, 1, 28));
        player.contract_loan = Some(PlayerClubContract::new_loan(10_000, returned, 1, 10, 2));
        let away = shown(&player, 20, returned);
        assert_eq!(away.sentence, "To play for a strong club");
        assert_eq!(away.turned, "Dream formed on 1 Aug 2026");
        player.contract_loan = None;
        let back = shown(&player, 10, returned);
        assert_eq!(back.sentence, now.sentence);
        assert_eq!(back.turned, away.turned);
        assert_eq!(original.dream, player.mind.career.anchors.dream);
        assert_eq!(
            original.chapters.as_slice(),
            player.mind.career.anchors.chapters.as_slice()
        );
        assert_eq!(data.date.date(), today);
    }

    struct DreamWorld;

    impl DreamWorld {
        fn prospect() -> Player {
            let mut p = PerformanceFixture::player(55, "Massalyga", PlayerPositionType::Striker);
            p.statistics.played_subs = 10;
            p.happiness.appearances_tracked = 10;
            p.happiness.starter_ratio = 0.0;
            let formed_on = day(2026, 8, 1);
            let reviewed_on = day(2027, 8, 2);
            let kind = DreamKind::ReachTheTop;
            let anchors = &mut p.mind.career.anchors;
            anchors.dream = Some(CareerDream {
                formed_on,
                reviewed_on,
                last_there_on: formed_on,
                target_standing: 0.7,
                target_club: 0,
                ..dream(kind)
            });
            for (event, on) in [
                (ChapterKind::DreamFormed, formed_on),
                (ChapterKind::DreamRaised, reviewed_on),
            ] {
                anchors.tell(CareerChapter {
                    kind: event,
                    dream: kind,
                    on,
                    club_id: 1,
                    league_reputation: 8700,
                });
            }
            p
        }

        fn snapshot() -> SimulatorData {
            let team = |id, club_id, name: &str, tier, rep| {
                Team::builder()
                    .id(id)
                    .league_id(None)
                    .club_id(club_id)
                    .name(name.into())
                    .slug(name.to_lowercase())
                    .team_type(tier)
                    .players(PlayerCollection::new(vec![]))
                    .staffs(StaffCollection::new(vec![]))
                    .reputation(TeamReputation::new(rep, rep, rep))
                    .training_schedule(TrainingSchedule::new(
                        NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                        NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                    ))
                    .build()
                    .unwrap()
            };
            let club = |id, name: &str, teams| {
                Club::new(
                    id,
                    name.into(),
                    Location::new(1),
                    ClubFinances::new(1_000_000, vec![]),
                    ClubAcademy::new(3),
                    ClubStatus::Professional,
                    ClubColors::default(),
                    TeamCollection::new(teams),
                    ClubFacilities::default(),
                )
            };
            let country = |id, code: &str, name: &str, clubs| {
                Country::builder()
                    .id(id)
                    .code(code.into())
                    .slug(name.to_lowercase())
                    .name(name.into())
                    .continent_id(1)
                    .leagues(LeagueCollection::new(vec![]))
                    .clubs(clubs)
                    .build()
                    .unwrap()
            };
            let juve = club(
                1,
                "Juventus",
                vec![
                    team(10, 1, "Juventus", TeamType::Main, 9100),
                    team(11, 1, "Juventus U20", TeamType::U20, 2000),
                ],
            );
            let radom = club(
                2,
                "Radomiak Radom",
                vec![team(20, 2, "Radom", TeamType::Main, 4300)],
            );
            let napoli = club(
                3,
                "Napoli",
                vec![team(30, 3, "Napoli", TeamType::Main, 8100)],
            );
            let italy = country(1, "IT", "Italy", vec![juve, napoli]);
            let poland = country(2, "PL", "Poland", vec![radom]);
            SimulatorData::new(
                MindClock::date(day(2028, 6, 25))
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
                vec![Continent::new(
                    1,
                    "Europe".into(),
                    vec![italy, poland],
                    vec![],
                )],
                GlobalCompetitions::new(vec![]),
            )
        }
    }

    #[test]
    fn a_modest_target_a_named_club_and_service_have_different_next_steps() {
        let data = DreamWorld::snapshot();
        let today = data.date.date();
        let mut p = DreamWorld::prospect();
        let shown = |p: &Player, team| {
            CareerAnchorsCard::of(p, data.team(team), &data, today, &i18n("en"))
                .unwrap()
                .dream
                .unwrap()
                .sentence
        };
        p.mind.career.anchors.dream = Some(CareerDream {
            kind: DreamKind::MakeACareer,
            target_standing: 0.3,
            ..p.mind.career.anchors.dream.unwrap()
        });
        assert_eq!(shown(&p, 10), "Become a first-team regular at Juventus");
        let held = p.mind.career.anchors.dream.as_mut().unwrap();
        held.kind = DreamKind::PlayForHisClub;
        held.target_club = 3;
        assert_eq!(shown(&p, 10), "To play for Napoli");
        assert_eq!(shown(&p, 30), "Become a first-team regular at Napoli");
        p.contract = Some(
            PlayerClubContract::new(100_000, MindClock::date(day(2030, 6, 30)))
                .starting_on(MindClock::date(day(2026, 6, 25))),
        );
        p.happiness.starter_ratio = 0.9;
        assert_eq!(shown(&p, 30), "Keep his first-team place at Napoli");
        p.mind.career.anchors.dream.as_mut().unwrap().kind = DreamKind::BelongHere;
        assert_eq!(shown(&p, 30), "Complete three years of service at Napoli");
        assert_eq!(shown(&p, 10), "Become a long-serving regular at Napoli");
        p.happiness.starter_ratio = 0.1;
        assert_eq!(
            shown(&p, 30),
            "Become a first-team regular and complete three years at Napoli"
        );
    }

    #[test]
    fn a_homecoming_uses_the_localized_country_even_without_starts() {
        let data = DreamWorld::snapshot();
        let mut p = DreamWorld::prospect();
        p.mind.career.anchors.dream.as_mut().unwrap().kind = DreamKind::FinishAtHome;
        let shown = |p: &Player, team, lang| {
            CareerAnchorsCard::of(p, data.team(team), &data, data.date.date(), &i18n(lang)).unwrap()
        };
        let home = shown(&p, 11, "en");
        assert!(home.living);
        assert_eq!(home.dream.unwrap().sentence, "Playing at home in Italy");
        assert!(
            shown(&p, 20, "de")
                .dream
                .unwrap()
                .sentence
                .contains("Italien")
        );
        let away = shown(&p, 20, "en");
        assert!(!away.living);
        assert_eq!(
            away.dream.unwrap().sentence,
            "Return to Italy to finish his career"
        );
        p.country_id = 0;
        assert!(!shown(&p, 11, "en").living);
    }

    #[test]
    fn missing_club_or_standing_cannot_claim_a_current_place() {
        let mut data = DreamWorld::snapshot();
        let mut p = DreamWorld::prospect();
        let held = p.mind.career.anchors.dream.as_mut().unwrap();
        held.arrived = true;
        held.arrived_on = day(2027, 9, 1);
        held.last_there_on = day(2028, 6, 24);
        data.club_mut(1)
            .unwrap()
            .teams
            .main_mut()
            .unwrap()
            .reputation = TeamReputation::new(0, 0, 0);
        for team in [None, data.team(11)] {
            let shown =
                CareerAnchorsCard::of(&p, team, &data, data.date.date(), &i18n("en")).unwrap();
            assert!(!shown.living);
            let dream = shown.dream.unwrap();
            assert_eq!(dream.sentence, "To play for a strong club");
            assert_eq!(dream.state, "Previously fulfilled");
        }
        for lang in ["de", "en", "es", "fr", "ja", "pt", "ru", "tr", "zh"] {
            let tr = i18n(lang);
            let shown = CareerAnchorsCard::of(&p, None, &data, data.date.date(), &tr).unwrap();
            let state = shown.dream.unwrap().state;
            assert_eq!(state, tr.t("career_dream_state_achieved"));
            assert!(!state.contains("career_") && !state.contains('{'));
        }
        p.mind.career.anchors.dream = None;
        assert!(CareerAnchorsCard::of(&p, None, &data, data.date.date(), &i18n("en")).is_none());
    }

    #[test]
    fn the_card_reflects_loss_and_recovery_without_rewriting_the_first_arrival() {
        let data = DreamWorld::snapshot();
        let mut p = DreamWorld::prospect();
        let today = data.date.date();
        let first = day(2027, 9, 4);
        let held = p.mind.career.anchors.dream.as_mut().unwrap();
        held.arrived_on = first;
        held.arrived = false;
        p.mind.career.anchors.tell(CareerChapter {
            kind: ChapterKind::LostIt,
            dream: DreamKind::ReachTheTop,
            club_id: 1,
            on: day(2028, 5, 1),
            league_reputation: 8700,
        });
        let shown = |p: &Player| {
            CareerAnchorsCard::of(p, data.team(10), &data, today, &i18n("en")).unwrap()
        };
        let lost = shown(&p).dream.unwrap();
        assert_eq!(lost.sentence, "Regain his first-team place at Juventus");
        assert_eq!(lost.turned, "Lost his place on 1 May 2028 · Juventus");
        p.happiness.starter_ratio = 0.8;
        let mut s = p.mind_situation(today, 1, "");
        s.set_senior_reputation(9100);
        p.mind.tick_with(&p.mind_context(today, Some(1)), &s);
        let back = shown(&p);
        assert!(back.living);
        let regained = back.dream.unwrap();
        assert_eq!(regained.sentence, "Keep his first-team place at Juventus");
        assert_eq!(
            regained.turned,
            "Dream fulfilled again on 25 Jun 2028 · Juventus"
        );
        assert_eq!(p.mind.career.anchors.dream.unwrap().arrived_on, first);
    }

    #[test]
    fn napoli_departure_agrees_with_events_on_16_june_2028() {
        use crate::EventI18nManager;
        use crate::player::events::{PlayerEventFeed, PlayerEventsCounter};
        use mind::SpellChange;
        let data = DreamWorld::snapshot();
        let mut p = DreamWorld::prospect();
        let first = day(2027, 9, 4);
        let departed = MindClock::date(day(2028, 6, 16));
        let held = p.mind.career.anchors.dream.as_mut().unwrap();
        held.arrived = true;
        held.arrived_on = first;
        held.last_there_on = day(2028, 6, 12);
        p.mind.career.anchors.tell(CareerChapter {
            kind: ChapterKind::Arrived,
            dream: DreamKind::ReachTheTop,
            club_id: 3,
            on: first,
            league_reputation: 8700,
        });
        p.on_spell_change(
            SpellChange::transfer(3, true).with_playing_move(3, 8700, 1, 1),
            1,
            departed,
        );
        p.decision_history.add_move(
            departed,
            "Napoli",
            "Juventus",
            100_000.0,
            "dec_transfer_completed",
        );
        let monday = MindClock::date(day(2028, 6, 19));
        let mut s = p.mind_situation(monday, 1, "");
        s.set_senior_reputation(9100);
        p.mind.tick_with(&p.mind_context(monday, Some(1)), &s);
        let catalog = I18nManager::new();
        let events = EventI18nManager::new(&catalog);
        for lang in ["en", "fr", "ja"] {
            let tr = catalog.for_lang(lang);
            let shown = CareerAnchorsCard::of(&p, data.team(10), &data, data.date.date(), &tr)
                .unwrap()
                .dream
                .unwrap();
            assert!(shown.sentence.contains("Juventus"));
            assert!(shown.turned.contains("Napoli"));
            assert!(shown.turned.contains(&tr.format_date(departed)));
            let feed = PlayerEventFeed::build(&p, &tr, &events.for_lang(lang), &data, lang, None);
            assert_eq!(feed.len(), PlayerEventsCounter::count(&p));
            assert!(
                feed.windows(2)
                    .all(|pair| pair[0].days_ago <= pair[1].days_ago)
            );
            let chapters: Vec<_> = feed.iter().filter(|e| e.is_chapter).collect();
            assert_eq!(chapters.len(), 4);
            let loss = chapters[0];
            assert!(loss.is_negative && loss.is_big);
            assert_eq!(loss.time_ago_label, tr.format_date(departed));
            assert!(loss.description.contains("Napoli") && !loss.description.contains("Juventus"));
            assert!(chapters[1].is_positive && chapters[1].is_big);
            assert_eq!(
                chapters[1].time_ago_label,
                tr.format_date(MindClock::date(first))
            );
            assert!(chapters[2].is_positive && !chapters[2].is_big);
            assert_eq!(
                chapters[2].time_ago_label,
                tr.format_date(MindClock::date(day(2027, 8, 2)))
            );
            assert!(feed.iter().any(|e| {
                e.is_decision
                    && e.movement
                        .as_deref()
                        .is_some_and(|m| m.contains("Juventus"))
            }));
        }
    }

    #[test]
    fn replacing_a_dream_dates_both_events_separately() {
        let mut anchors = holding(DreamKind::MakeACareer);
        for (kind, dream, on) in [
            (
                ChapterKind::DreamLetGo,
                DreamKind::ReachTheTop,
                day(2030, 1, 1),
            ),
            (
                ChapterKind::DreamFormed,
                DreamKind::MakeACareer,
                day(2030, 1, 1),
            ),
            (
                ChapterKind::NewSummit,
                DreamKind::MakeACareer,
                day(2032, 8, 1),
            ),
        ] {
            anchors.tell(CareerChapter {
                kind,
                dream,
                on,
                ..CareerChapter::default()
            });
        }
        anchors.dream.as_mut().unwrap().reviewed_on = day(2031, 1, 2);
        let shown = card(&anchors, false, "en");
        assert_eq!(shown.dream.unwrap().turned, "Dream formed on 1 Jan 2030");
        assert_eq!(
            shown.given_up.unwrap(),
            "He gave up on reaching the top on 1 Jan 2030"
        );
    }

    #[test]
    fn his_dream_is_shown_in_words() {
        let shown = card(&holding(DreamKind::PlayForHisClub), false, "en");
        let dream = shown.dream.expect("a dream");
        assert_eq!(dream.sentence, "To play for Real Madrid");
        assert_eq!(dream.state, "Still reaching for it");
        assert_eq!(dream.conviction, "He is sure of it");
        assert_eq!(dream.turned, "Dream formed on 1 Jan 2030");

        let reaching = card(&holding(DreamKind::ReachTheTop), false, "en")
            .dream
            .expect("a dream");
        assert!(
            reaching.sentence.contains("biggest clubs"),
            "it names the level: {}",
            reaching.sentence
        );
    }

    #[test]
    fn its_state_says_alive_lived_or_given_up_with_the_date_it_turned() {
        let mut anchors = holding(DreamKind::ReachTheTop);
        anchors.dream.as_mut().unwrap().arrived = true;
        anchors.dream.as_mut().unwrap().arrived_on = day(2032, 8, 1);
        anchors.tell(CareerChapter {
            kind: ChapterKind::Arrived,
            dream: DreamKind::ReachTheTop,
            on: day(2032, 8, 1),
            club_id: REAL,
            league_reputation: 9_500,
        });
        let lived = card(&anchors, false, "en");
        assert!(lived.living);
        let dream = lived.dream.expect("a dream");
        assert_eq!(dream.state, "Living it");
        assert_eq!(dream.turned, "Dream fulfilled on 1 Aug 2032");

        anchors.tell(CareerChapter {
            kind: ChapterKind::DreamLetGo,
            dream: DreamKind::PlayForHisClub,
            on: day(2028, 7, 1),
            club_id: REAL,
            league_reputation: 9_500,
        });
        let given_up = card(&anchors, false, "en").given_up.expect("given up");
        assert!(given_up.contains("1 Jul 2028"), "{given_up}");
    }

    #[test]
    fn his_summit_is_shown() {
        let summit = card(&with_summit(holding(DreamKind::MakeACareer)), false, "en")
            .summit
            .expect("a summit");
        assert!(summit.contains("Bundesliga"), "{summit}");
        assert!(summit.contains("Dortmund"), "{summit}");
        assert!(summit.contains("2 Mar 2031"), "{summit}");
    }

    #[test]
    fn a_man_never_a_regular_shows_no_summit() {
        assert!(
            card(&holding(DreamKind::MakeACareer), false, "en")
                .summit
                .is_none()
        );
    }

    #[test]
    fn a_man_with_nothing_to_say_has_no_card() {
        assert!(preview(&CareerAnchors::default(), false, &names(), "en").is_none());
    }

    #[test]
    fn a_retired_players_page_tells_how_it_ended() {
        let mut anchors = with_summit(holding(DreamKind::ReachTheTop));
        let never = card(&anchors, true, "en");
        assert!(never.dream.is_none(), "it is over, so no dream is live");
        assert!(never.ending.expect("how it ended").starts_with("He never"));
        assert!(never.summit.is_some());

        anchors.dream.as_mut().unwrap().arrived_on = day(2032, 8, 1);
        let lived = card(&anchors, true, "en");
        assert!(lived.ending.expect("how it ended").starts_with("He lived"));
        assert!(!lived.living, "not any more");
    }

    /// The card as a reader meets it, one page per kind of man, with names
    /// long enough to test the layout:
    ///
    /// ```text
    /// PERSONAL_PREVIEW_DIR=<dir> cargo test -p web --lib career_anchors_preview -- --ignored
    /// ```
    #[test]
    #[ignore]
    fn career_anchors_preview() {
        let Ok(dir) = var("PERSONAL_PREVIEW_DIR") else {
            return;
        };
        create_dir_all(&dir).expect("preview dir");
        let long_names = CareerNames {
            playing_club: Some("Borussia Mönchengladbach".to_string()),
            dream_club: "Borussia Mönchengladbach".to_string(),
            summit_club: "Olympique Gymnaste Club de Nice Côte d’Azur".to_string(),
            summit_division: "Campeonato Brasileiro Série A".to_string(),
            country: "Bosnia and Herzegovina".to_string(),
        };

        let mut star = with_summit(holding(DreamKind::ReachTheTop));
        let held = star.dream.as_mut().unwrap();
        held.arrived = true;
        held.arrived_on = day(2032, 8, 1);
        held.conviction = 0.95;

        let mut prospect = holding(DreamKind::ReachTheTop);
        prospect.dream.as_mut().unwrap().target_standing = 0.7;
        prospect.tell(CareerChapter {
            kind: ChapterKind::DreamLetGo,
            dream: DreamKind::PlayForHisClub,
            on: day(2031, 7, 1),
            club_id: REAL,
            league_reputation: 5_000,
        });

        let mut journeyman = with_summit(holding(DreamKind::MakeACareer));
        let held = journeyman.dream.as_mut().unwrap();
        held.target_standing = 0.3;
        held.conviction = 0.3;

        let mut retired = with_summit(holding(DreamKind::FinishAtHome));
        retired.dream.as_mut().unwrap().arrived_on = day(2033, 7, 1);

        for lang in ["en", "ja"] {
            for (name, anchors, is_retired) in [
                ("star", &star, false),
                ("prospect", &prospect, false),
                ("journeyman", &journeyman, false),
                ("retired", &retired, true),
            ] {
                let mut page = page_tests::Fixture::template();
                page.career_anchors = preview(anchors, is_retired, &long_names, lang);
                page.i18n = i18n(lang);
                page_tests::Fixture::write_preview(
                    page,
                    &Path::new(&dir).join(format!("{name}-{lang}.html")),
                );
            }
        }
    }

    fn progress_sentences(tr: &I18n) {
        use mind::DreamDestination::{Met, Unknown, Unmet};
        use mind::DreamKind::{BelongHere, FinishAtHome, PlayForHisClub, ReachTheTop};
        use mind::DreamState::{Alive, Arrived, WantsItBack};
        let mut names = names();
        names.dream_club = tr.t("career_place_chosen_club").to_string();
        for (kind, destination, state, needs_starts, needs_service, place) in [
            (ReachTheTop, Met, Alive, true, false, "Real Madrid"),
            (ReachTheTop, Met, Arrived, false, false, "Real Madrid"),
            (ReachTheTop, Met, WantsItBack, true, false, "Real Madrid"),
            (BelongHere, Met, Alive, true, true, "Real Madrid"),
            (BelongHere, Met, Alive, false, true, "Real Madrid"),
            (FinishAtHome, Met, Arrived, false, false, "Spain"),
            (FinishAtHome, Unmet, Alive, false, false, "Spain"),
            (
                PlayForHisClub,
                Unknown,
                Alive,
                true,
                false,
                names.dream_club.as_str(),
            ),
        ] {
            let progress = mind::DreamAssessment {
                destination,
                needs_starts,
                needs_service,
                state,
            };
            let line = CareerAnchorsCard::sentence(&dream(kind), progress, &names, tr);
            assert!(
                line.contains(place) && !line.contains("career_") && !line.contains('{'),
                "{line}"
            );
        }
    }

    fn turns(tr: &I18n) {
        use ChapterKind::{Arrived, DreamFormed, DreamLowered, DreamRaised, LostIt, Regained};
        let on = day(2027, 8, 2);
        let date = tr.format_date(MindClock::date(on));
        for kind in [
            DreamFormed,
            DreamRaised,
            DreamLowered,
            Arrived,
            LostIt,
            Regained,
        ] {
            for dream in [DreamKind::ReachTheTop, DreamKind::FinishAtHome] {
                let turn = CareerChapter {
                    kind,
                    dream,
                    on,
                    ..CareerChapter::default()
                };
                let line = CareerAnchorsCard::turn(turn, Some("Club".into()), tr);
                assert!(
                    line.contains(&date) && !line.contains("career_") && !line.contains('{'),
                    "{line}"
                );
            }
        }
    }

    #[test]
    fn every_line_reads_in_every_language() {
        for lang in ["de", "en", "es", "fr", "ja", "pt", "ru", "tr", "zh"] {
            let tr = i18n(lang);
            progress_sentences(&tr);
            turns(&tr);
            for kind in DreamKind::ALL {
                for standing in [0.9, 0.8, 0.7, 0.5, 0.2] {
                    for conviction in [0.9, 0.5, 0.3, 0.1] {
                        let mut anchors = with_summit(holding(kind));
                        let held = anchors.dream.as_mut().unwrap();
                        held.target_standing = standing;
                        held.conviction = conviction;
                        anchors.tell(CareerChapter {
                            kind: ChapterKind::DreamLetGo,
                            dream: kind,
                            on: day(2028, 7, 1),
                            club_id: REAL,
                            league_reputation: 9_500,
                        });
                        let live = card(&anchors, false, lang);
                        let over = card(&anchors, true, lang);
                        let dream = live.dream.expect("a dream");
                        for line in [
                            dream.sentence,
                            dream.state,
                            dream.conviction,
                            dream.turned,
                            live.given_up.expect("given up"),
                            live.summit.expect("a summit"),
                            over.ending.expect("how it ended"),
                        ] {
                            assert!(
                                !line.contains("career_") && !line.contains('{'),
                                "{lang}: {line}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;
    use std::collections::HashMap;
    use std::env::var;
    use std::fs::create_dir_all;
    use std::fs::read_to_string;
    use std::fs::write;
    use std::path::Path;

    /// Matías Daniele's page as it stood in June 2034: every block of
    /// the layout populated, including the branches a settled player
    /// never shows.
    pub(super) struct Fixture;

    impl Fixture {
        fn i18n() -> I18n {
            let raw = read_to_string("assets/i18n/en.json").expect("en bundle");
            let map: HashMap<String, String> =
                serde_json::from_str(&raw).expect("en bundle is a flat map");
            I18n::for_test(map)
        }

        fn want(name: &str, status: &str, pressure: u8, unspoken: bool) -> MindWantDto {
            MindWantDto {
                name: name.to_string(),
                status: status.to_string(),
                unspoken,
                deadline: None,
                blocked: None,
                pressure,
            }
        }

        pub(super) fn template() -> PlayerPersonalTemplate {
            let i18n = Self::i18n();
            let (weighing, lifting) = HappinessLedger::split(
                &[
                    ("factor_playing_time", -7.0),
                    ("factor_salary", 7.0),
                    ("factor_manager", -3.0),
                    ("factor_ambition_fit", 0.2),
                    ("factor_injury", 0.0),
                    ("factor_role_clarity", 3.0),
                    ("factor_coach_credibility", -2.0),
                    ("factor_dressing_room_status", -3.0),
                    ("factor_club_fit", 2.0),
                    ("factor_pressure_load", -0.3),
                    ("factor_promise_trust", -6.0),
                ],
                &i18n,
            );
            let mut wants = vec![
                Self::want("To be paid what he is worth", "Demanding it", 72, false),
                Self::want("To go home", "Has said so", 58, false),
                Self::want("A settled future", "Shapes every decision", 47, true),
                Self::want("To learn the language", "Has said so", 41, false),
                Self::want("Out, anywhere", "Shapes every decision", 22, true),
                Self::want("First-team football", "Shapes every decision", 18, true),
                Self::want("His place back", "Beginning to feel it", 6, true),
            ];
            wants[0].blocked = Some("He has only just arrived".to_string());
            wants[1].deadline = Some("Has given it until 01.09.2034".to_string());

            PlayerPersonalTemplate {
                css_version: "test",
                computer_name: "test",
                cpu_brand: "test",
                cores_count: 1,
                title: "Matías Daniele".to_string(),
                sub_title_prefix: "GK".to_string(),
                sub_title_suffix: String::new(),
                sub_title: "AC Milan".to_string(),
                sub_title_link: "/en/teams/ac-milan".to_string(),
                sub_title_flag: None,
                header_color: "#c8102e".to_string(),
                foreground_color: "#ffffff".to_string(),
                menu_sections: Vec::new(),
                lang: "en".to_string(),
                active_tab: "personal",
                player_id: 2000200423,
                player_slug: "2000200423-matias-daniele".to_string(),
                club_id: 1,
                is_on_loan: false,
                is_injured: false,
                is_unhappy: true,
                is_force_match_selection: false,
                watch_key: String::new(),
                events_count: 133,
                interested_clubs_count: 2,
                awards_count: 1,
                news_count: 8,
                personality: PersonalityRadar::plot([2, 3, 19, 18, 19, 6, 3, 2]),
                morale: MoraleScale::read(14.0, &weighing, &lifting, &i18n),
                weighing,
                lifting,
                concerns: vec![
                    i18n.t("concern_unhappy").to_string(),
                    i18n.t("concern_transfer_request").to_string(),
                ],
                behaviour: i18n.t("behaviour_good").to_string(),
                career_anchors: Some(CareerAnchorsDto {
                    dream: Some(CareerDreamDto {
                        sentence: "To play for one of the very biggest clubs in the world"
                            .to_string(),
                        state: i18n.t("career_dream_state_alive").to_string(),
                        conviction: i18n.t("career_dream_conviction_believes").to_string(),
                        turned: "Dream fulfilled on 1 Jul 2031".to_string(),
                    }),
                    given_up: None,
                    summit: Some(
                        "His summit: a regular in the Bundesliga with Dortmund, reached on \
                         02.03.2031"
                            .to_string(),
                    ),
                    ending: None,
                    living: false,
                }),
                aims: Vec::new(),
                career_plan: Some(CareerPlanDto {
                    arc: i18n.t("career_arc_step_down_to_play").to_string(),
                    stage: i18n.t("plan_stage_asking").to_string(),
                    unspoken: false,
                    deadline: Some("Has given it until 01.09.2034".to_string()),
                    band_floor: i18n.t("career_band_floor_one_level").to_string(),
                    last_verdict: Some(i18n.t("loan_verdict_steady").to_string()),
                    pathway: i18n.t("pathway_stage_reassess").to_string(),
                    purpose: None,
                }),
                manager_relationship: Some(ManagerRelationshipDto {
                    manager_name: "Riccardo Greco".to_string(),
                    bond: Some(ManagerBondDto {
                        label: i18n.t("rel_neutral").to_string(),
                        tone: "",
                        trust: 100,
                        respect: 40,
                    }),
                }),
                favorite_clubs: vec![FavoriteClubDto {
                    name: "Belgrano".to_string(),
                    slug: "belgrano".to_string(),
                }],
                player_info: PlayerInfoDto {
                    age: 30,
                    birth_date: "2 Jan 2004".to_string(),
                    preferred_foot: i18n.t("foot_right").to_string(),
                    leadership: 10,
                    determination: 11,
                    work_rate: 7,
                    condition: 91,
                    fitness: 100,
                    squad_status: i18n.t("squad_backup_player").to_string(),
                    salary: "3.1M per year".to_string(),
                    contract_expiry: "16 Jun 2035".to_string(),
                    international_apps: 12,
                    international_goals: 3,
                    languages: vec![
                        PlayerLanguageDto {
                            name: "Spanish".to_string(),
                            level: i18n.t("lang_level_native").to_string(),
                        },
                        PlayerLanguageDto {
                            name: "Italian".to_string(),
                            level: i18n.t("lang_level_basic").to_string(),
                        },
                    ],
                },
                reputation: ReputationDto {
                    rows: vec![
                        ReputationLadder::row("rep_current", 4500, &i18n),
                        ReputationLadder::row("rep_home", 4700, &i18n),
                        ReputationLadder::row("rep_world", 1800, &i18n),
                    ],
                },
                wants,
                mind: Some(MindDto {
                    memories: vec![MindMemoryDto {
                        text: "He won everything here".to_string(),
                        warm: true,
                    }],
                    sentiment: 40,
                    sentiment_label: i18n.t("mind_sentiment_fond").to_string(),
                }),
                i18n,
            }
        }
    }

    /// Nothing listed is labelled "Neutral": the cut-off for listing a
    /// factor is the same band `FactorSentiment` calls neutral.
    #[test]
    fn a_listed_factor_is_never_a_neutral_one() {
        let i18n = Fixture::i18n();
        let neutral = i18n.t("factor_neutral").to_string();

        for tenth in -20_i32..=20 {
            let value = tenth as f32 / 10.0;
            let (weighing, lifting) = HappinessLedger::split(&[("factor_salary", value)], &i18n);
            for row in weighing.iter().chain(lifting.iter()) {
                assert_ne!(row.label, neutral, "at {value}");
            }
        }
    }

    /// Each column is read strongest first, and a factor that says
    /// nothing is on neither.
    #[test]
    fn each_column_leads_with_its_strongest_and_drops_the_silent() {
        let i18n = Fixture::i18n();
        let (weighing, lifting) = HappinessLedger::split(
            &[
                ("factor_salary", 7.0),
                ("factor_injury", 0.8),
                ("factor_playing_time", -7.0),
                ("factor_manager", -3.0),
                ("factor_club_fit", 2.0),
            ],
            &i18n,
        );

        assert_eq!(
            weighing.iter().map(|r| r.value).collect::<Vec<_>>(),
            vec![-7, -3]
        );
        assert_eq!(
            lifting.iter().map(|r| r.value).collect::<Vec<_>>(),
            vec![7, 2]
        );
        assert_eq!(weighing[0].name, "Playing Time");
    }

    /// The column a factor is in carries its sign, so the whole track
    /// is available to show how strongly it pulls.
    #[test]
    fn a_full_strength_factor_fills_the_track_and_no_further() {
        assert_eq!(HappinessLedger::bar(7.0), 70);
        assert_eq!(HappinessLedger::bar(-10.0), 100);
        assert_eq!(HappinessLedger::bar(-14.0), 100);
        assert_eq!(HappinessLedger::bar(0.0), 0);
    }

    /// The bar carries its own legend: the band the morale word came
    /// from is the one lit under the track.
    #[test]
    fn the_scale_lights_the_band_the_word_came_from() {
        let i18n = Fixture::i18n();
        for (morale, word) in [
            (0.0, "Very Poor"),
            (24.9, "Very Poor"),
            (25.0, "Poor"),
            (50.0, "Okay"),
            (65.0, "Good"),
            (100.0, "Superb"),
        ] {
            let scale = MoraleScale::read(morale, &[], &[], &i18n);
            assert_eq!(scale.label, word, "at {morale}");
            let lit: Vec<&str> = scale
                .bands
                .iter()
                .filter(|b| b.active)
                .map(|b| b.label.as_str())
                .collect();
            assert_eq!(lit, vec![word], "at {morale}");
        }
    }

    /// The verdict reads the balance of the two columns, and says so
    /// even when both are empty — which is every player on day one.
    #[test]
    fn the_verdict_reads_the_balance_of_the_ledger() {
        let i18n = Fixture::i18n();
        let rows = |factors: &[(&str, f32)]| HappinessLedger::split(factors, &i18n);

        let (none_w, none_l) = rows(&[]);
        assert_eq!(
            MoraleVerdict::summary(&none_w, &none_l, &i18n),
            i18n.t("morale_summary_none")
        );

        let (w, l) = rows(&[("factor_salary", 6.0)]);
        assert_eq!(
            MoraleVerdict::summary(&w, &l, &i18n),
            i18n.t("morale_summary_all_good")
        );

        let (w, l) = rows(&[("factor_playing_time", -6.0)]);
        assert_eq!(
            MoraleVerdict::summary(&w, &l, &i18n),
            i18n.t("morale_summary_all_bad")
        );

        let (w, l) = rows(&[("factor_playing_time", -8.0), ("factor_salary", 1.5)]);
        assert_eq!(
            MoraleVerdict::summary(&w, &l, &i18n),
            i18n.t("morale_summary_mostly_bad")
        );

        let (w, l) = rows(&[("factor_playing_time", -4.0), ("factor_salary", 5.0)]);
        assert_eq!(
            MoraleVerdict::summary(&w, &l, &i18n),
            i18n.t("morale_summary_mixed")
        );
    }

    /// Three reputations, one six-slot meter: the fill stops on the seam
    /// of the tier the word names, and the top tier fills the track.
    #[test]
    fn the_reputation_meter_fills_to_the_tier_reached() {
        let i18n = Fixture::i18n();
        for (value, fill, word) in [
            (0_i16, 17, "Unknown"),
            (500, 33, "Local"),
            (2000, 50, "Regional"),
            (4500, 67, "National"),
            (6000, 83, "Continental"),
            (9000, 100, "World Class"),
        ] {
            let row = ReputationLadder::row("rep_world", value, &i18n);
            assert_eq!(row.fill, fill, "at {value}");
            assert_eq!(row.label, word);
        }
    }

    /// Every fill lands on a seam the stylesheet actually draws.
    #[test]
    fn every_fill_lands_on_a_drawn_seam() {
        let seams = [17, 33, 50, 67, 83, 100];
        for reached in 1..=6 {
            assert!(seams.contains(&ReputationLadder::fill(reached)));
        }
    }

    /// Every block of the page renders from the fixture — the flags,
    /// the named bands, both halves of the ledger, the wants with their
    /// tag, and the club column — and each ledger column opens on its
    /// strongest factor.
    #[test]
    fn every_block_of_the_page_renders() {
        let html = Fixture::template().render().expect("render");

        for marker in [
            "fm-mh-flag\"",
            "fm-mh-summary",
            "fm-mh-band is-active",
            "fm-mh-row-fill is-neg",
            "fm-mh-row-fill is-pos",
            "fm-mh-row-fill is-level",
            "fm-mh-dream",
            "fm-mh-want is-unspoken",
            "fm-mh-want-tag",
            "fm-mh-want-note is-blocked",
            "fm-mh-manager-name",
            "fm-mh-memories",
            "fm-pp-rep-fill",
            "fm-pp-trait-val td_10",
            "fm-radar-val",
        ] {
            assert!(html.contains(marker), "missing {marker}");
        }

        let at = |needle: &str| {
            html.find(needle)
                .unwrap_or_else(|| panic!("missing {needle}"))
        };

        assert!(at("Playing Time") < at("Promise Trust"));
        assert!(at("Salary Satisfaction") < at("Role Clarity"));
        assert!(at("Promise Trust") < at("Salary Satisfaction"));
    }

    /// Writes a self-contained copy of the page so the layout can be
    /// looked at in a browser without starting the server:
    ///
    /// ```text
    /// PERSONAL_PREVIEW_DIR=<dir> cargo test -p web --lib player_personal_preview -- --ignored
    /// ```
    #[test]
    #[ignore]
    fn player_personal_preview() {
        let Ok(dir) = var("PERSONAL_PREVIEW_DIR") else {
            return;
        };
        create_dir_all(&dir).expect("preview dir");
        Fixture::write_preview(
            Fixture::template(),
            &Path::new(&dir).join("player-personal.html"),
        );
    }

    impl Fixture {
        pub(super) fn write_preview(template: PlayerPersonalTemplate, path: &Path) {
            let page = template.render().expect("render");

            // The rendered page links assets by absolute URL, which a
            // `file://` load cannot resolve — inline the two stylesheets the
            // layout actually depends on and drop the rest.
            let bootstrap =
                read_to_string("assets/static/css/bootstrap.min.css").expect("bootstrap");
            let style = read_to_string("assets/static/css/style.css").expect("stylesheet");

            let mut html = page;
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

            write(path, html).expect("write preview");
        }
    }
}
