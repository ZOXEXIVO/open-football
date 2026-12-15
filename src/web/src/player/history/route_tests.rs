mod competitions;

use super::routes::PlayerHistoryRoutes;
use super::*;
use crate::shared::performance_fixture::PerformanceFixture;
use crate::{AiConfig, EventI18nManager, I18nManager, NewsI18nManager, WorkerRegistry, World};
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use chrono::{NaiveDate, NaiveTime};
use core::club::ClubAcademy;
use core::club::player::statistics::LoanReturnCause;
use core::competitions::global::GlobalCompetitions;
use core::continent::Continent;
use core::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings, Season};
use core::shared::Location;
use core::{
    Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, CompetitionStatistics, Country,
    PlayerClubContract, PlayerCollection, PlayerPositionType, RetirementReason, StaffCollection,
    TeamCollection, TeamInfo, TeamReputation, TeamType, TrainingSchedule,
};
use database::{DatabaseEntity, DatabaseLoader};
use std::sync::{Arc, OnceLock};
use tokio::runtime::Builder;
use tower::ServiceExt;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

#[derive(Copy, Clone)]
struct Side(u32, u32, &'static str, &'static str, TeamType, u32);

const JUVE: Side = Side(10, 1, "Juventus", "juventus", TeamType::Main, 1);
const U18: Side = Side(11, 1, "Juventus U18", "juventus-u18", TeamType::U18, 6);
const SWE: Side = Side(20, 2, "Östersund", "ostersund", TeamType::Main, 2);
const B: Side = Side(21, 2, "Östersund B", "ostersund-b", TeamType::B, 4);
const U20: Side = Side(22, 2, "Östersund U20", "ostersund-u20", TeamType::U20, 2);
const BARI: Side = Side(30, 3, "Bari", "bari", TeamType::Main, 3);
const SPARTAK: Side = Side(40, 4, "Spartak Moscow", "spartak-moscow", TeamType::Main, 7);
const U19: Side = Side(
    41,
    4,
    "Spartak Moscow U19",
    "spartak-moscow-u19",
    TeamType::U19,
    8,
);
const DIVISIONS: [(&str, &str); 8] = [
    ("Serie A", "serie-a"),
    ("Superettan", "superettan"),
    ("Serie B", "serie-b"),
    ("Division 2", "division-two"),
    ("Svenska Cupen", "svenska-cupen"),
    ("Serie A U18", "serie-a-u18"),
    ("Premier League", "russian-premier-league"),
    ("Premier League U19", "russian-premier-league-u19"),
];

impl Side {
    fn info(self) -> TeamInfo {
        let (name, slug) = DIVISIONS[self.5 as usize - 1];
        TeamInfo {
            name: self.2.into(),
            slug: self.3.into(),
            reputation: 500,
            league_name: name.into(),
            league_slug: slug.into(),
        }
    }

    fn team(self, players: Vec<Player>) -> Team {
        Team::builder()
            .id(self.0)
            .league_id(Some(self.5))
            .club_id(self.1)
            .name(self.2.into())
            .slug(self.3.into())
            .team_type(self.4)
            .players(PlayerCollection::new(players))
            .staffs(StaffCollection::new(Vec::new()))
            .reputation(TeamReputation::new(500, 500, 500))
            .training_schedule(TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            ))
            .build()
            .unwrap()
    }
}

fn league(index: usize, (name, slug): (&str, &str)) -> League {
    let (a, b, c, e) = match index {
        1 | 3 | 4 => (1, 4, 10, 11),
        2 => (26, 8, 11, 6),
        _ => (20, 8, 28, 5),
    };
    League::new(
        index as u32 + 1,
        name.into(),
        slug.into(),
        if index >= 6 { 2 } else { 1 },
        5000,
        LeagueSettings {
            season_starting_half: DayMonthPeriod::new(a, b, 31, 12),
            season_ending_half: DayMonthPeriod::new(1, 1, c, e),
            tier: 1,
            promotion_spots: 0,
            relegation_spots: 0,
            league_group: None,
            split_season: false,
        },
        matches!(index, 5 | 7),
    )
}

