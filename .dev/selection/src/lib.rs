//! Observe the first-team sheets selected by a running world.
mod census;
pub mod reference;
pub mod report;
mod world;

use census::Census;
use core::{SimulationResult, SimulatorData};
use report::Report;
pub use world::DayFacts;
use world::WorldIndex;

pub struct SelectionObserver {
    census: Census,
}

impl SelectionObserver {
    pub const SEASON_DAYS: u32 = 330;
    pub const REINDEX_DAYS: u32 = 30;

    pub fn at_opening(data: &SimulatorData) -> Self {
        Self {
            census: Census::new(data),
        }
    }

    pub fn before_day(&self, data: &SimulatorData) -> DayFacts {
        DayFacts::read(data, &self.census.index)
    }

    pub fn observe_day(
        &mut self,
        data: &SimulatorData,
        day: u32,
        facts: &DayFacts,
        result: &SimulationResult,
    ) {
        self.census.record_day(data, facts, result);
        if day.is_multiple_of(Self::REINDEX_DAYS) {
            self.census.index = WorldIndex::build(data);
        }
    }

    pub fn report(&self) -> Report {
        self.census.report()
    }
}
