use crate::I18n;
use crate::leagues::address::LeagueAddress;
use core::Club;
use core::Country;
use core::SimulatorData;
use core::league::League;

/// `(club teams, country leagues)` for the left menu, each entry `(label, slug)`.
pub type NeighborMenus = (Vec<(String, String)>, Vec<(String, String)>);

/// The flag beside the header's subtitle, leading to the country's leagues.
pub struct SubTitleFlag {
    pub code: String,
    pub url: String,
}

impl SubTitleFlag {
    pub fn of(country: &Country, lang: &str) -> Self {
        SubTitleFlag {
            code: country.code.clone(),
            url: format!("/{}/countries/{}/leagues", lang, country.slug),
        }
    }
}

/// The "Contracted to" field always uses Main, even for B and Second
/// squads that keep their own identity in career history.
pub struct ContractTeam {
    pub name: String,
    pub slug: Option<String>,
}

impl ContractTeam {
    pub(crate) fn for_club(data: &SimulatorData, club_id: u32) -> Option<Self> {
        let main = data.club(club_id)?.teams.main()?;
        if main.name.trim().is_empty() {
            return None;
        }
        let slug = main.slug.trim();
        Some(Self {
            name: main.name.clone(),
            slug: (!slug.is_empty()).then(|| slug.to_owned()),
        })
    }
}

pub struct ClubCountryFlag {
    pub code: String,
    pub name: String,
}

impl ClubCountryFlag {
    pub(crate) fn for_club(data: &SimulatorData, club_id: u32, i18n: &I18n) -> Option<Self> {
        let country = data.country_by_club(club_id)?;
        Self::of(&country.code, &country.slug, i18n)
    }

    pub(crate) fn of(country_code: &str, country_slug: &str, i18n: &I18n) -> Option<Self> {
        let country_code = country_code.to_ascii_lowercase();
        // The database shares these codes between distinct countries.
        let code = match (country_code.as_str(), country_slug) {
            ("sd", "south sudan") => "ss".to_string(),
            ("th", "tahiti") => "pf".to_string(),
            ("tm", "east timor") => "tl".to_string(),
            _ => country_code,
        };
        let name = i18n.country_name(&code)?.to_string();
        Some(Self { code, name })
    }
}

pub struct MenuSection {
    pub items: Vec<MenuItem>,
    pub collapsible: bool,
    pub expanded: bool,
}

impl MenuSection {
    fn plain(items: Vec<MenuItem>) -> Self {
        Self {
            items,
            collapsible: false,
            expanded: false,
        }
    }

    /// Build a section whose items collapse to the first 2 when there are
    /// more than 2 entries. Expands on initial render if the active item
    /// would otherwise be hidden.
    fn collapsible_after_two(items: Vec<MenuItem>) -> Self {
        let collapsible = items.len() > 2;
        let expanded = collapsible && items.iter().skip(2).any(|i| i.active);
        Self {
            items,
            collapsible,
            expanded,
        }
    }
}

pub struct MenuItem {
    pub title: String,
    pub url: String,
    pub icon: String,
    pub active: bool,
}

pub struct MenuParams<'a> {
    pub i18n: &'a I18n,
    pub lang: &'a str,
    pub current_path: &'a str,
    pub country_name: &'a str,
    pub country_slug: &'a str,
}

impl<'a> MenuParams<'a> {
    fn home_and_country_sections(&self, has_leagues: bool) -> Vec<MenuSection> {
        // Show the league landing page only where a domestic pyramid exists.
        // The level switch lives here in the left menu, not on-page tabs:
        //   "England"      → senior squad (base country URL)
        //   "England U21"  → U21 squad (`/u21`)
        // Each national-team row is active only on its own page.
        let senior_url = format!("/{}/countries/{}", self.lang, self.country_slug);
        let u21_url = format!("/{}/countries/{}/u21", self.lang, self.country_slug);
        let mut sections = vec![
            Menus::home_section(self.i18n, self.lang),
            Menus::search_section(self.i18n, self.lang, self.current_path),
        ];
        if has_leagues {
            let leagues_url = format!("/{}/countries/{}/leagues", self.lang, self.country_slug);
            sections.push(MenuSection::plain(vec![MenuItem {
                title: self.country_name.to_string(),
                active: self.current_path == leagues_url,
                url: leagues_url,
                icon: "fa-home".to_string(),
            }]));
        }
        sections.push(MenuSection::plain(vec![
            MenuItem {
                active: self.current_path == senior_url,
                title: format!("{} {}", self.country_name, self.i18n.t("team")),
                url: senior_url,
                icon: "fa-users".to_string(),
            },
            MenuItem {
                active: self.current_path == u21_url,
                title: format!(
                    "{} {} {}",
                    self.country_name,
                    self.i18n.t("u21"),
                    self.i18n.t("team")
                ),
                url: u21_url,
                icon: "fa-users".to_string(),
            },
        ]));
        sections
    }
}

