use chrono::{Datelike, Local, NaiveDate, Utc};
use core::league::Season;
use std::sync::OnceLock;

static GENERATION_DATE: OnceLock<Option<NaiveDate>> = OnceLock::new();

/// A freshly generated world opens on 1 August of its reference year.
/// Games use the local calendar year. A dated census supplies the year
/// and the civil date used to generate ages, birthdays and club finances.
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
    /// A replay uses the same civil date for both UTC and local calendar inputs.
    pub fn pin_generation_date(date: NaiveDate) -> Result<(), &'static str> {
        if *GENERATION_DATE.get_or_init(|| Some(date)) == Some(date) {
            Ok(())
        } else {
            Err("world generation already selected a different clock")
        }
    }

    pub(crate) fn utc_today() -> NaiveDate {
        GENERATION_DATE
            .get_or_init(|| None)
            .unwrap_or_else(|| Utc::now().date_naive())
    }

    pub(crate) fn local_today() -> NaiveDate {
        GENERATION_DATE
            .get_or_init(|| None)
            .unwrap_or_else(|| Local::now().date_naive())
    }

    /// The standard opening for a new census with no explicit reference date.
    pub fn current_season_opening() -> NaiveDate {
        Self::august_first(Local::now().year())
    }

    fn august_first(year: i32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, 8, 1).expect("1 August exists in every year")
    }

    /// Opening date of the simulation.
    pub fn date() -> NaiveDate {
        static DATE: OnceLock<NaiveDate> = OnceLock::new();
        *DATE.get_or_init(|| Self::august_first(Self::local_today().year()))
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
    fn the_world_opens_at_the_top_of_the_season_it_reports() {
        let date = WorldStart::date();
        assert_eq!((date.month(), date.day()), (8, 1));
        assert_eq!(WorldStart::season_start_year(), date.year() as u16);
        assert_eq!(
            Season::new(WorldStart::season_start_year()).start_date(),
            date,
            "the join anchor dates a fresh signing to the season start — it \
             has to land on the day the save actually opens"
        );
    }
}
