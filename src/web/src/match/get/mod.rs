use crate::face::FACE_VERSION;
use core::league::League;
use core::r#match::ChanceDetail;
use core::r#match::Score;
use core::r#match::SubstitutionInfo;
use shared::field::FieldStyle;
pub mod routes;
#[cfg(test)]
mod tests;

use crate::face::skin::CountrySkin;
use crate::leagues::address::LeagueAddress;
use crate::shared::default_handler::{
    COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION, MATCH_RENDER_HOST_VERSION,
    MATCH_RENDER_WORKER_VERSION, MATCH_VIEWER_AVAILABLE, MATCH_VIEWER_BYTES, MATCH_VIEWER_VERSION,
    MATCH_VIEWER_WORKER_VERSION,
};
use crate::views::{self, MenuSection};
use crate::{ApiError, ApiResult, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use core::MatchRuntime;
use core::NationalTeamLevel;
use core::SimulatorData;
use core::r#match::MatchStatisticType;
use core::r#match::{FieldSquad, MatchResult, MatchResultRaw};
use core::{MatchTacticType, Player, PlayerFieldPositionGroup, PlayerPositionType, Tactics};
use serde::{Deserialize, Serialize};
use shared::Appearance;

#[derive(Deserialize)]
pub struct MatchGetRequest {
    pub lang: String,
    pub match_id: String,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "match/get/index.html")]
pub struct MatchGetTemplate {
    pub css_version: &'static str,
    pub computer_name: &'static str,
    pub cpu_brand: &'static str,
    pub cores_count: usize,
    /// The browser tab and the page's hidden heading. The header itself shows
    /// the scoreboard instead of a title, so this template overrides
    /// `header_title` and carries none of the layout's sub-title fields.
    pub title: String,
    pub header_color: String,
    pub foreground_color: String,
    pub menu_sections: Vec<MenuSection>,
    pub i18n: I18n,
    pub lang: String,
    pub competition_name: String,
    /// Empty for a match that belongs to no page of its own.
    pub competition_url: String,
    pub home_team_name: String,
    pub home_team_url: String,
    pub home_goals: u8,
    pub home_goal_events: Vec<GoalEventDisplay>,
    pub home_squad_main: Vec<MatchPlayer>,
    pub home_squad_subs: Vec<MatchPlayer>,
    pub away_team_name: String,
    pub away_team_url: String,
    pub away_goals: u8,
    pub away_goal_events: Vec<GoalEventDisplay>,
    pub away_squad_main: Vec<MatchPlayer>,
    pub away_squad_subs: Vec<MatchPlayer>,
    /// Everything the WebAssembly viewer needs, as a JSON literal the page
    /// hands straight to `MatchViewer.start`.
    pub viewer_config_json: String,
    pub match_viewer_available: bool,
    pub match_viewer_version: &'static str,
    pub match_viewer_worker_version: &'static str,
    pub match_render_worker_version: &'static str,
    pub match_render_host_version: &'static str,
    /// What the viewer's wasm inflates to, so the loading bar can be drawn
    /// against a real total. The browser reports `Content-Length` for the
    /// COMPRESSED transfer and hands the script the inflated bytes, so a bar
    /// drawn from the response alone finishes a fifth of the way in.
    pub match_viewer_bytes: u64,
    pub player_of_the_match_id: u32,
    pub player_of_the_match_slug: Option<String>,
    pub player_of_the_match_name: String,
    pub match_recordings_enabled: bool,
}

pub struct GoalEventDisplay {
    pub player_slug: Option<String>,
    pub player_name: String,
    pub minute: u32,
    pub is_auto_goal: bool,
}

pub struct MatchPlayer {
    pub slug: Option<String>,
    pub last_name: String,
    pub position: String,
    pub sub_minute: Option<u32>,
    pub subbed_off_minute: Option<u32>,
    pub is_player_of_the_match: bool,
    pub rating: String,
    pub rating_tier: &'static str,
}

