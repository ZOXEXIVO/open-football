use super::*;
use crate::player::PlayerRoutes;
use core::club::player::statistics::{
    AppearanceCompetition, AppearanceContext, AppearanceEvidence,
};
use core::continent::competitions::CHAMPIONS_LEAGUE_SLUG;
use core::r#match::{PlayerMatchEndStats, TeamScore};
use core::{InternationalStatistics, MatchHistoryItem, NationalTeamLevel};

struct Pages {
    overview: String,
    history: String,
    matches: String,
}

impl Pages {
    fn read(p: &Player, team: Side, fixtures: &[(Side, u32, u8)], lang: &str) -> Self {
        let mut data = world(p.clone(), Some(team), d(2026, 8, 29), false);
        for &(side, day, conceded) in fixtures {
            let item = MatchHistoryItem::new(
                d(2026, 8, day).and_hms_opt(15, 0, 0).unwrap(),
                BARI.0,
                (
                    TeamScore::new(side.0),
                    TeamScore::new_with_score(BARI.0, conceded),
                ),
            )
            .with_venue(true)
            .with_fixture(format!("{}-{day}", side.3).into(), side.5, None)
            .with_starting_eleven(vec![(p.id, p.position())]);
            data.team_mut(side.0).unwrap().match_history.add(item);
        }
        Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let router = PlayerRoutes::create().with_state(state(data));
                let read = |path: &str| {
                    let uri = format!("/{lang}/players/{}{path}", p.slug());
                    let request = Request::get(uri).body(Body::empty()).unwrap();
                    let router = router.clone();
                    async move {
                        let response = router.oneshot(request).await.unwrap();
                        assert_eq!(response.status(), StatusCode::OK);
                        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
                        String::from_utf8(bytes.to_vec()).unwrap()
                    }
                };
                let pages = Self {
                    overview: read("").await,
                    history: read("/history").await,
                    matches: read("/matches").await,
                };
                assert_eq!(pages.rows(), Self::statistics(&read("").await));
                pages
            })
    }

    fn statistics(html: &str) -> Vec<[&str; 5]> {
        html.split_once("<table class=\"fm-stats\">")
            .unwrap()
            .1
            .split_once("</table>")
            .unwrap()
            .0
            .split("<tr>")
            .skip(2)
            .map(|row| {
                let cells: Vec<_> = row
                    .split("<td>")
                    .skip(1)
                    .map(|s| s.split_once("</td>").unwrap().0)
                    .collect();
                [
                    cells[0],
                    cells[1],
                    cells[2],
                    cells[3],
                    *cells.last().unwrap(),
                ]
            })
            .collect()
    }

    fn rows(&self) -> Vec<[&str; 5]> {
        Self::statistics(&self.overview)
    }

    fn check_fixtures(&self, fixtures: &[(Side, u32, u8)]) {
        let matches: Vec<_> = self
            .matches
            .split("<td class=\"sch-comp\">")
            .skip(1)
            .collect();
        assert_eq!(matches.len(), fixtures.len());
        for (row, &(team, _, conceded)) in matches.iter().zip(fixtures) {
            assert_eq!(row.split_once("</td>").unwrap().0, team.info().league_name);
            assert!(
                row.split_once("</tr>")
                    .unwrap()
                    .0
                    .contains(&format!(">0 - {conceded}<"))
            );
        }
    }

    fn history_rows(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.history
            .split_once("fm-stats fm-history-table")
            .unwrap()
            .1
            .split_once("<tbody>")
            .unwrap()
            .1
            .split_once("</tbody>")
            .unwrap()
            .0
            .split("<tr class=\"")
            .skip(1)
            .collect::<Vec<_>>()
            .into_iter()
    }
}

impl Side {
    fn keeper_appearance(self, p: &mut Player, date: NaiveDate, fixture: String, opponent: u32) {
        let slug = self.info().league_slug;
        p.friendly_source_slug = Some(slug.clone());
        p.friendly_statistics
            .add_appearance_evidence(AppearanceEvidence {
                context: Arc::new(AppearanceContext {
                    fixture_id: Some(fixture.into()),
                    date: Some(date),
                    season: 2026,
                    cup_edition: None,
                    club_id: Some(self.1),
                    national_side: None,
                    team_id: Some(self.0),
                    team_type: Some(self.4),
                    side: self.info(),
                    competition: Some(AppearanceCompetition::Friendly),
                    competition_slug: slug,
                    round: None,
                    opponent_team_id: Some(opponent),
                    opponent_reputation: None,
                    league_reputation: None,
                    standard: None,
                }),
                position: Some(p.position()),
                performance: None,
                appearances: 1,
                starts: Some(1),
                minutes: Some(90),
                is_loan: p.is_on_loan(),
            });
    }

    fn keeper_start(self, p: &mut Player, day: u32, conceded: u8, rating: f32) {
        self.keeper_appearance(p, d(2026, 8, day), format!("{}-{day}", self.3), BARI.0);
        let stats = PlayerMatchEndStats::neutral(p.position().position_group(), 90, rating);
        p.friendly_statistics
            .record_match_line(&stats, rating, true, false, true, conceded);
    }

