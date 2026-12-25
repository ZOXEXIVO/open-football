use super::{NaiveDate, PlayerFieldPositionGroup, RoleReading, Samples};
use std::cmp::Reverse;

/// A dated performance is assigned to at most one period. The size of
/// a period is determined by the football available, not the calendar.
#[derive(Clone, Copy, Debug)]
pub(super) struct Display {
    pub date: NaiveDate,
    pub level: f32,
    pub standard: f32,
    pub minutes: f32,
    pub reliability: f32,
}

/// Time changes the amount of evidence behind a comparison. The relative
/// minutes, playing standards and level difference stay the same.
#[derive(Clone, Copy, Debug)]
pub(super) struct Trend {
    level: f32,
    pub(super) coverage: f32,
    comparable: f32,
}

impl Trend {
    pub(super) fn reading(self, training: bool) -> RoleReading {
        RoleReading {
            level: self.level,
            confidence: self.coverage / (self.coverage + 2.4)
                * self.comparable
                * if training { 0.45 } else { 1.0 },
        }
    }
}

#[derive(Default)]
struct Period {
    last: Option<NaiveDate>,
    dates: usize,
    levels: Samples,
    standards: Samples,
    games: f32,
}

impl Period {
    fn include(&mut self, display: Display) {
        if self.last != Some(display.date) {
            self.last = Some(display.date);
            self.dates += 1;
        }
        let minutes = display.minutes.min((8.0 - self.games).max(0.0));
        self.games += minutes;
        let weight = minutes * display.reliability;
        self.levels.add(display.level, weight);
        self.standards.add(display.standard, weight);
    }
}

impl Display {
    pub(super) fn change(rows: &mut [Self], training: bool) -> Option<RoleReading> {
        Self::trend(rows).map(|t| t.reading(training))
    }

    pub(super) fn trend(rows: &mut [Self]) -> Option<Trend> {
        if rows.len() < 4 {
            return None;
        }
        rows.sort_by_key(|r| Reverse(r.date));
        let target = (rows.iter().map(|r| r.minutes).sum::<f32>() * 0.5).min(8.0);
        let mut recent = Period::default();
        let mut early = Period::default();
        for &row in rows.iter() {
            if recent.games < target || recent.dates < 2 || recent.last == Some(row.date) {
                recent.include(row);
            } else if early.games < 8.0 {
                early.include(row);
            } else {
                break;
            }
        }
        if early.dates < 2 || recent.dates < 2 || early.games.min(recent.games) < 1.0 {
            return None;
        }
        let now = recent.levels.reading()?;
        let before = early.levels.reading()?;
        let step = recent.standards.reading()?.level - early.standards.reading()?.level;
        // A drop in difficulty needs corroboration at the old standard.
        let change = now.level - before.level;
        let progress = if step < -12.0 && change > 0.0 {
            (change + step * 0.5).max(0.0)
        } else {
            change
        };
        let coverage = recent.levels.weight.min(early.levels.weight);
        let comparable = 1.0 / (1.0 + step.abs() / 100.0);
        Some(Trend {
            level: progress,
            coverage,
            comparable,
        })
    }

    pub(super) fn horizon(
        birth: NaiveDate,
        date: NaiveDate,
        group: PlayerFieldPositionGroup,
    ) -> f32 {
        let age = (date - birth).num_days() as f32 / 365.25;
        let midpoint = match group {
            PlayerFieldPositionGroup::Goalkeeper => 25.0,
            PlayerFieldPositionGroup::Defender => 23.5,
            _ => 22.0,
        };
        0.42 + 3.4 / (1.0 + ((age - midpoint) / 2.5).exp())
    }
}