/// Mirror of `match_viewer::app::config::ViewerConfig`. The viewer reads its whole
/// world from this document, so anything the replay needs to know about the
/// fixture is resolved here, on the server, where the simulator data lives.
#[derive(Serialize)]
struct ViewerConfigJson {
    canvas: &'static str,
    api_base: String,
    match_time_ms: u64,
    home: TeamColorsJson,
    away: TeamColorsJson,
    /// What the two sides are called. The replay names them on its score bug
    /// and on the card it ends with; resolved here because an international
    /// fixture carries country IDs rather than team ones and only this side
    /// knows the difference.
    home_name: String,
    away_name: String,
    players: Vec<PlayerJson>,
    goals: Vec<GoalEventJson>,
    chances: Vec<ChanceEventJson>,
    substitutions: Vec<SubstitutionEventJson>,
    labels: ViewerLabelsJson,
    venue: VenueJson,
    /// Walk the two teams out before the replay starts. Always, in the game —
    /// only the `.dev/match` harness ever turns it off.
    lineup: bool,
}

impl ViewerConfigJson {
    /// Serialises for inlining inside a `<script>` element. `</` is escaped so
    /// a player name can never close the element early; `\/` is a legal JSON
    /// escape, so the viewer still parses it as written.
    fn to_script_literal(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|_| "null".to_string())
            .replace("</", "<\\/")
    }
}

#[derive(Serialize)]
struct TeamColorsJson {
    background: String,
    foreground: String,
}

impl TeamColorsJson {
    /// International fixtures carry country IDs rather than club IDs, so there
    /// is no kit to look up — those fall back to the neutral pair.
    fn for_club(data: &SimulatorData, club_id: u32, fallback_background: &str) -> Self {
        let club = if club_id > 0 {
            data.club(club_id)
        } else {
            None
        };
        TeamColorsJson {
            background: club
                .map(|c| c.colors.background.clone())
                .unwrap_or_else(|| fallback_background.to_string()),
            foreground: club
                .map(|c| c.colors.foreground.clone())
                .unwrap_or_else(|| "#ffffff".to_string()),
        }
    }
}

/// **The ground the fixture was played at**, for the viewer to build a stadium
/// out of.
///
/// Facts, not decisions: how many the ground holds, how many usually come, how
/// well thought of the two sides are, and whether this is an age-restricted
/// fixture at all. What that comes to in rows of concrete and
/// coats in the stands is the viewer's, since it is the only end that knows how
/// big a row is — see `match_viewer::scene::crowd::Stature`.
#[derive(Serialize)]
struct VenueJson {
    /// Frozen assignment from the home team's ID; independent of this fixture.
    field_style: u8,
    capacity: u32,
    attendance: u32,
    reputation: u16,
    /// The VISITORS, which is half of what decides whether a ground fills.
    visitor: u16,
    youth: bool,
}

impl VenueJson {
    /// The ground belongs to the HOME side, and so do the first three of
    /// these. The last two are about the fixture rather than the venue.
    ///
    /// That flag is read off both teams because a youth fixture is a youth
    /// fixture whoever hosted it — the two academies of two great clubs meet
    /// on a training pitch, not in either of their stadiums.
    ///
    /// An international tie carries country IDs rather than team ones, so
    /// there is no ground to look up: those are played at a national stadium,
    /// which is what the default already describes.
    fn for_fixture(data: &SimulatorData, home_team_id: u32, away_team_id: u32) -> Self {
        let field_style = FieldStyle::for_home_team(home_team_id);
        let Some(home) = data.team(home_team_id) else {
            return VenueJson {
                field_style,
                ..VenueJson::default()
            };
        };
        let ground = data
            .club(home.club_id)
            .map(|club| &club.facilities)
            .map(|f| (f.stadium_capacity, f.average_attendance))
            .unwrap_or_default();

        let away = data.team(away_team_id);
        VenueJson {
            field_style,
            capacity: ground.0,
            attendance: ground.1,
            reputation: home.reputation.world,
            // An unknown visitor is read as a peer, which leaves the gate at
            // whatever the club ordinarily draws.
            visitor: away.map_or(home.reputation.world, |away| away.reputation.world),
            youth: home.team_type.is_youth() || away.is_some_and(|away| away.team_type.is_youth()),
        }
    }
}

impl Default for VenueJson {
    /// A great ground, comfortably full — the stadium the viewer built for
    /// every match before there was a venue to describe, and what an
    /// international tie is played in.
    fn default() -> Self {
        VenueJson {
            field_style: 0,
            capacity: 60_000,
            attendance: 50_000,
            reputation: 10_000,
            visitor: 10_000,
            youth: false,
        }
    }
}