fn world(player: Player, at: Option<Side>, date: NaiveDate, retired: bool) -> SimulatorData {
    let mut player = Some(player);
    let (clubs, russian_clubs): (Vec<_>, Vec<_>) = [JUVE, SWE, BARI, SPARTAK]
        .into_iter()
        .map(|main| {
            let teams = [JUVE, U18, SWE, B, U20, BARI, SPARTAK, U19]
                .into_iter()
                .filter(|s| s.1 == main.1)
                .map(|s| {
                    let players = if at.is_some_and(|t| t.0 == s.0) {
                        vec![player.take().unwrap()]
                    } else {
                        Vec::new()
                    };
                    s.team(players)
                })
                .collect();
            Club::new(
                main.1,
                main.2.into(),
                Location::new(if main.1 == SPARTAK.1 { 2 } else { 1 }),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(teams),
                ClubFacilities::default(),
            )
        })
        .partition(|club| club.id != SPARTAK.1);
    let (leagues, russian_leagues): (Vec<_>, Vec<_>) = DIVISIONS
        .into_iter()
        .enumerate()
        .map(|(i, d)| league(i, d))
        .partition(|league| league.country_id == 1);
    let mut country = Country::builder()
        .id(1)
        .code("it".into())
        .slug("italy".into())
        .name("Italy".into())
        .continent_id(1)
        .leagues(LeagueCollection::new(leagues))
        .clubs(clubs)
        .build()
        .unwrap();
    let russia = Country::builder()
        .id(2)
        .code("ru".into())
        .slug("russia".into())
        .name("Russia".into())
        .continent_id(1)
        .leagues(LeagueCollection::new(russian_leagues))
        .clubs(russian_clubs)
        .build()
        .unwrap();
    if retired {
        let mut p = player.take().unwrap();
        p.announce_retirement(date, RetirementReason::Age);
        country.retired_players.add(p);
    }
    let mut data = SimulatorData::new(
        date.and_hms_opt(12, 0, 0).unwrap(),
        vec![Continent::new(
            1,
            "Europe".into(),
            vec![country, russia],
            Vec::new(),
        )],
        GlobalCompetitions::new(Vec::new()),
    );
    if let Some(p) = player {
        data.free_agents.push(p);
    }
    data.reconcile_indexes();
    data
}

fn state(data: SimulatorData) -> GameAppData {
    static DATABASE: OnceLock<Arc<DatabaseEntity>> = OnceLock::new();
    static TEXT: OnceLock<Arc<I18nManager>> = OnceLock::new();
    let i18n = Arc::clone(TEXT.get_or_init(|| Arc::new(I18nManager::new())));
    GameAppData {
        database: Arc::clone(DATABASE.get_or_init(|| Arc::new(DatabaseLoader::load()))),
        world: World::start(Some(data), Arc::clone(&i18n)),
        news_i18n: Arc::new(NewsI18nManager::new()),
        events_i18n: Arc::new(EventI18nManager::new(&i18n)),
        i18n,
        workers: WorkerRegistry::empty(),
        ai: AiConfig::new(),
    }
}

fn render(player: &Player, at: Option<Side>, date: NaiveDate, retired: bool, lang: &str) -> String {
    let uri = format!("/{lang}/players/{}/history", player.slug());
    let data = world(player.clone(), at, date, retired);
    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async move {
            let response = PlayerHistoryRoutes::create()
                .with_state(state(data))
                .oneshot(Request::get(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let html = String::from_utf8(bytes.to_vec()).unwrap();
            html.split_once("fm-stats fm-history-table")
                .unwrap()
                .1
                .split_once("</table>")
                .unwrap()
                .0
                .to_string()
        })
}

fn cell<'a>(row: &'a str, kind: &str) -> &'a str {
    row.split_once(&format!("<td class=\"sq-{kind}\">"))
        .unwrap()
        .1
        .split_once("</td>")
        .unwrap()
        .0
        .trim()
}

fn counters(row: &str) -> Vec<&str> {
    row.split("<td class=\"sq-stat\">")
        .skip(1)
        .map(|s| s.split_once("</td>").unwrap().0)
        .collect()
}