/// A national-team competition entry for the left menu.
pub struct NationalCompetitionLink {
    pub slug: String,
    pub title: String,
}

/// Builds the left-menu navigation shared by every page, plus the labels
/// and links those menus need.
pub struct Menus;

impl Menus {
    /// Build the parent-club's left-menu team list ready for the template:
    /// sorted with Main first, then Second, B, Reserve, U23..U18, with
    /// reputation tiebreaking inside a type. Each entry is `(label, slug)`.
    pub fn neighbor_teams(club: &Club, i18n: &I18n) -> Vec<(String, String)> {
        use std::cmp::Reverse;
        let club_name = club.name.as_str();
        let mut entries: Vec<(String, String, u8, u16)> = club
            .teams
            .teams
            .iter()
            .map(|team| {
                (
                    team.team_type.menu_label(
                        club_name,
                        &team.name,
                        i18n.t(team.team_type.as_i18n_key()),
                    ),
                    team.slug.clone(),
                    team.team_type.menu_order(),
                    team.reputation.world,
                )
            })
            .collect();
        entries.sort_by_key(|(_, _, ord, rep)| (*ord, Reverse(*rep)));
        entries
            .into_iter()
            .map(|(label, slug, _, _)| (label, slug))
            .collect()
    }

    pub fn club_country_info(simulator_data: &SimulatorData, club_id: u32) -> (&str, &str) {
        simulator_data
            .country_by_club(club_id)
            .map(|c| (c.name.as_str(), c.slug.as_str()))
            .unwrap_or_default()
    }

    pub fn league_display_name(
        league: &League,
        i18n: &I18n,
        simulator_data: &SimulatorData,
    ) -> String {
        let country_adj = simulator_data
            .country(league.country_id)
            .map(|c| i18n.country_en(&c.code))
            .unwrap_or("");
        if country_adj.is_empty() {
            league.name.clone()
        } else {
            format!("{} {}", country_adj, league.name)
        }
    }

    fn home_section(i18n: &I18n, lang: &str) -> MenuSection {
        MenuSection::plain(vec![MenuItem {
            title: i18n.t("home").to_string(),
            url: format!("/{}", lang),
            icon: "fa-home".to_string(),
            active: false,
        }])
    }

    fn search_section(i18n: &I18n, lang: &str, current_path: &str) -> MenuSection {
        let search_url = format!("/{}/search", lang);
        MenuSection::plain(vec![MenuItem {
            active: current_path == search_url,
            title: i18n.t("search").to_string(),
            url: search_url,
            icon: "fa-search".to_string(),
        }])
    }

    pub fn watchlist_menu(i18n: &I18n, lang: &str, current_path: &str) -> Vec<MenuSection> {
        vec![
            Self::home_section(i18n, lang),
            Self::search_section(i18n, lang, current_path),
            Self::watchlist_section(i18n, lang, current_path),
        ]
    }

    pub fn search_menu(i18n: &I18n, lang: &str, current_path: &str) -> Vec<MenuSection> {
        vec![
            Self::home_section(i18n, lang),
            Self::search_section(i18n, lang, current_path),
        ]
    }

    fn about_section(i18n: &I18n, lang: &str, current_path: &str) -> MenuSection {
        let about_url = format!("/{}/about", lang);
        MenuSection::plain(vec![MenuItem {
            active: current_path == about_url,
            title: i18n.t("about").to_string(),
            url: about_url,
            icon: "fa-circle-question".to_string(),
        }])
    }