#[derive(Serialize)]
struct ViewerLabelsJson {
    first_half: String,
    second_half: String,
    loading: String,
    /// Shown in place of the loading notice when the recording turns out to
    /// hold nothing — a match that finished goalless has no clips in it.
    no_recording: String,
    /// What the card the replay ends on is headed with. The same string this
    /// page sets over its own result, so the scoreboard above the canvas and
    /// the one the replay finishes on read as one thing.
    full_time: String,
    /// …and what the bench is headed with on the team sheet the replay opens
    /// its walk-out over.
    substitutes: String,
}

#[derive(Serialize)]
struct GoalEventJson {
    player_id: u32,
    time: u64,
    is_auto_goal: bool,
}

/// A goal-scoring moment that stayed out — the engine's shortlist, already cut
/// to two or three a side (`HighlightSelector`), each with a clip of its own in
/// the recording. The timeline marks them so there is something to seek to
/// between the goals; on a goalless match they are the entire reel.
#[derive(Serialize)]
struct ChanceEventJson {
    player_id: u32,
    time: u64,
}

/// A change, with a clip of its own in the recording: the engine stops the
/// match for it and plays the two walks out, so the timeline marks it the way
/// it marks a goal and there is something behind the mark to watch.
#[derive(Serialize)]
struct SubstitutionEventJson {
    player_in_id: u32,
    /// And the man he replaced. **Nothing is ever pointed at him** — the shot
    /// is on the men coming ON — but the replay still needs to know who he is,
    /// because he is one of the two bodies moving while the change is played
    /// out and the camera must not give way to him. See `ChangeoverShot::pan`.
    player_out_id: u32,
    time: u64,
    /// How long the match stopped for while it was made. The replay holds its
    /// pitch-side camera on the change for exactly this long.
    break_ms: u64,
}

#[derive(Serialize)]
struct PlayerJson {
    id: u32,
    /// Only the page links to profiles. A stand-in has no profile.
    #[serde(skip)]
    slug: Option<String>,
    shirt_number: u8,
    first_name: String,
    last_name: String,
    position: String,
    is_home: bool,
    /// Whether he was named in the starting eleven rather than on the bench.
    /// Only the eleven walk out before kick-off, and the recording cannot say
    /// which eleven those were — see `match_viewer::broadcast::lineup`.
    starting: bool,
    /// What he looks like, as indices into `shared::Palette`
    /// tables. Resolved here rather than in the viewer for the same reason
    /// the labels above are: the answer needs the country table, which lives
    /// on this side of the WebAssembly boundary — and the portrait on his
    /// profile page is drawn from the very same numbers, so a player is one
    /// man in both places instead of two.
    skin: u8,
    hair: u8,
    eyes: u8,
    /// His photograph, for a real footballer — `None` for a regen, who has
    /// never been photographed by anybody.
    photo: Option<String>,
    /// With no profile portrait the viewer draws the face from the palette.
    face: Option<String>,
}

