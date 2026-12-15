use crate::I18n;
use core::{PlayerCompetitionStatsRow, PlayerStatCompetitionKind as Kind, SimulatorData};

/// Statistics and History use the same names, even after a transfer.
pub(super) struct PlayerCompetitionLabel;

impl PlayerCompetitionLabel {
    pub fn resolve(data: &SimulatorData, i18n: &I18n, row: &PlayerCompetitionStatsRow) -> String {
        let slug = &row.competition_slug;
        if !slug.is_empty() {
            if let Some(league) = data
                .indexes
                .as_ref()
                .and_then(|i| i.slug_indexes.get_league_by_slug(slug))
                .and_then(|id| data.league(id))
            {
                return league.name.clone();
            }
            let key = slug.replace('-', "_");
            let translated = i18n.t(&key);
            if translated != key.as_str() {
                return translated.to_string();
            }
        }
        if !row.competition_name.is_empty() {
            return row.competition_name.clone();
        }
        let key = match row.competition_kind {
            Kind::League => "league",
            Kind::Friendly => "friendly",
            Kind::ContinentalCup => "continental_cup",
            Kind::DomesticCup => "domestic_cup",
            Kind::UnspecifiedCup => "cup",
        };
        i18n.t(key).to_string()
    }
}