    pub fn about_menu(i18n: &I18n, lang: &str, current_path: &str) -> Vec<MenuSection> {
        vec![
            Self::home_section(i18n, lang),
            Self::search_section(i18n, lang, current_path),
            Self::about_section(i18n, lang, current_path),
        ]
    }

    /// Continent ids (matching the embedded database).
    const CONTINENT_EUROPE: u32 = 1;
    const CONTINENT_SOUTH_AMERICA: u32 = 3;

    /// Continental-cup links scoped to the viewer's continent: UEFA club
    /// competitions (Champions/Europa/Conference League) for European
    /// countries, Copa Libertadores for South American ones. Other
    /// continents get no continental-cup section. Returns `None` when there
    /// is nothing relevant to show.
    fn continental_section(
        i18n: &I18n,
        lang: &str,
        current_path: &str,
        continent_id: u32,
    ) -> Option<MenuSection> {
        let star = |key: &str, path: String| MenuItem {
            active: current_path == path,
            title: i18n.t(key).to_string(),
            url: path,
            icon: "fa-star".to_string(),
        };

        let items = match continent_id {
            Self::CONTINENT_EUROPE => vec![
                star("champions_league", format!("/{}/champions-league", lang)),
                star("europa_league", format!("/{}/europa-league", lang)),
                star("conference_league", format!("/{}/conference-league", lang)),
            ],
            Self::CONTINENT_SOUTH_AMERICA => vec![star(
                "copa_libertadores",
                format!("/{}/copa-libertadores", lang),
            )],
            _ => Vec::new(),
        };

        if items.is_empty() {
            None
        } else {
            Some(MenuSection::plain(items))
        }
    }

    fn national_section(i18n: &I18n, lang: &str, current_path: &str) -> MenuSection {
        let nat_url = format!("/{}/national-competitions", lang);
        MenuSection::plain(vec![MenuItem {
            active: current_path == nat_url,
            title: i18n.t("national_competitions").to_string(),
            url: nat_url,
            icon: "fa-flag".to_string(),
        }])
    }

    fn watchlist_section(i18n: &I18n, lang: &str, current_path: &str) -> MenuSection {
        let watchlist_url = format!("/{}/watchlist", lang);
        MenuSection::plain(vec![MenuItem {
            active: current_path == watchlist_url,
            title: i18n.t("watchlist").to_string(),
            url: watchlist_url,
            icon: "fa-eye".to_string(),
        }])
    }

    /// The country's senior leagues in pyramid order: tier, group level, id.
    /// Menus read top to bottom, so tier 1 comes first even when its database
    /// id is higher than a lower division's.
    pub fn country_leagues(country: &Country) -> Vec<(&str, &str)> {
        let mut leagues: Vec<&League> = country
            .leagues
            .leagues
            .iter()
            .filter(|l| !l.friendly)
            .collect();
        leagues.sort_by_key(|l| {
            (
                l.settings.tier,
                l.settings.league_group.as_ref().map_or(0, |g| g.level),
                l.id,
            )
        });
        leagues
            .into_iter()
            .map(|l| (l.name.as_str(), l.slug.as_str()))
            .collect()
    }

    /// Build the country's league-pyramid menu section: each league links to
    /// its page under `p.country_slug`, collapsing to the first two with a
    /// toggle when there are more. Active state is derived from
    /// `current_path`, so the same builder serves the league, country and cup
    /// pages.
    fn leagues_section(p: &MenuParams, country_leagues: &[(&str, &str)]) -> MenuSection {
        let is_active = |url: &str| -> bool {
            p.current_path == url || p.current_path.starts_with(&format!("{}/", url))
        };
        let items: Vec<MenuItem> = country_leagues
            .iter()
            .map(|(name, slug)| {
                let url = LeagueAddress::new(p.country_slug, slug).url(p.lang);
                MenuItem {
                    active: is_active(&url),
                    title: name.to_string(),
                    url,
                    icon: "fa-trophy".to_string(),
                }
            })
            .collect();
        MenuSection::collapsible_after_two(items)
    }

