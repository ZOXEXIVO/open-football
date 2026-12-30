use crate::{
    I18n,
    views::{ClubCountryFlag, MenuSection, SubTitleFlag},
};
use askama::Template;
use core::SimulatorData;
use core::continent::competitions::{
    CompetitionStage, ContinentalLeague, ContinentalProfile, GroupTable, KnockoutTie,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct EditionQuery {
    pub year: Option<u16>,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "continental/index.html")]
pub(crate) struct CompetitionPage {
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
    pub path: String,
    pub edition: Edition,
}

#[derive(Default)]
pub(crate) struct Edition {
    years: Vec<u16>,
    selected_year: Option<u16>,
    stage: &'static str,
    groups: Vec<Group>,
    ties: Vec<Tie>,
    league: bool,
    champion: Option<ClubLink>,
}

struct Group {
    name: String,
    rows: Vec<Row>,
}

struct Row {
    club: ClubLink,
    flag: Option<ClubCountryFlag>,
    played: u8,
    won: u8,
    drawn: u8,
    lost: u8,
    gf: u8,
    ga: u8,
    points: u8,
    zone: &'static str,
}

struct ClubLink {
    name: String,
    slug: String,
}

struct Tie {
    stage: CompetitionStage,
    home: ClubLink,
    away: ClubLink,
    home_won: bool,
    away_won: bool,
    first: Option<(u8, u8)>,
    second: Option<(u8, u8)>,
    aggregate: Option<(u16, u16)>,
    shootout: Option<(u8, u8)>,
}

struct Round<'a> {
    stage: &'static str,
    single: bool,
    ties: &'a [Tie],
}

impl ClubLink {
    fn new(data: &SimulatorData, i18n: &I18n, id: u32) -> Self {
        if let Some(club) = data.club(id) {
            Self {
                name: club.name.clone(),
                slug: club
                    .teams
                    .main()
                    .map(|t| t.slug.clone())
                    .unwrap_or_default(),
            }
        } else {
            Self {
                name: i18n.t("unknown").to_string(),
                slug: String::new(),
            }
        }
    }
}

impl Tie {
    fn single(stage: CompetitionStage) -> bool {
        matches!(
            stage,
            CompetitionStage::Final | CompetitionStage::Qualifying
        )
    }

    /// Display every score in the order of the two links on this row.
    fn new(round: CompetitionStage, tie: &KnockoutTie, club: &impl Fn(u32) -> ClubLink) -> Self {
        let second = tie.leg2_score.map(|(a, b)| (b, a));
        let aggregate = tie
            .leg1_score
            .zip(second)
            .map(|((h, a), (hh, aa))| (u16::from(h) + u16::from(hh), u16::from(a) + u16::from(aa)));
        Self {
            stage: round,
            home: club(tie.home_team),
            away: club(tie.away_team),
            home_won: tie.winner == Some(tie.home_team),
            away_won: tie.winner == Some(tie.away_team),
            first: tie.leg1_score,
            second,
            aggregate,
            shootout: tie
                .shootout
                .map(|(a, b)| if Self::single(round) { (a, b) } else { (b, a) }),
        }
    }
}

impl Edition {
    /// Keep the draw order within each round and show the latest round first.
    fn rounds(&self) -> impl Iterator<Item = Round<'_>> {
        self.ties
            .chunk_by(|a, b| a.stage == b.stage)
            .rev()
            .map(|ties| Round {
                stage: Self::label(ties[0].stage, self.league),
                single: Tie::single(ties[0].stage),
                ties,
            })
    }

    fn label(stage: CompetitionStage, league: bool) -> &'static str {
        match stage {
            CompetitionStage::GroupStage if league => "league_phase",
            CompetitionStage::RoundOf32 if league => "playoffs",
            _ => stage.as_i18n_key(),
        }
    }

    fn zone(index: usize, league: bool) -> &'static str {
        if index < if league { 8 } else { 2 } {
            "zone-ucl"
        } else if league && index < 24 {
            "zone-uel"
        } else {
            ""
        }
    }

    fn tables(&mut self, groups: &[GroupTable], data: &SimulatorData, i18n: &I18n) {
        self.league = groups.len() == 1 && groups[0].rows.len() == 36;
        for (i, g) in groups.iter().enumerate() {
            let name = if self.league {
                i18n.t("league_phase").to_string()
            } else {
                i18n.t("group_name")
                    .replace("{letter}", &char::from(b'A' + i as u8).to_string())
            };
            let rows = g
                .rows
                .iter()
                .enumerate()
                .map(|(index, r)| Row {
                    club: ClubLink::new(data, i18n, r.team_id),
                    flag: ClubCountryFlag::for_club(data, r.team_id, i18n),
                    played: r.played,
                    won: r.won,
                    drawn: r.drawn,
                    lost: r.lost,
                    gf: r.gf,
                    ga: r.ga,
                    points: r.points,
                    zone: Self::zone(index, self.league),
                })
                .collect();
            self.groups.push(Group { name, rows });
        }
    }
}

