//! A player's development, read back: this season's and last season's change
//! by source and family, and the football behind it.

use super::ceilings::PositionalSkillCeilings;
use super::skills_array::SKILL_COUNT;
use crate::club::player::maturation::MaturationGroup;
use chrono::{Datelike, NaiveDate};

/// Where a change of attributes came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrowthSource {
    Sessions = 0,
    Matches = 1,
    Maturation = 2,
    Ageing = 3,
    Layoff = 4,
    Mentoring = 5,
}

impl GrowthSource {
    pub const COUNT: usize = 6;
    pub const ALL: [GrowthSource; Self::COUNT] = [
        GrowthSource::Sessions,
        GrowthSource::Matches,
        GrowthSource::Maturation,
        GrowthSource::Ageing,
        GrowthSource::Layoff,
        GrowthSource::Mentoring,
    ];
}

/// One season of a player's development.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SeasonGrowth {
    /// Attribute points changed, by source and maturation family.
    change: [[f32; MaturationGroup::COUNT]; GrowthSource::COUNT],
    /// Minutes of football played, and the same minutes weighted by how
    /// well each match's standard fitted him.
    minutes: f32,
    fitting_minutes: f32,
    /// Minutes at a standard below his own, each counted by the share of
    /// it his fit loses.
    outgrown_minutes: f32,
    /// Football banked this season, as a share of a career's.
    banked: f32,
}

impl SeasonGrowth {
    fn add_scaled(&mut self, other: &Self, factor: f32) {
        for (total, change) in self
            .change
            .iter_mut()
            .flatten()
            .zip(other.change.iter().flatten())
        {
            *total += factor * change;
        }
        self.minutes += factor * other.minutes;
        self.fitting_minutes += factor * other.fitting_minutes;
        self.outgrown_minutes += factor * other.outgrown_minutes;
        self.banked += factor * other.banked;
    }

    pub fn change(&self, source: GrowthSource, family: MaturationGroup) -> f32 {
        self.change[source as usize][family as usize]
    }

    /// Attribute points changed by `source`, all families together.
    pub fn by_source(&self, source: GrowthSource) -> f32 {
        self.change[source as usize].iter().sum()
    }

    /// Every recorded change, all sources and families together.
    pub fn total(&self) -> f32 {
        self.change.iter().flatten().sum()
    }

    pub fn minutes(&self) -> f32 {
        self.minutes
    }

    /// Minutes at a standard that fits him: each minute counted by its fit.
    pub fn fitting_minutes(&self) -> f32 {
        self.fitting_minutes
    }

    /// How well, on average over his minutes, his football fitted him.
    pub fn mean_fit(&self) -> f32 {
        if self.minutes > 0.0 {
            self.fitting_minutes / self.minutes
        } else {
            0.0
        }
    }

    pub fn banked(&self) -> f32 {
        self.banked
    }

    pub fn outgrown_minutes(&self) -> f32 {
        self.outgrown_minutes
    }
}

/// What a player can know of his own development: whether he is still
/// gaining, how much football at a standard that fits him he has had, and
/// whether he has outgrown the football he is given, over the year behind
/// him. It carries no potential.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DevelopmentRead {
    /// A full season of his record lies behind the read; without one it
    /// is no view.
    pub known: bool,
    /// Attribute points the year gave him, net of what it took.
    pub gain: f32,
    pub fitting_minutes: f32,
    /// Share of his minutes lost to a standard he has outgrown, 0..1.
    pub outgrown: f32,
}

impl DevelopmentRead {
    /// Ten full matches at a fitting standard in a year.
    const FITTING_FOOTBALL: f32 = 900.0;
    const OUTGROWN: f32 = 0.5;
    /// Attribute points in a year below which he is not gaining.
    const GAINING: f32 = 3.0;

    pub fn short_of_fitting_football(&self) -> bool {
        self.known
            && (self.fitting_minutes < Self::FITTING_FOOTBALL || self.outgrown > Self::OUTGROWN)
    }