type Row<'a> = (&'a str, Side, &'a str, u16, u16);

/// Compare visible links only, never the aria-hidden width copies. Consume
/// each expansion directly after its parent, then check the single footer.
fn check(html: &str, lang: &str, expected: &[Row<'_>]) {
    let mut rows = html
        .split_once("<tbody>")
        .unwrap()
        .1
        .split("<tr class=\"")
        .skip(1);
    let mut total = 0;
    for &(year, side, fee, games, cup) in expected {
        let row = rows.next().unwrap();
        assert!(row.starts_with("fm-history-row "), "{row}");
        assert!(cell(row, "season").ends_with(year), "{row}");
        assert!(
            cell(row, "club").contains(&format!(
                "<a href=\"/{lang}/teams/{}\">{}</a>",
                side.3, side.2
            )),
            "{row}"
        );
        let division = side.info();
        assert!(
            cell(row, "league").contains(&format!(
                "<a href=\"/{lang}/leagues/italy/{}\">{}</a>",
                division.league_slug, division.league_name
            )),
            "{row}"
        );
        assert_eq!(cell(row, "fee"), fee, "{row}");
        assert_eq!(cell(row, "stat"), games.to_string(), "{row}");
        total += games;
        for (label, count) in [
            (&*division.league_name, games - cup),
            ("Svenska Cupen", cup),
        ] {
            if label == "Svenska Cupen" && count == 0 {
                continue;
            }
            let line = rows.next().unwrap();
            assert!(line.starts_with("fm-history-breakdown-row"), "{line}");
            assert_eq!(cell(line, "league"), label);
            assert_eq!(cell(line, "stat"), count.to_string());
        }
    }
    let footer = rows.next().unwrap();
    assert!(footer.starts_with("fm-totals-row"), "{footer}");
    assert_eq!(cell(footer, "stat"), total.to_string());
    assert_eq!(rows.next(), None);
}

fn player() -> Player {
    PerformanceFixture::player(1, "Scarnato", PlayerPositionType::Striker)
}

fn games(n: u16, goals: u16) -> PlayerStatistics {
    PlayerStatistics {
        played: n,
        goals,
        ..Default::default()
    }
}

fn visit(p: &mut Player, year: u16, side: Side, loan: bool, count: u16) {
    p.statistics_history.append_to_ledger(
        year,
        &side.info(),
        PlayerStatCompetitionKind::League,
        loan,
        loan.then_some(0.0),
        None,
        None,
        games(count, 0),
    );
}

fn start(p: &mut Player, from: Side, to: Side, date: NaiveDate, charge: f64) {
    p.contract_loan = Some(
        PlayerClubContract::new_loan(1000, d(2028, 11, 10), from.1, from.0, to.1).starting_on(date),
    );
    p.statistics_history
        .seed_initial_team(&from.info(), date, false);
    p.on_loan(&from.info(), &to.info(), charge, date);
}

fn cup(p: &mut Player, count: u16, goals: u16) {
    p.cup_statistics_by_competition.push(CompetitionStatistics {
        competition_slug: "svenska-cupen".into(),
        statistics: games(count, goals),
    });
}

#[test]
fn scarnato_from_youth_departure_to_return() {
    let mut p = player();
    let date = d(2026, 8, 1);
    start(&mut p, U18, SWE, date, 0.0);
    let origin = ("2026/27", JUVE, "", 0, 0);
    let first = ("2026/27", SWE, "Loan", 14, 1);
    let second = ("2027/28", SWE, "Loan", 21, 1);
    check(
        &render(&p, Some(SWE), date, false, "en"),
        "en",
        &[("2026/27", SWE, "Loan", 0, 0), origin],
    );
    p.statistics = games(13, 3);
    cup(&mut p, 1, 1);
    p.on_season_end(Season::new(2026), &SWE.info(), d(2027, 4, 1));
    p.statistics = games(20, 5);
    cup(&mut p, 1, 0);
    let html = render(&p, Some(SWE), d(2027, 8, 15), false, "en");
    check(&html, "en", &[second, first, origin]);
    assert_eq!(
        counters(html.split_once("fm-totals-row").unwrap().1)[1],
        "9"
    );
    p.on_season_end(Season::new(2027), &SWE.info(), d(2028, 4, 1));
    check(
        &render(&p, Some(SWE), d(2028, 4, 1), false, "en"),
        "en",
        &[("2028/29", SWE, "Loan", 0, 0), second, first, origin],
    );
    p.statistics = games(4, 0);
    p.contract_loan = None;
    p.on_loan_return(
        &SWE.info(),
        &JUVE.info(),
        d(2028, 11, 10),
        LoanReturnCause::EndOfSpell,
    );
    check(
        &render(&p, Some(JUVE), d(2028, 11, 11), false, "en"),
        "en",
        &[
            ("2028/29", JUVE, "", 0, 0),
            ("2028/29", SWE, "Loan", 4, 0),
            second,
            first,
            origin,
        ],
    );
}

#[test]
fn older_juventus_and_both_spring_directions() {
    let mut p = player();
    visit(&mut p, 2025, JUVE, false, 15);
    start(&mut p, U18, SWE, d(2026, 8, 1), 0.0);
    p.statistics = games(14, 0);
    p.on_season_end(Season::new(2026), &SWE.info(), d(2027, 3, 1));
    cup(&mut p, 2, 0);
    let earlier = ("2025/26", JUVE, "", 15, 0);
    let first = ("2026/27", SWE, "Loan", 14, 0);
    let second = ("2027/28", SWE, "Loan", 2, 2);
    check(
        &render(&p, Some(SWE), d(2027, 3, 22), false, "en"),
        "en",
        &[second, first, earlier],
    );
    p.contract_loan = None;
    p.on_loan_return(
        &SWE.info(),
        &JUVE.info(),
        d(2027, 3, 25),
        LoanReturnCause::Recall,
    );
    p.statistics = games(3, 0);
    let returned = [second, first, ("2026/27", JUVE, "", 3, 0), earlier];
    check(
        &render(&p, Some(JUVE), d(2027, 4, 30), false, "en"),
        "en",
        &returned,
    );
    p.on_release(&JUVE.info(), d(2027, 5, 20));
    check(
        &render(&p, None, d(2027, 5, 21), false, "en"),
        "en",
        &returned,
    );

    let mut p = player();
    visit(&mut p, 2026, SWE, false, 18);
    p.statistics = games(5, 0);
    start(&mut p, SWE, BARI, d(2027, 3, 25), 0.0);
    p.statistics = games(8, 0);
    check(
        &render(&p, Some(BARI), d(2027, 5, 15), false, "en"),
        "en",
        &[
            ("2027/28", SWE, "", 5, 0),
            ("2026/27", BARI, "Loan", 8, 0),
            ("2026/27", SWE, "", 18, 0),
        ],
    );
}

#[test]
fn affiliate_and_senior_secondary_sides() {
    let mut p = player();
    p.statistics = games(4, 0);
    start(&mut p, JUVE, BARI, d(2026, 10, 1), 0.0);
    check(
        &render(&p, Some(BARI), d(2026, 10, 1), false, "en"),
        "en",
        &[("2026/27", BARI, "Loan", 0, 0), ("2026/27", JUVE, "", 4, 0)],
    );
    for side in [B, U20] {
        let mut p = player();
        visit(&mut p, 2026, JUVE, false, 0);
        visit(&mut p, 2026, SWE, true, 14);
        visit(&mut p, 2027, SWE, true, if side.0 == B.0 { 21 } else { 0 });
        visit(&mut p, 2027, side, true, 2);
        visit(&mut p, 2028, SWE, true, 4);
        let mut expected = vec![("2028/29", SWE, "Loan", 4, 0)];
        if side.0 == B.0 {
            expected.extend([
                ("2027/28", SWE, "Loan", 21, 0),
                ("2027/28", B, "Loan", 2, 0),
            ]);
        } else {
            expected.push(("2027/28", SWE, "Loan", 0, 0));
        }
        expected.extend([("2026/27", SWE, "Loan", 14, 0), ("2026/27", JUVE, "", 0, 0)]);
        check(
            &render(&p, None, d(2029, 4, 1), false, "en"),
            "en",
            &expected,
        );
    }
}

#[test]
fn unattached_and_retired_goalkeepers_keep_their_history() {
    for retired in [false, true] {
        let mut p = PerformanceFixture::player(1, "Keeper", PlayerPositionType::Goalkeeper);
        let date = d(2030, 8, 1);
        check(&render(&p, None, date, retired, "en"), "en", &[]);
        let mut stats = games(15, 0);
        stats.conceded = 11;
        stats.clean_sheets = 6;
        p.statistics_history.append_to_ledger(
            2027,
            &JUVE.info(),
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats,
        );
        let html = render(&p, None, date, retired, "en");
        check(&html, "en", &[("2027/28", JUVE, "", 15, 0)]);
        assert_eq!(
            &counters(html.split_once("fm-totals-row").unwrap().1)[..3],
            ["15", "11", "6"]
        );
    }
}

#[test]
fn buyouts_and_loan_charges_share_one_localized_fee_cell() {
    for (fee, label, loan_games) in [(2e6, "2M", 8), (0.0, "Free", 8), (2e6, "2M", 0)] {
        let mut p = player();
        visit(&mut p, 2025, JUVE, false, 15);
        start(&mut p, JUVE, BARI, d(2026, 9, 1), 150_000.0);
        p.statistics = games(loan_games, 0);
        p.contract_loan.as_mut().unwrap().loan_future_fee = Some(2_000_000);
        let prior = ("2025/26", JUVE, "", 15, 0);
        let plain = ("2026/27", BARI, "Loan", loan_games, 0);
        let date = d(2027, 1, 1);
        check(
            &render(&p, Some(BARI), date, false, "en"),
            "en",
            &[plain, prior],
        );
        p.on_loan_buyout(&BARI.info(), fee, date);
        p.contract_loan = None;
        let mut unknown = p.clone();
        unknown
            .statistics_history
            .current
            .iter_mut()
            .find(|e| !e.is_loan && e.departed_date.is_none())
            .unwrap()
            .transfer_fee = None;
        check(
            &render(&unknown, Some(BARI), date, false, "en"),
            "en",
            &[plain, prior],
        );
        let combined = format!("Loan + {label}");
        let annotated = ("2026/27", BARI, combined.as_str(), loan_games, 0);
        for _ in 0..2 {
            check(
                &render(&p, Some(BARI), date, false, "en"),
                "en",
                &[annotated, prior],
            );
        }
        let manager = I18nManager::new();
        let ru = manager.for_lang("ru");
        let text = format!(
            "{} + {}",
            ru.t("loan"),
            if fee == 0.0 { ru.t("fee_free") } else { "2M" }
        );
        let html = render(&p, Some(BARI), date, false, "ru");
        assert_eq!(cell(html.split_once("<tbody>").unwrap().1, "fee"), text);
        let mut same = p.clone();
        same.statistics = games(5, 0);
        check(
            &render(&same, Some(BARI), d(2027, 5, 2), false, "en"),
            "en",
            &[("2026/27", BARI, label, 5, 0), plain, prior],
        );
        p.on_season_end(Season::new(2026), &BARI.info(), d(2027, 8, 26));
        p.statistics = games(5, 0);
        check(
            &render(&p, Some(BARI), d(2027, 10, 1), false, "en"),
            "en",
            &[("2027/28", BARI, "", 5, 0), annotated, prior],
        );
    }
}

#[test]
fn historical_division_links_survive_a_move_to_another_league() {
    let mut p = player();
    let former = Side(BARI.0, BARI.1, BARI.2, BARI.3, BARI.4, 1);
    visit(&mut p, 2099, former, false, 12);
    p.statistics = games(3, 0);
    check(
        &render(&p, Some(BARI), d(2100, 10, 5), false, "en"),
        "en",
        &[("2100/01", BARI, "", 3, 0), ("2099/00", former, "", 12, 0)],
    );
}
