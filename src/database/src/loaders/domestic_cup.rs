use serde::Deserialize;

/// Base for generated domestic-cup league ids: `BASE + country_id`. Country
/// ids top out in the low thousands, so the cup band is `800_000_005 ..=
/// 800_002_000` — clear of every real league id (which are either small or
/// in the ~2.0e9 Russian range) and of the continental cups (900_000_001+).
pub(crate) const DOMESTIC_CUP_ID_BASE: u32 = 800_000_000;

/// A configured domestic club cup (FA Cup, Copa del Rey, Coppa Italia, …).
///
/// Sourced from the compiler's top-level `domestic_cups` array and matched
/// to a country by `country_slug`. Countries without an entry fall back to
/// a generated "{Country} Cup" in the runtime generator, so this only
/// carries the *named* cups for the major footballing nations.
#[derive(Deserialize, Debug, Clone)]
pub struct DomesticCupEntity {
    /// Country `slug` (as in countries.json, e.g. "england", "czech republic").
    pub country_slug: String,
    /// URL-safe competition slug (e.g. "fa-cup", "copa-del-rey").
    pub slug: String,
    /// Display name (e.g. "FA Cup", "Copa del Rey").
    pub name: String,
    /// Optional competition reputation; when absent the generator derives
    /// one from the country's primary league.
    #[serde(default)]
    pub reputation: Option<u16>,
}
