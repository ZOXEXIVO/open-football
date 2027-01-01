use chrono::{Datelike, NaiveDate};
use core::league::Season;
use std::sync::OnceLock;

static GENERATION_DATE: OnceLock<NaiveDate> = OnceLock::new();

/// New games open on 1 August 2026. A dated census can supply a different
/// reference date for ages, birthdays and club finances. Its season still
/// opens on 1 August of the supplied year.
///
/// One definition, two readers. [`crate::DatabaseGenerator`] stamps it as
/// the simulator's opening date, and [`crate::generators::ClubJoinAnchor`]
/// measures each scraped career history against it to tell a summer signing
/// from a long-serving squad member. Were the two ever to disagree, every
/// player who moved in the window just gone would be dated a season out and
/// start the save looking settled.
///
/// The season opening is cached once per process. Hydration uses it for the
/// join anchor on every record across all worker threads.
pub struct WorldStart;

impl WorldStart {
    /// Set a dated generation reference before creating a world in this process.
    pub fn pin_generation_date(date: NaiveDate) -> Result<(), &'static str> {
        if *GENERATION_DATE.get_or_init(|| date) == date {
            Ok(())
        } else {
            Err("world generation already selected a different clock")
        }
    }

    pub(crate) fn generation_date() -> NaiveDate {
        *GENERATION_DATE.get_or_init(Self::current_season_opening)
    }

    /// The default opening for new games and undated censuses.
    pub fn current_season_opening() -> NaiveDate {
        Self::august_first(2026)
    }

    fn august_first(year: i32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, 8, 1).expect("1 August exists in every year")
    }

    /// Opening date of the simulation.
    pub fn date() -> NaiveDate {
        static DATE: OnceLock<NaiveDate> = OnceLock::new();
        *DATE.get_or_init(|| Self::august_first(Self::generation_date().year()))
    }

    /// Start year of the season the world opens in — 2026 for a world that
    /// begins on 2026-08-01 and plays the 2026/27 campaign.
    pub fn season_start_year() -> u16 {
        static YEAR: OnceLock<u16> = OnceLock::new();
        *YEAR.get_or_init(|| Season::from_date(Self::date()).start_year)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_games_open_on_august_first_2026() {
        let date = WorldStart::date();
        assert_eq!(date, NaiveDate::from_ymd_opt(2026, 8, 1).unwrap());
        assert_eq!(WorldStart::generation_date(), date);
        assert_eq!(WorldStart::season_start_year(), 2026);
        assert_eq!(
            Season::new(WorldStart::season_start_year()).start_date(),
            date,
            "the join anchor dates a fresh signing to the season start — it \
             has to land on the day the save actually opens"
        );
    }
}
