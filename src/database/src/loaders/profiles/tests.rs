use super::CompiledDatabase;
use crate::DatabaseLoader;
use chrono::NaiveDate;
use core::competitions::rules::{ClubFormat, ProfileSource};
use core::continent::{
    CHAMPIONS_LEAGUE_ID, CONFERENCE_LEAGUE_ID, COPA_LIBERTADORES_ID, EUROPA_LEAGUE_ID,
};
use core::{AssociationId, CompetitionId, NationalTeamCompetitions, TeamLevel};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::{Value, json};
use std::io::Write;

#[test]
fn shipped_profiles_resolve_by_edition_and_football_affiliation() {
    let data = DatabaseLoader::load();
    let rules = &data.football_rules;
    let au = data.countries.iter().find(|c| c.code == "au").unwrap();
    assert_eq!(au.continent_id, 5);
    assert_eq!(rules.confederation(au.id), Some(4));
    let junior = rules.national(9001, 2028).unwrap();
    assert_eq!(junior.source, ProfileSource::Generated);
    assert_eq!(
        junior.birth_cutoff(2028),
        NaiveDate::from_ymd_opt(2005, 1, 1)
    );
    let id = rules.edition(CompetitionId::National(9001), 2028).unwrap();
    assert_eq!(id.level, TeamLevel::Under21);
    assert_eq!(id.association, AssociationId::Confederation(1));
    let wc = rules.national(1, 2026).unwrap();
    let legacy = rules.national(1, 2022).unwrap();
    assert_eq!(legacy.config.tournament.total_teams, 32);
    assert_eq!(legacy.config.profile_version, 1);
    assert_eq!(wc.config.profile_version, 2);
    assert_eq!(wc.config.tournament.total_teams, 48);
    assert_eq!(
        wc.config
            .qualifying
            .zones
            .iter()
            .map(|z| z.spots)
            .sum::<u32>(),
        46
    );
    assert_eq!(wc.playoff_places, 2);
    assert_eq!(
        wc.intercontinental.iter().map(|r| r.entrants).sum::<u32>(),
        6
    );
    assert_eq!(wc.hosts(2026), &[364, 379, 390]);
    assert!(wc.hosts(2030).is_empty());
    assert!(
        wc.hosts(2026)
            .iter()
            .all(|&id| rules.confederation(id) == Some(2))
    );
    let copa = rules.national(3, 2028).unwrap();
    assert_eq!(copa.guests, vec![374, 917496]);
    assert!(
        copa.guests
            .iter()
            .all(|&id| rules.confederation(id) == Some(2))
    );
    assert!(wc.guests.is_empty());
    assert!(rules.opening.entries.is_empty() && rules.opening.honours.is_empty());
}

#[test]
fn club_formats_retain_distinct_historical_and_current_routes() {
    let rules = &CompiledDatabase::get().rules;
    for (id, matches) in [
        (CHAMPIONS_LEAGUE_ID, 8),
        (EUROPA_LEAGUE_ID, 8),
        (CONFERENCE_LEAGUE_ID, 6),
        (COPA_LIBERTADORES_ID, 6),
    ] {
        let profile = |year| match &rules
            .club(CompetitionId::Continental(id), year)
            .unwrap()
            .format
        {
            ClubFormat::Continental(format) => format,
            _ => panic!("missing continental rules"),
        };
        assert_eq!((profile(2023).field, profile(2023).groups), (32, 8));
        let current = profile(2024);
        assert_eq!(current.matches_per_club, matches);
        if id == COPA_LIBERTADORES_ID {
            assert_eq!(current.groups, 8);
        } else {
            assert_eq!(
                (
                    current.field,
                    current.groups,
                    current.automatic,
                    current.playoff_teams
                ),
                (36, 1, 8, 16)
            );
        }
    }
    let league = |id| rules.club(CompetitionId::DomesticLeague(id), 2026).unwrap();
    let ClubFormat::League {
        settings,
        contested_promotions,
        playoff_entrants,
    } = &league(81).format
    else {
        panic!()
    };
    assert_eq!(
        (
            settings.promotion_spots - *contested_promotions,
            *playoff_entrants
        ),
        (2, 4)
    );
    let ClubFormat::League { settings, .. } = &league(2_000_310_001).format else {
        panic!()
    };
    assert_eq!(
        (settings.promotion_spots, settings.relegation_spots),
        (0, 0)
    );
    assert_eq!(
        settings
            .league_group
            .as_ref()
            .unwrap()
            .playoff
            .as_ref()
            .unwrap()
            .qualifiers_per_group,
        9
    );
}