impl PlayerJson {
    /// The recording is keyed by the original team sheet, even after a later
    /// call-up has replaced the entire national pool. Resolve each ID once
    /// for the viewer, the scoreboard and both versions of the squad list.
    fn squad(
        page: &MatchGetPage<'_>,
        result: &MatchResult,
        details: &MatchResultRaw,
        is_international: bool,
    ) -> Vec<Self> {
        let mut players = Vec::new();
        for (sheet, team_id, is_home) in [
            (&details.left_team_players, result.home_team_id, true),
            (&details.right_team_players, result.away_team_id, false),
        ] {
            let national = if is_international {
                page.data.country(team_id).map(|country| {
                    match NationalTeamLevel::of_match_id(&result.id) {
                        NationalTeamLevel::Senior => &country.national_team,
                        NationalTeamLevel::Under21 => &country.u21_national_team,
                    }
                })
            } else {
                None
            };
            for (index, id) in sheet.dressing_room().enumerate() {
                let stand_in = sheet
                    .stand_ins
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| (&p.name, p.position))
                    .or_else(|| {
                        let player = national?.generated_squad.find(id)?;
                        Some((&player.full_name, player.position()))
                    });
                let profile = if stand_in.is_none() {
                    page.data.player(id)
                } else {
                    None
                };
                let name = stand_in
                    .map(|(name, _)| name)
                    .or_else(|| profile.map(|p| &p.full_name));
                let number = (index + 1) as u8;
                let (first_name, last_name) = match name {
                    Some(name) => (
                        name.display_first_name().to_owned(),
                        name.display_last_name().to_owned(),
                    ),
                    None => (String::new(), format!("{} {number}", page.i18n.t("player"))),
                };
                let position = match profile {
                    Some(player) => player.position().get_short_name(),
                    None => Self::stand_in_position(
                        sheet,
                        details,
                        id,
                        index,
                        is_home,
                        stand_in.map(|(_, pos)| pos),
                    ),
                };
                let country_id =
                    profile.map_or(if is_international { team_id } else { 0 }, |p| p.country_id);
                let look = Appearance::of(id, CountrySkin::for_country(page.data, country_id));
                players.push(Self {
                    id,
                    slug: profile.map(Player::slug),
                    shirt_number: profile
                        .map(Player::shirt_number)
                        .filter(|n| *n != 0)
                        .unwrap_or(number),
                    first_name,
                    last_name,
                    position: position.to_owned(),
                    is_home,
                    starting: index < sheet.main.len(),
                    skin: look.skin as u8,
                    hair: look.hair as u8,
                    eyes: look.eyes as u8,
                    photo: profile
                        .filter(|p| !p.is_generated())
                        .map(|_| format!("/api/players/{id}/photo.png")),
                    face: profile
                        .map(|_| format!("/api/players/{id}/face.svg?cutout=1&v={FACE_VERSION}")),
                });
            }
        }
        players
    }

    fn stand_in_position(
        sheet: &FieldSquad,
        details: &MatchResultRaw,
        id: u32,
        index: usize,
        is_home: bool,
        natural: Option<PlayerPositionType>,
    ) -> &'static str {
        let played = sheet.played_slot(id).or_else(|| {
            details
                .participation
                .stints
                .iter()
                .find(|stint| stint.player_id == id)
                .map(|stint| stint.position)
        });
        if let Some(position) = played.or(natural) {
            return position.get_short_name();
        }
        if let Some(stats) = details.player_stats.get(&id) {
            return match stats.position_group {
                PlayerFieldPositionGroup::Goalkeeper => "GK",
                PlayerFieldPositionGroup::Defender => "DC",
                PlayerFieldPositionGroup::Midfielder => "MC",
                PlayerFieldPositionGroup::Forward => "ST",
            };
        }
        // Older sheets can lack slots. The national XI is in formation
        // order with the keeper first. Unused substitutes have no played role.
        if index >= sheet.main.len() {
            return "SUB";
        }
        let formation = if is_home {
            details.starting_home_tactic
        } else {
            details.starting_away_tactic
        };
        Tactics::new(formation.unwrap_or(MatchTacticType::T442))
            .positions()
            .get(index)
            .map_or("—", PlayerPositionType::get_short_name)
    }

    fn full_name(&self) -> String {
        if self.first_name.is_empty() {
            self.last_name.clone()
        } else {
            format!("{} {}", self.first_name, self.last_name)
        }
    }
}

pub struct MatchGetPage<'a> {
    data: &'a SimulatorData,
    i18n: I18n,
    lang: String,
    match_id: String,
}

impl<'a> MatchGetPage<'a> {
    pub async fn action(
        State(state): State<GameAppData>,
        Path(route_params): Path<MatchGetRequest>,
    ) -> ApiResult<impl IntoResponse> {
        let i18n = state.i18n.for_lang(&route_params.lang);
        let world = state.world.snapshot();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        // Look up match from global store, then fall back to scanning leagues
        let match_result = simulator_data
            .match_store
            .get(&route_params.match_id)
            .or_else(|| {
                // Fall back: scan each country's per-league match stores. The
                // domestic cup and the playoffs live outside the `leagues`
                // collection, so scan their inner leagues too — otherwise ties
                // linked from a bracket or a schedule would 404.
                simulator_data
                    .continents
                    .iter()
                    .flat_map(|c| &c.countries)
                    .find_map(|country| {
                        country
                            .leagues
                            .leagues
                            .iter()
                            .chain(country.domestic_cup.as_ref().map(|cup| &cup.league))
                            .chain(country.playoffs.iter().map(|playoff| &playoff.league))
                            .find_map(|l| l.matches.get(&route_params.match_id))
                    })
            })
            .ok_or_else(|| {
                ApiError::NotFound(format!("Match '{}' not found", route_params.match_id))
            })?;

        let page = MatchGetPage {
            data: simulator_data,
            i18n,
            lang: route_params.lang,
            match_id: route_params.match_id.clone(),
        };
        Ok(page.render(match_result).into_response())
    }

