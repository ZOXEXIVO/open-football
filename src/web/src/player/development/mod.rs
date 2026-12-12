mod career;
use super::career::CareerNotes;

use self::career::DevelopmentCareer;
use crate::player::{PlayerPageChrome, PlayerPageColors};
use crate::shared::slug::{PlayerPage, PlayerSlug};
use crate::{ApiError, ApiResult, GameAppData};
use askama::Template;
use axum::Router;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use std::ops::Deref;

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "player/development/index.html")]
struct PlayerDevelopmentTemplate {
    chrome: PlayerPageChrome,
    development: Vec<DevelopmentCareer>,
    trials: Vec<CareerNotes>,
}

impl Deref for PlayerDevelopmentTemplate {
    type Target = PlayerPageChrome;

    fn deref(&self) -> &Self::Target {
        &self.chrome
    }
}

pub(super) struct PlayerDevelopmentPage;

impl PlayerDevelopmentPage {
    pub(super) fn router() -> Router<GameAppData> {
        Router::new().route(
            "/{lang}/players/{player_slug}/development",
            get(Self::action),
        )
    }

    async fn action(
        State(state): State<GameAppData>,
        Path((lang, slug)): Path<(String, String)>,
    ) -> ApiResult<Response> {
        let world = state.world.snapshot();
        let data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".into()))?;
        let (player, team, canonical) =
            match PlayerSlug::resolve_page(data, &slug, &lang, "/development")? {
                PlayerPage::Found {
                    player,
                    team,
                    canonical_slug,
                } => (player, team, canonical_slug),
                PlayerPage::Redirect(response) => return Ok(response),
            };
        let i18n = state.i18n.for_lang(&lang);
        let development = DevelopmentCareer::for_player(data, player, &i18n);
        let trials = CareerNotes::discussions(player, data, &i18n);
        let chrome = PlayerPageChrome::build(
            data,
            i18n,
            player,
            team,
            &lang,
            &canonical,
            "development",
            PlayerPageColors::Grey,
        )?;
        Ok(PlayerDevelopmentTemplate {
            chrome,
            development,
            trials,
        }
        .into_response())
    }
}