    fn check_keeper(
        self,
        p: &Player,
        main: Side,
        fee: &str,
        expected: [&str; 5],
        fixtures: &[(Side, u32, u8)],
    ) {
        let pages = Pages::read(p, self, fixtures, "en");
        pages.check_fixtures(fixtures);
        assert_eq!(
            pages.rows(),
            [
                [
                    self.info().league_name.as_str(),
                    expected[0],
                    expected[1],
                    expected[2],
                    expected[4]
                ],
                [main.info().league_name.as_str(), "0", "0", "0", "-"],
            ]
        );
        let mut rows = pages.history_rows();
        let season = rows.next().unwrap();
        assert!(cell(season, "season").ends_with("2026/27"));
        assert!(cell(season, "club").contains(main.2));
        assert_eq!(cell(season, "fee"), fee);
        assert_eq!(counters(season), ["0", "0", "0", "0", "-"]);
        let senior = rows.next().unwrap();
        assert_eq!(cell(senior, "league"), main.info().league_name);
        assert_eq!(cell(senior, "stat"), "0");
        let youth = rows.next().unwrap();
        assert!(youth.starts_with("fm-history-breakdown-row") && youth.contains("hidden>"));
        assert_eq!(cell(youth, "league"), self.info().league_name);
        assert_eq!(counters(youth), expected);
        let footer = rows.next_back().unwrap();
        assert!(footer.starts_with("fm-totals-row"));
        assert_eq!(counters(footer), ["0", "0", "0", "0", "-"]);
        assert!(rows.all(|r| cell(r, "stat") == "0"));
    }
}

#[test]
fn nava_and_ribak_keep_youth_starts_under_their_clubs() {
    let mut nava = PerformanceFixture::player(1, "Nava", PlayerPositionType::Goalkeeper);
    start(&mut nava, U18, SPARTAK, d(2026, 8, 1), 0.0);
    nava.on_intra_club_move(&SPARTAK.info(), &U19.info(), true, false, d(2026, 8, 2));
    U19.keeper_start(&mut nava, 7, 0, 6.60);
    U19.keeper_start(&mut nava, 21, 2, 6.10);
    let fixtures = [(U19, 7, 0), (U19, 21, 2), (U19, 28, 1)];
    U19.check_keeper(
        &nava,
        SPARTAK,
        "Loan",
        ["2", "2", "1", "0", "6.35"],
        &fixtures[..2],
    );
    U19.keeper_start(&mut nava, 28, 1, 6.23);
    U19.check_keeper(
        &nava,
        SPARTAK,
        "Loan",
        ["3", "3", "1", "0", "6.31"],
        &fixtures,
    );

    let mut ribak = PerformanceFixture::player(2, "Ribak", PlayerPositionType::Goalkeeper);
    ribak
        .statistics_history
        .seed_initial_team(&JUVE.info(), d(2026, 8, 1), false);
    U18.keeper_start(&mut ribak, 21, 1, 6.50);
    U18.check_keeper(
        &ribak,
        JUVE,
        "",
        ["1", "1", "0", "0", "6.50"],
        &[(U18, 21, 1)],
    );
}

#[test]
fn nava_loan_keeps_all_five_starts_after_two_juventus_seasons() {
    let mut p = PerformanceFixture::player(2_000_386_590, "Nava", PlayerPositionType::Goalkeeper);
    for year in [2024, 2025] {
        visit(&mut p, year, JUVE, false, 0);
    }
    start(&mut p, U18, SPARTAK, d(2026, 8, 1), 0.0);
    p.on_intra_club_move(&SPARTAK.info(), &U19.info(), true, false, d(2026, 8, 2));
    // The existing career has an aggregate plus five dated team sheets.
    // It predates the new live competition entries.
    p.friendly_statistics = PlayerStatistics {
        played: 5,
        conceded: 9,
        clean_sheets: 1,
        average_rating: 5.83,
        ..Default::default()
    };
    for (date, home, away) in [
        (d(2026, 8, 7), 99100014, 99100004),
        (d(2026, 8, 21), 99100004, 99100010),
        (d(2026, 8, 28), 99100020, 99100004),
        (d(2026, 10, 2), 99100016, 99100004),
        (d(2026, 10, 16), 99100004, 99100008),
    ] {
        let opponent = if home == 99100004 { away } else { home };
        U19.keeper_appearance(&mut p, date, format!("{date}_{home}_{away}"), opponent);
    }
    let table = render(&p, Some(U19), d(2026, 11, 21), false, "en");
    let rows: Vec<_> = table
        .split_once("<tbody>")
        .unwrap()
        .1
        .split("<tr class=\"")
        .skip(1)
        .collect();
    assert_eq!(rows.len(), 8);
    assert!(cell(rows[0], "season").ends_with("2026/27"));
    assert!(cell(rows[0], "club").contains(">Spartak Moscow</a>"));
    assert_eq!(cell(rows[0], "fee"), "Loan");
    assert_eq!(cell(rows[1], "league"), "Premier League");
    assert_eq!(cell(rows[2], "league"), "Premier League U19");
    assert_eq!(counters(rows[2]), ["5", "9", "1", "0", "5.83"]);
    for (i, row) in rows.iter().enumerate() {
        if i != 2 {
            assert_eq!(counters(row), ["0", "0", "0", "0", "-"]);
        }
    }
}

