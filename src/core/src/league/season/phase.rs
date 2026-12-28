//! The global reporting calendar and the playing phase of an individual club.

use crate::league::LeagueSettings;
use chrono::{Datelike, NaiveDate};

/// Where in the season year a given calendar date sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonPhase {
    /// Post-season rest — competitive season is done, pre-season hasn't
    /// begun. Roughly Jun 1 – Jul 14.
    PostSeason,
    /// Players returning to training; friendlies only; sharpness rebuilds.
    /// Roughly Jul 15 – Aug 14.
    PreSeason,
    /// First two and a half months of competitive fixtures. Squads still
    /// settling, form not yet meaningful.
    EarlySeason,
    /// Mid-season run between the opening months and the winter break.
    /// Busiest congestion window.
    MidSeason,
    /// Christmas/New Year break observed in many European leagues.
    /// Roughly Dec 20 – Jan 6. English football runs through this.
    WinterBreak,
    /// Final six weeks before season end — relegation, title, and European
    /// qualification races all converge. Rotation loosens.
    RunIn,
}

impl SeasonPhase {
    /// Resolve the league's two playing periods, allowing a competitive
    /// fixture to extend the campaign or interrupt a scheduled break.
    pub fn for_campaign(
        settings: &LeagueSettings,
        today: NaiveDate,
        next: Option<NaiveDate>,
    ) -> Self {
        let calendar = settings.season_calendar();
        let year = calendar.season_of(today).opening_year as u16;
        let (start, end) = calendar.playing_window(year);
        let next = next.filter(|d| *d >= today);
        if today < start || today > end {
            let opening = if today < start {
                start
            } else {
                calendar.playing_window(year + 1).0
            };
            if next.is_some_and(|date| date < opening) {
                return Self::RunIn;
            }
            return if (opening - today).num_days() <= 31 {
                Self::PreSeason
            } else {
                Self::PostSeason
            };
        }
        let first = settings.season_starting_half;
        let second = settings.season_ending_half;
        let in_window = |month: u8, day: u8| {
            let year = start.year()
                + i32::from((u32::from(month), u32::from(day)) < (start.month(), start.day()));
            NaiveDate::from_ymd_opt(year, month.into(), day.into())
        };
        if let (Some(close), Some(resume)) = (
            in_window(first.to_month, first.to_day),
            in_window(second.from_month, second.from_day),
        ) && close < today
            && today < resume
            && next.is_none_or(|day| day >= resume)
        {
            return Self::WinterBreak;
        }
        if (end - today).num_days() < 42 {
            Self::RunIn
        } else if (today - start).num_days() < 77 {
            Self::EarlySeason
        } else {
            Self::MidSeason
        }
    }

    /// Resolve the phase a calendar date sits in, assuming a European
    /// Aug-start season. See module docs for country-specific layering.
    pub fn from_date(date: NaiveDate) -> Self {
        let (month, day) = (date.month(), date.day());
        match (month, day) {
            (6, _) => Self::PostSeason,
            (7, d) if d <= 14 => Self::PostSeason,
            (7, _) => Self::PreSeason,
            (8, d) if d <= 14 => Self::PreSeason,
            (8, _) => Self::EarlySeason,
            (9, _) | (10, _) => Self::EarlySeason,
            (11, _) => Self::MidSeason,
            (12, d) if d < 20 => Self::MidSeason,
            (12, _) => Self::WinterBreak,
            (1, d) if d <= 6 => Self::WinterBreak,
            (1, _) | (2, _) | (3, _) => Self::MidSeason,
            (4, d) if d <= 15 => Self::MidSeason,
            (4, _) | (5, _) => Self::RunIn,
            _ => Self::MidSeason,
        }
    }

    /// Multiplier applied to rest-day condition recovery. Players in the
    /// winter break are resting at a training camp or at home — recovery
    /// is faster than a typical mid-season rest day.
    pub fn condition_recovery_multiplier(self) -> f32 {
        match self {
            Self::WinterBreak => 1.6,
            Self::PostSeason => 1.4, // summer break — pure recovery
            Self::PreSeason => 1.1,  // light conditioning sessions
            _ => 1.0,
        }
    }

    /// Match sharpness gain in non-match days. Pre-season training camps
    /// actively rebuild match readiness toward 20/20; the rest of the year
    /// is neutral-or-decaying (handled elsewhere).
    pub fn match_readiness_gain(self) -> f32 {
        match self {
            Self::PreSeason => 0.25,   // steady daily rebuild
            Self::PostSeason => 0.0,   // break; rebuilds after pre-season starts
            Self::WinterBreak => 0.10, // maintenance only
            _ => 0.0,
        }
    }

    /// True during the actual competitive run of fixtures.
    pub fn is_competitive(self) -> bool {
        matches!(self, Self::EarlySeason | Self::MidSeason | Self::RunIn)
    }