    fn render(self, match_result: &MatchResult) -> ApiResult<MatchGetTemplate> {
        let league = self.data.league(match_result.league_id);
        let is_international = match_result.league_slug == "international";
        let national_team_suffix = match NationalTeamLevel::of_match_id(&match_result.id) {
            NationalTeamLevel::Senior => "",
            NationalTeamLevel::Under21 => "/u21",
        };

        let teams =
            MatchTeams::resolve(&self, match_result, is_international, national_team_suffix)?;

        let result_details = match_result
            .details
            .as_ref()
            .ok_or_else(|| ApiError::NotFound("Match details not available".to_string()))?;

        let score = result_details
            .score
            .as_ref()
            .ok_or_else(|| ApiError::NotFound("Match score not available".to_string()))?;

        let viewer_config = self.viewer_config(
            match_result,
            result_details,
            score,
            &teams,
            is_international,
        );
        let players = &viewer_config.players;
        let motm = players
            .iter()
            .find(|p| Some(p.id) == result_details.player_of_the_match_id);
        let (competition_name, competition_url) = self.competition(league, match_result);
        let squads = MatchSquads::of(players, result_details);

        Ok(MatchGetTemplate {
            css_version: CSS_VERSION,
            computer_name: &COMPUTER_NAME,
            cpu_brand: &CPU_BRAND,
            cores_count: *CPU_CORES,
            title: format!("{} - {}", teams.home_name, teams.away_name),
            header_color: String::new(),
            foreground_color: String::new(),
            menu_sections: vec![],
            competition_name,
            competition_url,
            home_team_name: teams.home_name.clone(),
            home_team_url: teams.home_url,
            home_goals: score.home_team.get(),
            home_goal_events: GoalEventDisplay::events(players, result_details, score, true),
            home_squad_main: squads.home_main,
            home_squad_subs: squads.home_subs,
            away_team_name: teams.away_name.clone(),
            away_team_url: teams.away_url,
            away_goals: score.away_team.get(),
            away_goal_events: GoalEventDisplay::events(players, result_details, score, false),
            away_squad_main: squads.away_main,
            away_squad_subs: squads.away_subs,
            viewer_config_json: viewer_config.to_script_literal(),
            match_viewer_available: MATCH_VIEWER_AVAILABLE,
            match_viewer_version: MATCH_VIEWER_VERSION,
            match_viewer_worker_version: MATCH_VIEWER_WORKER_VERSION,
            match_render_worker_version: MATCH_RENDER_WORKER_VERSION,
            match_render_host_version: MATCH_RENDER_HOST_VERSION,
            match_viewer_bytes: MATCH_VIEWER_BYTES,
            player_of_the_match_id: motm.map_or(0, |p| p.id),
            player_of_the_match_slug: motm.and_then(|p| p.slug.clone()),
            player_of_the_match_name: motm.map(PlayerJson::full_name).unwrap_or_default(),
            // The same flag that decided whether to record decides whether to
            // offer the replay — including for a friendly, which is a youth or
            // reserve league fixture here (`League::friendly`). See `Match::play`
            // for why those are no longer a special case.
            match_recordings_enabled: MatchRuntime::recordings_mode(),
            i18n: self.i18n,
            lang: self.lang,
        })
    }

    fn viewer_config(
        &self,
        match_result: &MatchResult,
        result_details: &MatchResultRaw,
        score: &Score,
        teams: &MatchTeams,
        is_international: bool,
    ) -> ViewerConfigJson {
        let players = PlayerJson::squad(self, match_result, result_details, is_international);
        let goals = GoalEventJson::from_score(score);
        let chances = result_details
            .chances
            .iter()
            .map(ChanceEventJson::from_chance)
            .collect();
        let substitutions = result_details
            .substitutions
            .iter()
            .map(SubstitutionEventJson::from_change)
            .collect();
        ViewerConfigJson::of(
            self,
            match_result,
            result_details,
            teams,
            players,
            goals,
            chances,
            substitutions,
            is_international,
        )
    }