    /// Build the domestic-cup menu section. Kept as its own standalone section
    /// — sitting directly beneath the league pyramid and separated from it by
    /// the usual section divider — rather than appended to the (collapsible)
    /// league list, so the cup link always stays visible and never hides
    /// behind the "more leagues" toggle.
    fn cup_section(p: &MenuParams, cup: (&str, &str)) -> MenuSection {
        let (name, slug) = cup;
        let url = format!("/{}/cups/{}", p.lang, slug);
        let active = p.current_path == url || p.current_path.starts_with(&format!("{}/", url));
        MenuSection::plain(vec![MenuItem {
            active,
            title: name.to_string(),
            url,
            icon: "fa-trophy".to_string(),
        }])
    }

    /// Build the grouped-competition playoffs menu section (MLS Cup Playoffs,
    /// Torneo Apertura/Clausura, …): one entry per playoff, each linking to
    /// the dedicated `/playoffs/{slug}` bracket page. Kept standalone beside
    /// the cup section for the same reason — the links never hide behind the
    /// "more leagues" toggle. `None` when the country runs no playoffs.
    fn playoffs_section(p: &MenuParams, playoffs: &[(&str, &str)]) -> Option<MenuSection> {
        if playoffs.is_empty() {
            return None;
        }
        let items: Vec<MenuItem> = playoffs
            .iter()
            .map(|(name, slug)| {
                let url = format!("/{}/playoffs/{}", p.lang, slug);
                let active =
                    p.current_path == url || p.current_path.starts_with(&format!("{}/", url));
                MenuItem {
                    active,
                    title: name.to_string(),
                    url,
                    icon: "fa-trophy".to_string(),
                }
            })
            .collect();
        Some(MenuSection::plain(items))
    }

    pub fn league_menu(
        p: &MenuParams,
        country_leagues: &[(&str, &str)],
        cup: Option<(&str, &str)>,
        playoffs: &[(&str, &str)],
    ) -> Vec<MenuSection> {
        let mut sections = p.home_and_country_sections(!country_leagues.is_empty());

        if !country_leagues.is_empty() {
            sections.push(Self::leagues_section(p, country_leagues));
        }
        if let Some(c) = cup {
            sections.push(Self::cup_section(p, c));
        }
        if let Some(s) = Self::playoffs_section(p, playoffs) {
            sections.push(s);
        }

        sections.push(Self::watchlist_section(p.i18n, p.lang, p.current_path));
        sections
    }

    /// Left-menu for the domestic-cup page. Same competition layout as
    /// `league_menu` (the country's league pyramid plus the cup), with the cup
    /// itself marked active via `current_path`. The cup has no transfers/awards
    /// sub-pages, so those league-only links are omitted.
    pub fn cup_menu(
        p: &MenuParams,
        _cup_slug: &str,
        country_leagues: &[(&str, &str)],
        cup_name: &str,
        playoffs: &[(&str, &str)],
        continent_id: u32,
    ) -> Vec<MenuSection> {
        let mut sections = p.home_and_country_sections(!country_leagues.is_empty());
        if !country_leagues.is_empty() {
            sections.push(Self::leagues_section(p, country_leagues));
        }
        sections.push(Self::cup_section(p, (cup_name, _cup_slug)));
        if let Some(s) = Self::playoffs_section(p, playoffs) {
            sections.push(s);
        }
        if let Some(s) = Self::continental_section(p.i18n, p.lang, p.current_path, continent_id) {
            sections.push(s);
        }
        sections.push(Self::national_section(p.i18n, p.lang, p.current_path));
        sections.push(Self::watchlist_section(p.i18n, p.lang, p.current_path));
        sections
    }

    /// Left-menu for the playoff bracket/history pages. Same competition
    /// layout as `cup_menu` (league pyramid, domestic cup, the country's
    /// playoffs), with the current playoff marked active via `current_path`.
    pub fn playoff_menu(
        p: &MenuParams,
        country_leagues: &[(&str, &str)],
        cup: Option<(&str, &str)>,
        playoffs: &[(&str, &str)],
        continent_id: u32,
    ) -> Vec<MenuSection> {
        let mut sections = p.home_and_country_sections(!country_leagues.is_empty());
        if !country_leagues.is_empty() {
            sections.push(Self::leagues_section(p, country_leagues));
        }
        if let Some(c) = cup {
            sections.push(Self::cup_section(p, c));
        }
        if let Some(s) = Self::playoffs_section(p, playoffs) {
            sections.push(s);
        }
        if let Some(s) = Self::continental_section(p.i18n, p.lang, p.current_path, continent_id) {
            sections.push(s);
        }
        sections.push(Self::national_section(p.i18n, p.lang, p.current_path));
        sections.push(Self::watchlist_section(p.i18n, p.lang, p.current_path));
        sections
    }

