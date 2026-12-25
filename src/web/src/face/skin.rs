use core::SimulatorData;
use database::CountryLoader;
use shared::{Region, SkinDist};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The per-country ancestry percentages, read out of the database once.
///
/// The DATA half of what a player looks like — the deciding is
/// `shared::Appearance`'s, and deliberately lives in a crate with no
/// database behind it so the WebAssembly viewer can run the same code. This
/// side is the part that cannot: it needs the country table, so both the
/// portrait route and the match page come through here for a [`SkinDist`]
/// before either of them asks what it means.
pub struct CountrySkin;

static SKIN_MAP: OnceLock<HashMap<&'static str, SkinDist>> = OnceLock::new();

impl CountrySkin {
    /// By two-letter country code. An unknown or empty code falls back to the
    /// mixed-society default rather than to a nationality of its own.
    pub fn of(code: &str) -> SkinDist {
        if code.is_empty() {
            return SkinDist::default();
        }
        SKIN_MAP
            .get_or_init(Self::load)
            .get(code)
            .copied()
            .unwrap_or_default()
    }

    /// By nationality id, which is what a player record actually carries.
    ///
    /// Countries with no active leagues are absent from `continents` but
    /// present in `country_info`, and plenty of players hold one of those
    /// passports — so both are consulted, same as the portrait route.
    pub fn for_country(data: &SimulatorData, country_id: u32) -> SkinDist {
        let code = data
            .country(country_id)
            .map(|c| c.code.as_str())
            .or_else(|| data.country_info.get(&country_id).map(|i| i.code.as_str()))
            .unwrap_or_default();
        Self::of(code)
    }

    fn load() -> HashMap<&'static str, SkinDist> {
        let countries = CountryLoader::skin_colors();
        let mut map = HashMap::with_capacity(countries.len());
        for (code, colors) in countries {
            let dist = SkinDist {
                white: colors.white,
                black: colors.black,
                metis: colors.metis,
                region: Region::for_code(code),
            };
            // Some records share a code. Preserve the first match used by
            // the portrait and replay when this was a linear lookup.
            map.entry(code).or_insert(dist);
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_the_first_country_with_each_code_and_keeps_the_mixed_fallback() {
        let countries = CountryLoader::load();
        for country in &countries {
            let code = country.code.as_str();
            let first = countries.iter().find(|c| c.code == code).unwrap();
            let dist = CountrySkin::of(code);
            let colors = &first.skin_colors;
            assert_eq!(
                (dist.white, dist.black, dist.metis),
                (colors.white, colors.black, colors.metis),
                "country {code}",
            );
            assert!(dist.region == Region::for_code(code));
        }
        let mixed = SkinDist::default();
        for code in ["", "unknown"] {
            let dist = CountrySkin::of(code);
            assert_eq!(
                (dist.white, dist.black, dist.metis),
                (mixed.white, mixed.black, mixed.metis),
            );
            assert!(dist.region == mixed.region);
        }
    }
}