    fn competition(&self, league: Option<&League>, match_result: &MatchResult) -> (String, String) {
        // What the header's left rail names the match after. This used to be the
        // layout's sub-title, and the scoreboard that replaced it inherits the
        // sub-title's resolution rather than the raw league name: the display name
        // is the localised, country-qualified one, and a continental tie is not a
        // league at all — it has its own page, and `/leagues/champions-league`
        // is not it.
        if let Some(l) = league {
            (
                views::Menus::league_display_name(l, &self.i18n, self.data),
                LeagueAddress::of(self.data, l).url(&self.lang),
            )
        } else {
            let name = match match_result.league_slug.as_str() {
                "champions-league" => "champions_league",
                "europa-league" => "europa_league",
                "conference-league" => "conference_league",
                "copa-libertadores" => "copa_libertadores",
                _ => "international",
            };
            let link = match match_result.league_slug.as_str() {
                "champions-league" => format!("/{}/champions-league", self.lang),
                "europa-league" => format!("/{}/europa-league", self.lang),
                "conference-league" => format!("/{}/conference-league", self.lang),
                "copa-libertadores" => format!("/{}/copa-libertadores", self.lang),
                _ => String::new(),
            };
            (self.i18n.t(name).to_string(), link)
        }
    }
}

struct MatchTeams {
    home_name: String,
    home_url: String,
    home_club_id: u32,
    away_name: String,
    away_url: String,
    away_club_id: u32,
}

impl MatchTeams {
    fn resolve(
        page: &MatchGetPage<'_>,
        match_result: &MatchResult,
        is_international: bool,
        national_team_suffix: &str,
    ) -> ApiResult<MatchTeams> {
        let (home_name, home_url, home_club_id) = Self::team_side(
            page,
            match_result.home_team_id,
            is_international,
            national_team_suffix,
            true,
        )?;
        let (away_name, away_url, away_club_id) = Self::team_side(
            page,
            match_result.away_team_id,
            is_international,
            national_team_suffix,
            false,
        )?;
        Ok(MatchTeams {
            home_name,
            home_url,
            home_club_id,
            away_name,
            away_url,
            away_club_id,
        })
    }

    fn team_side(
        page: &MatchGetPage<'_>,
        team_id: u32,
        is_international: bool,
        national_team_suffix: &str,
        home: bool,
    ) -> ApiResult<(String, String, u32)> {
        if is_international {
            let (name, url) = page
                .data
                .country(team_id)
                .map(|c| {
                    let url = format!(
                        "/{}/countries/{}{}",
                        page.lang, c.slug, national_team_suffix
                    );
                    (c.name.clone(), url)
                })
                .unwrap_or_else(|| {
                    let key = if home { "home_team" } else { "away_team" };
                    (page.i18n.t(key).to_string(), String::new())
                });
            return Ok((name, url, 0u32));
        }

        let t = page.data.team(team_id).ok_or_else(|| {
            ApiError::NotFound(if home {
                "Home team not found".to_string()
            } else {
                "Away team not found".to_string()
            })
        })?;
        let url = format!("/{}/teams/{}", page.lang, t.slug);
        Ok((t.name.clone(), url, t.club_id))
    }
}

#[derive(Default)]
struct MatchSquads {
    home_main: Vec<MatchPlayer>,
    home_subs: Vec<MatchPlayer>,
    away_main: Vec<MatchPlayer>,
    away_subs: Vec<MatchPlayer>,
}

impl MatchSquads {
    fn of(players: &[PlayerJson], details: &MatchResultRaw) -> Self {
        let mut squads = Self::default();
        for player in players {
            let group = match (player.is_home, player.starting) {
                (true, true) => &mut squads.home_main,
                (true, false) => &mut squads.home_subs,
                (false, true) => &mut squads.away_main,
                (false, false) => &mut squads.away_subs,
            };
            group.push(MatchPlayer::from_sheet(player, details));
        }
        squads
    }
}

impl MatchPlayer {
    fn from_sheet(player: &PlayerJson, result_details: &MatchResultRaw) -> Self {
        let player_id = player.id;
        let minute = |change: &SubstitutionInfo| {
            Self::minute(change.match_time_ms, result_details.match_time_ms)
        };
        let sub_minute = result_details
            .substitutions
            .iter()
            .find(|change| change.player_in_id == player_id)
            .map(minute);
        let subbed_off_minute = result_details
            .substitutions
            .iter()
            .find(|change| change.player_out_id == player_id)
            .map(minute);
        let (rating, rating_tier) = result_details
            .player_stats
            .get(&player_id)
            .map(|s| {
                let r = s.match_rating;
                let tier = if r < 6.0 {
                    "low"
                } else if r < 7.0 {
                    "mid"
                } else if r < 8.0 {
                    "good"
                } else {
                    "great"
                };
                (format!("{:.1}", r), tier)
            })
            .unwrap_or_else(|| (String::new(), ""));
        Self {
            slug: player.slug.clone(),
            last_name: player.last_name.clone(),
            position: player.position.clone(),
            sub_minute,
            subbed_off_minute,
            is_player_of_the_match: result_details.player_of_the_match_id == Some(player_id),
            rating,
            rating_tier,
        }
    }

