//! Read-only player development observations from a running world.
mod report;
mod snapshot;
mod stats;
mod tracker;
mod world;

use core::SimulatorData;
use report::Report;
use snapshot::YearlySnapshots;
use tracker::WeeklyTracker;

pub struct GrowthObserver {
    tracker: WeeklyTracker,
    snapshots: YearlySnapshots,
}

impl GrowthObserver {
    pub const YEAR: u32 = 365;

    pub fn at_opening(data: &SimulatorData) -> Self {
        let mut tracker = WeeklyTracker::default();
        let mut snapshots = YearlySnapshots::default();
        tracker.observe(data);
        snapshots.take(data, &mut tracker);
        Self { tracker, snapshots }
    }

    pub fn opening_players(&self) -> usize {
        self.snapshots.years[0].len()
    }

    pub fn observe_day(&mut self, data: &SimulatorData, day: u32) {
        if day.is_multiple_of(7) {
            self.tracker.observe(data);
        }
        if day.is_multiple_of(Self::YEAR) {
            self.snapshots.take(data, &mut self.tracker);
        }
    }

    pub fn report(&self) {
        Report::new(&self.snapshots).print();
    }
}