#[test]
fn all_shipped_qualifying_route_calendars_finish_before_assembly() {
    let rules = &CompiledDatabase::get().rules;
    for (id, year) in [
        (1, 2022),
        (1, 2026),
        (1, 2030),
        (2, 2028),
        (3, 2028),
        (4, 2029),
        (9001, 2028),
    ] {
        let config = &rules.national(id, year).unwrap().config;
        let draw = NaiveDate::from_ymd_opt(i32::from(year) - 2, 9, 1).unwrap();
        let deadline = NaiveDate::from_ymd_opt(i32::from(year), 6, 1).unwrap();
        for zone in &config.qualifying.zones {
            let conf = zone.continent_id;
            let ids: Vec<_> = rules
                .affiliations
                .iter()
                .filter_map(|(&country, &association)| (association == conf).then_some(country))
                .collect();
            let mut competition = NationalTeamCompetitions::new(vec![config.clone()]);
            competition.check_new_cycles(draw, &ids, conf, rules);
            assert_eq!(competition.competitions.len(), 1);
            let edition = &competition.competitions[0];
            assert!(
                edition.draw_error.is_none(),
                "{} {year} {conf} {:?}",
                config.name,
                edition.draw_error
            );
            assert!(!edition.qualifying_groups.is_empty());
            assert!(
                edition
                    .qualifying_groups
                    .iter()
                    .flat_map(|group| &group.fixtures)
                    .all(|game| game.date < deadline)
            );
            if id == 3 {
                let entrants: Vec<_> = edition
                    .qualifying_groups
                    .iter()
                    .flat_map(|group| &group.team_country_ids)
                    .copied()
                    .collect();
                assert_eq!(entrants.len(), 12);
                assert!([374, 917496].iter().all(|id| entrants.contains(id)));
            }
        }
    }
}

struct Input;
impl Input {
    fn sample() -> Value {
        let countries: Vec<_> = (1..=5)
            .map(|id| {
                json!({
                    "id":id,"code":format!("x{id}"),"slug":"example","name":"Example",
                    "background_color":"","foreground_color":"","continent_id":2,
                    "reputation":0,"settings":{"pricing":{"price_level":1.0}}
                })
            })
            .collect();
        let date = |day| json!({"month":6,"day":day,"year_offset":2});
        json!({
            "version":"1.0", "countries":countries, "continents":[{"id":2,"name":"Region"}],
            "clubs":[], "players":[], "names":[], "national_competitions":[], "leagues":[],
            "football_rules":{"national":[{"from_year":2026,"version":8,"hosts":{"2026":[1]},
                "competition":{"id":74,"name":"Regional Cup","short_name":"RC","scope":"continental",
                    "continent_id":2,"cycle_years":2,"cycle_offset":0,
                    "qualifying":{"zones":[{"continent_id":2,"spots":4,"max_groups":2,"teams_per_group_target":2,
                        "qualifiers_per_group":["winner","runner_up"],"best_runners_up":0,"best_third_placed":0}]},
                    "tournament":{"total_teams":4,"group_count":1,"teams_per_group":4,
                        "advance_per_group":2,"best_third_placed":0},
                    "schedule":{"qualifying_dates":[{"month":9,"day":10,"year_offset":0},{"month":9,"day":13,"year_offset":0},
                    {"month":10,"day":10,"year_offset":0},{"month":10,"day":13,"year_offset":0}],
                        "tournament_group_dates":[date(11),date(14),date(17)],"tournament_knockout_dates":[date(21)]}
                }
            }]}
        })
    }

    fn decode(doc: &Value) -> Result<CompiledDatabase, String> {
        let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
        gzip.write_all(doc.to_string().as_bytes()).unwrap();
        CompiledDatabase::decode(&gzip.finish().unwrap())
    }
}

#[test]
fn version_gate_and_optional_profile_extension() {
    let mut doc = Input::sample();
    let db = Input::decode(&doc).unwrap();
    assert!(db.rules.national(74, 2024).is_none());
    let row = db.rules.national(74, 2026).unwrap();
    assert_eq!(row.source, ProfileSource::Database);
    assert_eq!(row.config.profile_version, 8);
    assert_eq!(row.hosts(2026), &[1]);
    assert!(db.rules.opening.registrations.is_empty());
    doc.as_object_mut().unwrap().remove("football_rules");
    assert!(
        Input::decode(&doc)
            .unwrap()
            .rules
            .national_profiles
            .is_empty()
    );
    doc["version"] = json!("9.0");
    assert!(Input::decode(&doc).err().unwrap().contains("unsupported"));
}

#[test]
fn invalid_fields_routes_dates_and_scopes_fail_before_generation() {
    for (path, value, expected) in [
        ("/competition/tournament/total_teams", json!(6), "groups"),
        (
            "/competition/tournament/advance_per_group",
            json!(3),
            "knockout bracket",
        ),
        (
            "/competition/qualifying/zones/0/spots",
            json!(2),
            "2 missing places",
        ),
        (
            "/competition/qualifying/zones/0/qualifiers_per_group",
            json!(["winner"]),
            "missing 2 qualifying routes",
        ),
        (
            "/competition/qualifying/zones/0/continent_id",
            json!(99),
            "qualifying zone 99",
        ),
        (
            "/competition/schedule/tournament_group_dates/2/day",
            json!(16),
            "missing group date",
        ),
        (
            "/competition/schedule/tournament_knockout_dates/0/day",
            json!(31),
            "invalid knockout date",
        ),
        ("/competition/scope", json!("unknown"), "eligibility scope"),
        ("/hosts/2026", json!([77]), "host 77"),
        ("/hosts/2026", json!([1, 1]), "host 1"),
    ] {
        let mut doc = Input::sample();
        *doc["football_rules"]["national"][0]
            .pointer_mut(path)
            .unwrap() = value;
        let error = Input::decode(&doc).err().unwrap();
        assert!(
            error.contains("Regional Cup (74) edition 2026") && error.contains(expected),
            "{error}"
        );
    }
}