    /// True during phases where the club is not playing competitive matches.
    pub fn is_rest_window(self) -> bool {
        matches!(self, Self::PostSeason | Self::WinterBreak)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::league::DayMonthPeriod;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn same_date_uses_local_campaign_and_cup_commitments() {
        let mut settings = LeagueSettings {
            season_starting_half: DayMonthPeriod::new(1, 8, 19, 12),
            season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
            tier: 1,
            promotion_spots: 0,
            relegation_spots: 0,
            league_group: None,
            split_season: false,
        };
        let phase = |today, next| SeasonPhase::for_campaign(&settings, today, next);
        assert_eq!(
            phase(d(2026, 7, 10), Some(d(2026, 8, 1))),
            SeasonPhase::PreSeason
        );
        assert_eq!(phase(d(2026, 8, 1), None), SeasonPhase::EarlySeason);
        assert_eq!(
            phase(d(2026, 12, 20), Some(d(2027, 1, 1))),
            SeasonPhase::WinterBreak
        );
        assert_eq!(
            phase(d(2026, 12, 20), Some(d(2026, 12, 26))),
            SeasonPhase::MidSeason
        );
        assert_eq!(phase(d(2026, 6, 1), None), SeasonPhase::PostSeason);
        assert_eq!(
            phase(d(2026, 6, 1), Some(d(2026, 6, 8))),
            SeasonPhase::RunIn
        );
        settings.season_starting_half = DayMonthPeriod::new(1, 3, 30, 6);
        settings.season_ending_half = DayMonthPeriod::new(1, 7, 30, 11);
        assert_eq!(
            SeasonPhase::for_campaign(&settings, d(2026, 6, 1), None),
            SeasonPhase::MidSeason
        );
    }

    #[test]
    fn summer_is_post_season() {
        assert_eq!(
            SeasonPhase::from_date(d(2025, 6, 15)),
            SeasonPhase::PostSeason
        );
        assert_eq!(
            SeasonPhase::from_date(d(2025, 7, 5)),
            SeasonPhase::PostSeason
        );
    }

    #[test]
    fn late_july_is_pre_season() {
        assert_eq!(
            SeasonPhase::from_date(d(2025, 7, 20)),
            SeasonPhase::PreSeason
        );
        assert_eq!(
            SeasonPhase::from_date(d(2025, 8, 10)),
            SeasonPhase::PreSeason
        );
    }

    #[test]
    fn mid_august_opens_early_season() {
        assert_eq!(
            SeasonPhase::from_date(d(2025, 8, 20)),
            SeasonPhase::EarlySeason
        );
        assert_eq!(
            SeasonPhase::from_date(d(2025, 10, 31)),
            SeasonPhase::EarlySeason
        );
    }

    #[test]
    fn late_december_is_winter_break() {
        assert_eq!(
            SeasonPhase::from_date(d(2025, 12, 25)),
            SeasonPhase::WinterBreak
        );
        assert_eq!(
            SeasonPhase::from_date(d(2026, 1, 3)),
            SeasonPhase::WinterBreak
        );
    }

    #[test]
    fn january_7_onward_is_mid_season() {
        assert_eq!(
            SeasonPhase::from_date(d(2026, 1, 10)),
            SeasonPhase::MidSeason
        );
        assert_eq!(
            SeasonPhase::from_date(d(2026, 3, 15)),
            SeasonPhase::MidSeason
        );
    }

    #[test]
    fn late_april_starts_run_in() {
        assert_eq!(SeasonPhase::from_date(d(2026, 4, 20)), SeasonPhase::RunIn);
        assert_eq!(SeasonPhase::from_date(d(2026, 5, 31)), SeasonPhase::RunIn);
    }

    #[test]
    fn winter_break_has_fastest_rest_recovery() {
        let wb = SeasonPhase::WinterBreak.condition_recovery_multiplier();
        let mid = SeasonPhase::MidSeason.condition_recovery_multiplier();
        let post = SeasonPhase::PostSeason.condition_recovery_multiplier();
        assert!(wb > mid);
        assert!(wb > post); // winter > summer because winter players still train
    }

    #[test]
    fn pre_season_rebuilds_readiness() {
        assert!(SeasonPhase::PreSeason.match_readiness_gain() > 0.0);
        assert_eq!(SeasonPhase::EarlySeason.match_readiness_gain(), 0.0);
    }

    #[test]
    fn is_competitive_classification() {
        assert!(SeasonPhase::EarlySeason.is_competitive());
        assert!(SeasonPhase::RunIn.is_competitive());
        assert!(!SeasonPhase::PreSeason.is_competitive());
        assert!(!SeasonPhase::WinterBreak.is_competitive());
    }
}