    pub fn still_gaining(&self) -> bool {
        self.known && self.gain > Self::GAINING
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GrowthLedger {
    season: u16,
    /// Whether `last` is a season he was followed through.
    followed: bool,
    this: SeasonGrowth,
    last: SeasonGrowth,
}

impl GrowthLedger {
    /// Change between two observations taken before the ticks on `from` and
    /// `end`. The two dates need not coincide with a July ledger boundary.
    pub fn between(&self, before: &Self, from: NaiveDate, end: NaiveDate) -> Option<SeasonGrowth> {
        if end < from {
            return None;
        }
        let mut total = SeasonGrowth::default();
        if end == from {
            return Some(total);
        }
        for year in Self::season_of(from)..=Self::season_of(end.pred_opt()?) {
            if let Some(closing) = self.at_year(year)? {
                total.add_scaled(closing, 1.0);
            }
            if let Some(opening) = before.at_year(year)? {
                total.add_scaled(opening, -1.0);
            }
        }
        Some(total)
    }

    // Outer None means the year has fallen out of retained history. A
    // future/unstarted year is known to have accumulated zero at this instant.
    fn at_year(&self, year: u16) -> Option<Option<&SeasonGrowth>> {
        if self.season < year || self.season == 0 {
            Some(None)
        } else if self.season == year {
            Some(Some(&self.this))
        } else if self.season.checked_sub(1) == Some(year) {
            Some(Some(&self.last))
        } else {
            None
        }
    }

    /// The season a date belongs to, by the year it starts in July.
    pub(super) fn season_of(date: NaiveDate) -> u16 {
        let year = if date.month() >= 7 {
            date.year()
        } else {
            date.year() - 1
        };
        year.max(0) as u16
    }

    pub fn this_season(&self) -> &SeasonGrowth {
        &self.this
    }

    pub fn last_season(&self) -> &SeasonGrowth {
        &self.last
    }

    /// Close the season if `date` has moved into a new one.
    pub(super) fn roll(&mut self, date: NaiveDate) {
        let season = Self::season_of(date);
        if self.season == 0 {
            self.season = season;
        } else if season != self.season {
            self.followed = season == self.season + 1;
            self.last = if self.followed {
                self.this
            } else {
                SeasonGrowth::default()
            };
            self.this = SeasonGrowth::default();
            self.season = season;
        }
    }

    pub(super) fn record(
        &mut self,
        source: GrowthSource,
        before: &[f32; SKILL_COUNT],
        after: &[f32; SKILL_COUNT],
    ) {
        for i in 0..SKILL_COUNT {
            let d = after[i] - before[i];
            if d != 0.0 && !PositionalSkillCeilings::is_condition(i) {
                let family = PositionalSkillCeilings::maturation_group(i) as usize;
                self.this.change[source as usize][family] += d;
            }
        }
    }

    pub(super) fn record_football(&mut self, minutes: f32, fit: f32, below: bool, banked: f32) {
        self.this.minutes += minutes;
        self.this.fitting_minutes += minutes * fit;
        if below {
            self.this.outgrown_minutes += minutes * (1.0 - fit);
        }
        self.this.banked += banked;
    }

    /// The year behind `today`: this season so far and the part of last
    /// season still inside it.
    pub fn read(&self, today: NaiveDate) -> DevelopmentRead {
        let opened = NaiveDate::from_ymd_opt(self.season as i32, 7, 1).unwrap_or(today);
        let elapsed = ((today - opened).num_days() as f32 / 365.0).clamp(0.0, 1.0);
        let behind = if self.followed { 1.0 - elapsed } else { 0.0 };
        let year = |f: fn(&SeasonGrowth) -> f32| f(&self.this) + f(&self.last) * behind;
        let minutes = year(SeasonGrowth::minutes);
        DevelopmentRead {
            known: self.followed,
            gain: year(SeasonGrowth::total),
            fitting_minutes: year(SeasonGrowth::fitting_minutes),
            outgrown: if minutes > 0.0 {
                year(SeasonGrowth::outgrown_minutes) / minutes
            } else {
                0.0
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn august_snapshots_subtract_the_opening_july_and_include_the_next_one() {
        let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let mut ledger = GrowthLedger::default();
        let add = |l: &mut GrowthLedger, d, minutes: f32, points: f32| {
            l.roll(d);
            l.record_football(minutes, 0.5, true, 0.0);
            let before = [10.0; SKILL_COUNT];
            let mut after = before;
            after[0] += points;
            l.record(GrowthSource::Sessions, &before, &after);
        };
        add(&mut ledger, date(2027, 7, 10), 80.0, 0.5);
        let opening = ledger;
        add(&mut ledger, date(2028, 6, 30), 600.0, 1.0);
        add(&mut ledger, date(2028, 7, 1), 200.0, 2.0);
        let period = ledger
            .between(&opening, date(2027, 8, 1), date(2028, 8, 1))
            .unwrap();
        assert_eq!(
            (
                period.minutes(),
                period.fitting_minutes(),
                period.outgrown_minutes()
            ),
            (800.0, 400.0, 400.0)
        );
        assert_eq!(
            period.change(GrowthSource::Sessions, MaturationGroup::Technical),
            3.0
        );
        ledger.roll(date(2029, 7, 1));
        assert!(
            ledger
                .between(&opening, date(2027, 8, 1), date(2029, 8, 1))
                .is_none()
        );
    }
}