    fn minute(match_time_ms: u64, total_match_time_ms: u64) -> u32 {
        if total_match_time_ms == 0 {
            return 0;
        }
        (match_time_ms * 90 / total_match_time_ms) as u32
    }
}

impl GoalEventDisplay {
    fn events(
        players: &[PlayerJson],
        result_details: &MatchResultRaw,
        score: &Score,
        home: bool,
    ) -> Vec<GoalEventDisplay> {
        score
            .detail()
            .iter()
            .filter(|goal| goal.stat_type == MatchStatisticType::Goal)
            .filter_map(|goal| {
                let player = players.iter().find(|p| p.id == goal.player_id)?;
                let for_home = player.is_home != goal.is_auto_goal;
                (for_home == home).then(|| GoalEventDisplay {
                    player_slug: player.slug.clone(),
                    player_name: player.full_name(),
                    minute: MatchPlayer::minute(goal.time, result_details.match_time_ms),
                    is_auto_goal: goal.is_auto_goal,
                })
            })
            .collect()
    }
}

impl GoalEventJson {
    fn from_score(score: &Score) -> Vec<GoalEventJson> {
        score
            .detail()
            .iter()
            .filter(|goal| goal.stat_type == MatchStatisticType::Goal)
            .map(|goal| GoalEventJson {
                player_id: goal.player_id,
                time: goal.time,
                is_auto_goal: goal.is_auto_goal,
            })
            .collect()
    }
}

impl ChanceEventJson {
    fn from_chance(chance: &ChanceDetail) -> ChanceEventJson {
        ChanceEventJson {
            player_id: chance.player_id,
            time: chance.time,
        }
    }
}

impl SubstitutionEventJson {
    fn from_change(change: &SubstitutionInfo) -> SubstitutionEventJson {
        SubstitutionEventJson {
            player_in_id: change.player_in_id,
            player_out_id: change.player_out_id,
            time: change.match_time_ms,
            break_ms: change.break_ms,
        }
    }
}

impl ViewerConfigJson {
    fn of(
        page: &MatchGetPage<'_>,
        match_result: &MatchResult,
        result_details: &MatchResultRaw,
        teams: &MatchTeams,
        players: Vec<PlayerJson>,
        goals: Vec<GoalEventJson>,
        chances: Vec<ChanceEventJson>,
        substitutions: Vec<SubstitutionEventJson>,
        is_international: bool,
    ) -> ViewerConfigJson {
        ViewerConfigJson {
            canvas: "#match-canvas",
            api_base: format!("/api/match/{}", page.match_id),
            match_time_ms: result_details.match_time_ms,
            home: TeamColorsJson::for_club(page.data, teams.home_club_id, "#00307d"),
            away: TeamColorsJson::for_club(page.data, teams.away_club_id, "#b33f00"),
            home_name: teams.home_name.clone(),
            away_name: teams.away_name.clone(),
            players,
            goals,
            chances,
            substitutions,
            labels: ViewerLabelsJson::of(&page.i18n),
            venue: if is_international {
                VenueJson {
                    field_style: FieldStyle::for_home_team(match_result.home_team_id),
                    ..VenueJson::default()
                }
            } else {
                VenueJson::for_fixture(
                    page.data,
                    match_result.home_team_id,
                    match_result.away_team_id,
                )
            },
            lineup: true,
        }
    }
}

impl ViewerLabelsJson {
    fn of(i18n: &I18n) -> ViewerLabelsJson {
        ViewerLabelsJson {
            first_half: i18n.t("first_half").to_string(),
            second_half: i18n.t("second_half").to_string(),
            loading: i18n.t("loading_match").to_string(),
            no_recording: i18n.t("match_no_recording").to_string(),
            full_time: i18n.t("full_time").to_string(),
            substitutes: i18n.t("substitutes").to_string(),
        }
    }
}