#[test]
fn each_youth_competition_follows_the_club_that_fielded_the_keeper() {
    let mut p = PerformanceFixture::player(3, "Traveller", PlayerPositionType::Goalkeeper);
    p.statistics_history
        .seed_initial_team(&JUVE.info(), d(2026, 8, 1), false);
    let fixtures = [(U18, 7, 1), (U19, 21, 2), (U19, 28, 0)];
    U18.keeper_start(&mut p, 7, 1, 6.50);
    U18.check_keeper(&p, JUVE, "", ["1", "1", "0", "0", "6.50"], &fixtures[..1]);
    start(&mut p, JUVE, SPARTAK, d(2026, 8, 14), 0.0);
    U19.keeper_start(&mut p, 21, 2, 6.0);
    U19.keeper_start(&mut p, 28, 0, 8.0);
    let pages = Pages::read(&p, SPARTAK, &fixtures, "en");
    pages.check_fixtures(&fixtures);
    assert_eq!(
        pages.rows(),
        [
            ["Serie A U18", "1", "1", "0", "6.50"],
            ["Premier League U19", "2", "2", "1", "7.00"],
            ["Premier League", "0", "0", "0", "-"],
        ]
    );
    let mut rows = pages.history_rows();
    for (team, youth, figures) in [
        (SPARTAK, U19, ["2", "2", "1", "0", "7.00"]),
        (JUVE, U18, ["1", "1", "0", "0", "6.50"]),
    ] {
        let season = rows.next().unwrap();
        assert!(cell(season, "club").contains(&format!(">{}</a>", team.2)));
        assert_eq!(counters(season), ["0", "0", "0", "0", "-"]);
        let senior = rows.next().unwrap();
        assert_eq!(cell(senior, "league"), team.info().league_name);
        assert_eq!(cell(senior, "stat"), "0");
        let line = rows.next().unwrap();
        assert_eq!(cell(line, "league"), youth.info().league_name);
        assert_eq!(counters(line), figures);
    }
    assert_eq!(counters(rows.next().unwrap()), ["0", "0", "0", "0", "-"]);
    assert!(rows.next().is_none());
}

#[test]
fn competition_rows_order_youth_cups_senior_leagues_then_caps() {
    let mut p = PerformanceFixture::player(4, "International", PlayerPositionType::Goalkeeper);
    p.statistics_history
        .seed_initial_team(&JUVE.info(), d(2026, 8, 1), false);
    U18.keeper_start(&mut p, 7, 1, 6.5);
    p.statistics = games(3, 0);
    start(&mut p, JUVE, SPARTAK, d(2026, 8, 14), 0.0);
    U19.keeper_start(&mut p, 21, 0, 7.5);
    p.statistics = games(4, 0);
    p.cup_statistics_by_competition.push(CompetitionStatistics {
        competition_slug: CHAMPIONS_LEAGUE_SLUG.into(),
        statistics: games(2, 0),
    });
    cup(&mut p, 1, 0);
    p.international_statistics.push(InternationalStatistics {
        season_start_year: 2026,
        level: NationalTeamLevel::Under21,
        country_id: 1,
        competition_name: "UEFA U21 Championship".into(),
        statistics: games(1, 0),
    });
    let pages = Pages::read(&p, SPARTAK, &[], "en");
    let lines: Vec<_> = pages.rows().into_iter().map(|r| (r[0], r[1])).collect();
    assert_eq!(
        lines,
        [
            ("Serie A U18", "1"),
            ("Premier League U19", "1"),
            ("Svenska Cupen", "1"),
            ("Champions League", "2"),
            ("Serie A", "3"),
            ("Premier League", "4"),
            ("UEFA U21 Championship", "1"),
        ]
    );
}

#[test]
fn an_unnamed_friendly_uses_the_localized_label_even_at_a_club_with_youth_teams() {
    let mut p = PerformanceFixture::player(5, "Senior", PlayerPositionType::Goalkeeper);
    p.statistics_history
        .seed_initial_team(&JUVE.info(), d(2026, 8, 1), false);
    let empty = Pages::read(&p, JUVE, &[], "ru");
    assert_eq!(empty.rows(), [["Serie A", "0", "0", "0", "-"]]);
    p.friendly_statistics = games(1, 0);
    let pages = Pages::read(&p, JUVE, &[], "ru");
    assert_eq!(
        pages.rows(),
        [
            ["Товарищеский", "1", "0", "0", "-"],
            ["Serie A", "0", "0", "0", "-"],
        ]
    );
    assert_eq!(
        cell(pages.history_rows().nth(2).unwrap(), "league"),
        "Товарищеский"
    );
}