    pub fn team_menu(
        p: &MenuParams,
        neighbor_teams: &[(&str, &str)],
        leagues: &[(&str, &str)],
    ) -> Vec<MenuSection> {
        let mut sections = p.home_and_country_sections(!leagues.is_empty());

        if !leagues.is_empty() {
            sections.push(MenuSection::collapsible_after_two(
                leagues
                    .iter()
                    .map(|(league_name, league_slug)| {
                        let league_url =
                            LeagueAddress::new(p.country_slug, league_slug).url(p.lang);
                        MenuItem {
                            active: false,
                            title: league_name.to_string(),
                            url: league_url,
                            icon: "fa-trophy".to_string(),
                        }
                    })
                    .collect(),
            ));
        }

        if !neighbor_teams.is_empty() {
            sections.push(MenuSection::plain(
                neighbor_teams
                    .iter()
                    .map(|(name, slug)| {
                        let url = format!("/{}/teams/{}", p.lang, slug);
                        let is_active = p.current_path == url
                            || p.current_path.starts_with(&format!("{}/", url));
                        MenuItem {
                            active: is_active,
                            title: name.to_string(),
                            url,
                            icon: "fa-light fa-people-group".to_string(),
                        }
                    })
                    .collect(),
            ));
        }

        sections.push(Self::watchlist_section(p.i18n, p.lang, p.current_path));

        sections
    }

    pub fn country_menu(
        p: &MenuParams,
        country_leagues: &[(&str, &str)],
        cup: Option<(&str, &str)>,
        playoffs: &[(&str, &str)],
        continent_id: u32,
    ) -> Vec<MenuSection> {
        let mut sections = p.home_and_country_sections(!country_leagues.is_empty());

        if !country_leagues.is_empty() {
            sections.push(Self::leagues_section(p, country_leagues));
        }
        if let Some(c) = cup {
            sections.push(Self::cup_section(p, c));
        }
        if let Some(s) = Self::playoffs_section(p, playoffs) {
            sections.push(s);
        }

        if let Some(s) = Self::continental_section(p.i18n, p.lang, p.current_path, continent_id) {
            sections.push(s);
        }
        sections.push(Self::national_section(p.i18n, p.lang, p.current_path));
        sections.push(Self::watchlist_section(p.i18n, p.lang, p.current_path));

        sections
    }

    #[allow(dead_code)]
    pub fn match_menu(i18n: &I18n, lang: &str, current_path: &str) -> Vec<MenuSection> {
        let mut sections = vec![Self::home_section(i18n, lang)];
        sections.push(Self::search_section(i18n, lang, current_path));
        sections.push(Self::watchlist_section(i18n, lang, current_path));
        sections
    }

    /// The continental-club-competition menu section (Champions / Europa /
    /// Conference League + Copa Libertadores), shared by every continental
    /// page's left menu.
    fn club_competitions_section(i18n: &I18n, lang: &str, current_path: &str) -> MenuSection {
        let cl_url = format!("/{}/champions-league", lang);
        let el_url = format!("/{}/europa-league", lang);
        let conf_url = format!("/{}/conference-league", lang);
        let copa_url = format!("/{}/copa-libertadores", lang);
        MenuSection::plain(vec![
            MenuItem {
                active: current_path == cl_url,
                title: i18n.t("champions_league").to_string(),
                url: cl_url,
                icon: "fa-trophy".to_string(),
            },
            MenuItem {
                active: current_path == el_url,
                title: i18n.t("europa_league").to_string(),
                url: el_url,
                icon: "fa-trophy".to_string(),
            },
            MenuItem {
                active: current_path == conf_url,
                title: i18n.t("conference_league").to_string(),
                url: conf_url,
                icon: "fa-trophy".to_string(),
            },
            MenuItem {
                active: current_path == copa_url,
                title: i18n.t("copa_libertadores").to_string(),
                url: copa_url,
                icon: "fa-trophy".to_string(),
            },
        ])
    }