impl CompetitionPage {
    pub(crate) fn edition<P: ContinentalProfile>(
        data: &SimulatorData,
        i18n: &I18n,
        competition: Option<&ContinentalLeague<P>>,
        year: Option<u16>,
    ) -> Edition {
        let mut page = Edition {
            selected_year: year,
            stage: "stage_not_started",
            ..Default::default()
        };
        let Some(cup) = competition else {
            return page;
        };
        let club = |id| ClubLink::new(data, i18n, id);
        page.years = cup
            .archive
            .iter()
            .map(|a| a.year)
            .chain([cup.season_year])
            .filter(|y| *y > 0)
            .collect();
        page.years.sort_unstable_by(|a, b| b.cmp(a));
        page.years.dedup();
        let year = year.unwrap_or(cup.season_year);
        let archive = cup.archive.iter().find(|a| a.year == year);
        let (groups, rounds, matches) = if let Some(a) = archive {
            page.stage = "stage_completed";
            page.champion = Some(club(a.champion));
            (&a.groups, &a.rounds, &a.matches)
        } else if year == cup.season_year {
            page.stage = Edition::label(cup.current_stage, cup.groups.len() == 1);
            (&cup.groups, &cup.previous_rounds, &cup.matches)
        } else {
            return page;
        };
        page.tables(groups, data, i18n);
        for (round, ties) in rounds {
            page.ties
                .extend(ties.iter().map(|tie| Tie::new(*round, tie, &club)));
        }
        if archive.is_none() {
            for game in matches
                .iter()
                .filter(|m| m.stage == CompetitionStage::Qualifying && m.result.is_none())
            {
                let pending = KnockoutTie::new(game.home_team, game.away_team);
                page.ties.push(Tie::new(game.stage, &pending, &club));
            }
            page.ties.extend(
                cup.knockout_round
                    .iter()
                    .map(|tie| Tie::new(cup.current_stage, tie, &club)),
            );
        }
        page
    }
}

#[cfg(test)]
mod route_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn league_boundaries_and_return_shootout_follow_display_order() {
        assert_eq!(
            [7, 8, 23, 24].map(|i| Edition::zone(i, true)),
            ["zone-ucl", "zone-uel", "zone-uel", ""]
        );
        assert_eq!(Edition::zone(2, false), "");
        let club = |id: u32| ClubLink {
            name: id.to_string(),
            slug: String::new(),
        };
        let mut tie = KnockoutTie::new(1, 2);
        tie.record_leg1(1, 0);
        let initial = Tie::new(CompetitionStage::RoundOf32, &tie, &club);
        assert!(!initial.home_won && !initial.away_won && initial.aggregate.is_none());
        tie.record_leg2_with_shootout(1, 0, Some((5, 4)));
        let row = Tie::new(CompetitionStage::RoundOf32, &tie, &club);
        assert_eq!(row.aggregate, Some((1, 1)));
        assert_eq!(row.shootout, Some((4, 5)));
        assert!(row.away_won && !row.home_won);
    }

    #[test]
    fn empty_draw_and_unknown_club_can_be_read_in_both_languages() {
        use crate::i18n::I18nManager;
        use chrono::NaiveDateTime;
        use core::competitions::global::GlobalCompetitions;
        use core::continent::competitions::{
            ChampionsLeague, ChampionsProfile, ContinentalArchive,
        };
        let data = SimulatorData::new(
            NaiveDateTime::default(),
            vec![],
            GlobalCompetitions::new(vec![]),
        );
        let translations = I18nManager::new();
        for code in ["en", "ru"] {
            let i18n = translations.for_lang(code);
            let empty = CompetitionPage::edition::<ChampionsProfile>(&data, &i18n, None, None);
            assert!(empty.groups.is_empty() && empty.ties.is_empty());
            let mut cup = ChampionsLeague::new();
            cup.season_year = 2026;
            cup.current_stage = CompetitionStage::GroupStage;
            cup.groups
                .push(GroupTable::new(&(1..=36).collect::<Vec<_>>()));
            let page = CompetitionPage::edition(&data, &i18n, Some(&cup), Some(2026));
            assert_eq!(page.groups.len(), 1);
            let unknown = &page.groups[0].rows[0].club;
            assert_eq!(unknown.name, i18n.t("unknown"));
            assert!(unknown.slug.is_empty());
            assert_ne!(i18n.t(page.stage), "league_phase");
            let mut final_tie = KnockoutTie::new(1, 2);
            final_tie.record_leg1(2, 2);
            final_tie.shootout = Some((4, 5));
            final_tie.winner = Some(2);
            cup.archive.push(ContinentalArchive {
                year: 2022,
                profile_version: 1,
                settled: true,
                final_date: NaiveDateTime::default().date(),
                champion: 2,
                runner_up: 1,
                contributions: Default::default(),
                groups: (0..8)
                    .map(|i| GroupTable::new(&[4 * i + 1, 4 * i + 2, 4 * i + 3, 4 * i + 4]))
                    .collect(),
                rounds: vec![(CompetitionStage::Final, vec![final_tie])],
                matches: Vec::new(),
            });
            let old = CompetitionPage::edition(&data, &i18n, Some(&cup), Some(2022));
            assert_eq!(old.groups.len(), 8);
            assert!(!old.league && old.champion.is_some());
            assert!(old.rounds().next().unwrap().single && old.ties[0].away_won);
            assert_eq!(old.ties[0].shootout, Some((4, 5)));
            assert_eq!(old.years, vec![2026, 2022]);
        }
    }
}
