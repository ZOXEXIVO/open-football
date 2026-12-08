//! The one calendar every system in a run is gated through.

use chrono::NaiveDate;

use crate::context::SimulationContext;
use crate::country::SeasonDates;
use crate::system::Cadence;

/// When a system is due, read once per run.
///
/// A cadence is declared by the system and gated by one [`TickCalendar`] for
/// the whole run. The calendar is built once from the simulation context and
/// the country's season dates, so every system reads the same answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickCalendar {
    date: NaiveDate,
    week_beginning: bool,
    month_beginning: bool,
    season_start: bool,
}

impl TickCalendar {
    pub fn new(
        date: NaiveDate,
        week_beginning: bool,
        month_beginning: bool,
        season_start: bool,
    ) -> Self {
        Self {
            date,
            week_beginning,
            month_beginning,
            season_start,
        }
    }

    pub fn from_simulation(simulation: &SimulationContext, season: &SeasonDates) -> Self {
        Self::new(
            simulation.date.date(),
            simulation.is_week_beginning(),
            simulation.is_month_beginning(),
            simulation.is_season_start(season),
        )
    }

    pub const fn date(self) -> NaiveDate {
        self.date
    }

    pub const fn is_week_beginning(self) -> bool {
        self.week_beginning
    }

    pub const fn is_month_beginning(self) -> bool {
        self.month_beginning
    }

    pub const fn is_season_start(self) -> bool {
        self.season_start
    }

    pub const fn is_due(self, cadence: Cadence) -> bool {
        match cadence {
            Cadence::Daily => true,
            Cadence::Weekly => self.week_beginning,
            Cadence::WeeklyOrMonthly => self.week_beginning || self.month_beginning,
            Cadence::Monthly => self.month_beginning,
            Cadence::SeasonStart => self.season_start,
            Cadence::OnDemand => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::TickCalendar;
    use crate::system::Cadence;

    fn calendar(week: bool, month: bool, season: bool) -> TickCalendar {
        TickCalendar::new(
            NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date"),
            week,
            month,
            season,
        )
    }

    #[test]
    fn daily_runs_on_every_tick() {
        let quiet = calendar(false, false, false);
        assert!(quiet.is_due(Cadence::Daily));
    }

    #[test]
    fn weekly_and_monthly_gate_on_their_own_day() {
        let week = calendar(true, false, false);
        let month = calendar(false, true, false);

        assert!(week.is_due(Cadence::Weekly));
        assert!(!week.is_due(Cadence::Monthly));
        assert!(month.is_due(Cadence::Monthly));
        assert!(!month.is_due(Cadence::Weekly));
    }

    #[test]
    fn weekly_or_monthly_runs_on_either_day_and_on_a_month_that_is_also_a_week() {
        let week = calendar(true, false, false);
        let month = calendar(false, true, false);
        let both = calendar(true, true, false);

        assert!(week.is_due(Cadence::WeeklyOrMonthly));
        assert!(month.is_due(Cadence::WeeklyOrMonthly));
        assert!(both.is_due(Cadence::WeeklyOrMonthly));
    }

    #[test]
    fn season_start_and_on_demand_are_distinct() {
        let ordinary = calendar(false, false, false);
        let opening = calendar(false, false, true);

        assert!(!ordinary.is_due(Cadence::SeasonStart));
        assert!(opening.is_due(Cadence::SeasonStart));
        assert!(!opening.is_due(Cadence::OnDemand));
        assert!(!Cadence::OnDemand.is_scheduled());
        assert!(Cadence::Daily.is_scheduled());
    }
}