    fn continental_competitions_menu(
        i18n: &I18n,
        lang: &str,
        current_path: &str,
    ) -> Vec<MenuSection> {
        vec![
            Self::home_section(i18n, lang),
            Self::search_section(i18n, lang, current_path),
            Self::club_competitions_section(i18n, lang, current_path),
            Self::national_section(i18n, lang, current_path),
            Self::watchlist_section(i18n, lang, current_path),
        ]
    }

    pub fn champions_league_menu(i18n: &I18n, lang: &str, current_path: &str) -> Vec<MenuSection> {
        Self::continental_competitions_menu(i18n, lang, current_path)
    }

    pub fn europa_league_menu(i18n: &I18n, lang: &str, current_path: &str) -> Vec<MenuSection> {
        Self::continental_competitions_menu(i18n, lang, current_path)
    }

    pub fn conference_league_menu(i18n: &I18n, lang: &str, current_path: &str) -> Vec<MenuSection> {
        Self::continental_competitions_menu(i18n, lang, current_path)
    }

    pub fn copa_libertadores_menu(i18n: &I18n, lang: &str, current_path: &str) -> Vec<MenuSection> {
        Self::continental_competitions_menu(i18n, lang, current_path)
    }

    /// Left menu for the national-competitions section: home, search, the
    /// continental club competitions, then one entry per national-team
    /// competition (World Cup, Euro, Copa America, AFCON, ...), each linking
    /// to its own page. Falls back to a single overview link when the list
    /// is empty.
    pub fn national_competitions_menu(
        i18n: &I18n,
        lang: &str,
        current_path: &str,
        competitions: &[NationalCompetitionLink],
    ) -> Vec<MenuSection> {
        let mut sections = vec![
            Self::home_section(i18n, lang),
            Self::search_section(i18n, lang, current_path),
            Self::club_competitions_section(i18n, lang, current_path),
        ];

        if competitions.is_empty() {
            sections.push(Self::national_section(i18n, lang, current_path));
        } else {
            let items: Vec<MenuItem> = competitions
                .iter()
                .map(|c| {
                    let url = format!("/{}/national-competitions/{}", lang, c.slug);
                    MenuItem {
                        active: current_path == url,
                        title: c.title.clone(),
                        url,
                        icon: "fa-flag".to_string(),
                    }
                })
                .collect();
            sections.push(MenuSection::plain(items));
        }

        sections.push(Self::watchlist_section(i18n, lang, current_path));
        sections
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::country::builder::CountryBuilder;
    use core::league::{DayMonthPeriod, LeagueCollection, LeagueGroup, LeagueSettings};

    fn league(id: u32, slug: &str, tier: u8, level: u8, friendly: bool) -> League {
        League::new(
            id,
            slug.to_string(),
            slug.to_string(),
            1,
            5_000,
            LeagueSettings {
                season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                tier,
                promotion_spots: 0,
                relegation_spots: 0,
                league_group: (level > 0).then(|| LeagueGroup {
                    name: format!("Group {level}"),
                    competition: "Test League".to_string(),
                    total_groups: 2,
                    level,
                    playoff: None,
                }),
                split_season: false,
            },
            friendly,
        )
    }

    #[test]
    fn league_menu_lists_divisions_in_pyramid_order() {
        let country = CountryBuilder::new()
            .id(1)
            .code("pt".to_string())
            .slug("portugal".to_string())
            .name("Portugal".to_string())
            .continent_id(1)
            .leagues(LeagueCollection::new(vec![
                league(170, "primeira-liga", 1, 0, false),
                league(61, "second-league", 2, 0, false),
                league(63, "liga-3-sul", 3, 0, false),
                league(62, "liga-3-norte", 3, 0, false),
                league(64, "ranked-below", 3, 1, false),
                league(65, "youth", 1, 0, true),
            ]))
            .clubs(vec![])
            .build()
            .unwrap();

        let listed = Menus::country_leagues(&country);

        assert_eq!(
            listed,
            vec![
                ("primeira-liga", "primeira-liga"),
                ("second-league", "second-league"),
                ("liga-3-norte", "liga-3-norte"),
                ("liga-3-sul", "liga-3-sul"),
                ("ranked-below", "ranked-below"),
            ]
        );
    }
}
