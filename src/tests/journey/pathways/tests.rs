use super::*;
use chrono::Duration;
use simulator_core::club::player::mind::objective::Measure;

struct Fixture;
impl Fixture {
    fn start() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()
    }
    fn entry() -> Entry {
        Entry {
            date: Self::start(),
            cause: "no_programme",
            position: PlayerPositionType::Goalkeeper,
            ambition: 14.0,
            place: Snapshot {
                club: 1,
                owner: 1,
                nation: 23,
                division: 1,
                stature: 8500,
                role: 1,
                age: 20,
                level: 109,
                wage: 50000,
                expiry: None,
                started: 0,
                minutes: 0,
                eligible: 0,
                keeper: true,
                requested: false,
                listed: false,
                retired: false,
                spells: 0,
                last_talk: None,
                free: false,
            },
        }
    }
}

#[test]
fn no_contact_deputy_loan_and_free_spell_remain_distinct_at_every_horizon() {
    let start = Fixture::start();
    let mut histories = (0..4)
        .map(|_| History::new(Fixture::entry()))
        .collect::<Vec<_>>();
    histories[0].population.result.review(
        start,
        Some(Objective {
            reason: GoalKind::StayAtThisClub,
            plan: None,
            club: 1,
            action: Action::Settle,
            measure: Measure::ContractDays,
            baseline: 1,
            progress: 0,
            target: 120,
            chosen: start,
            review: start + Duration::days(120),
            fallback: None,
            strength: 0.9,
        }),
    );
    let loan = &mut histories[2];
    loan.register(start + Duration::days(1), 1, 2, true);
    for n in 1..=6 {
        loan.played(start + Duration::days(n * 7), 2, true, true, true, Some(90));
    }
    loan.register(start + Duration::days(120), 1, 1, false);
    let departed = &mut histories[3];
    departed.register(start + Duration::days(5), 0, 0, false);
    departed.register(start + Duration::days(95), 3, 3, false);
    assert_eq!(departed.population.result.minutes, 0);
    departed.played(start + Duration::days(100), 3, false, false, true, Some(75));
    for (i, h) in histories.iter_mut().enumerate() {
        let mut raw = Vec::new();
        for years in HORIZONS {
            let end = h.population.entry.end(years);
            h.population.write(&mut raw, i as u32, end, None, false);
        }
        let text = String::from_utf8(raw).unwrap();
        assert_eq!(text.lines().count(), 4);
        for (row, years) in text.lines().zip(HORIZONS) {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 43);
            assert_eq!(fields[3], years.to_string());
            assert_eq!(fields[4], "complete");
            assert_eq!(fields[19], "0");
            assert_eq!(fields[27] == "true", i < 2);
            match i {
                0 => assert_eq!((fields[36], fields[40]), ("Settle", "0")),
                1 => assert_eq!((fields[31], fields[37]), ("0", "unknown")),
                2 => assert_eq!(&fields[18..23], ["540", "0", "42", "1", "-1"]),
                _ => {
                    assert_eq!(&fields[17..19], ["75", "0"]);
                    assert_eq!(&fields[22..25], ["95", "5", "90"]);
                }
            }
        }
    }
}

#[test]
fn no_projection_beyond_the_last_full_season_or_retirement() {
    let mut entry = Fixture::entry();
    entry.date += Duration::days(1);
    let follow = Follow::new(entry);
    let day = entry.end(3);
    assert_eq!(entry.end(1), NaiveDate::from_ymd_opt(2028, 8, 1).unwrap());
    assert_eq!(
        follow.status(entry.end(1).pred_opt().unwrap(), None, 1),
        "incomplete"
    );
    for n in [1, 2] {
        assert_eq!(follow.status(day, None, n), "complete");
    }
    for n in [5, 10] {
        assert_eq!(follow.status(day, None, n), "incomplete");
        assert_eq!(follow.status(entry.end(n), Some(day), n), "retired");
    }
}

#[test]
fn each_cohort_keeps_its_own_entry_rating_even_when_the_player_improves() {
    let mut entry = Fixture::entry();
    entry.place.level = 0;
    let mut career = History::new(entry);
    entry.place.level = 109;
    career.blocked = Some(Follow::new(entry));
    entry.place.level = 110;
    let mut later = History::new(entry);
    entry.place.level = 160;
    let mut raw = Vec::new();
    for (i, track) in career.tracks().chain(later.tracks()).enumerate() {
        track.write(&mut raw, i as u32, entry.end(1), None, false);
    }
    let lines = String::from_utf8(raw).unwrap();
    let ratings = lines
        .lines()
        .map(|line| line.split('\t').nth(14).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ratings, ["0", "109", "110"]);
}
