//! The existing development and team-sheet censuses, reading the transfer run's world.

use super::CensusRun;
use core::{SimulationResult, SimulatorData};
use dev_growth::GrowthObserver;
use dev_selection::{DayFacts, SelectionObserver};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Result};

pub(super) struct FootballGuards {
    growth: Option<GrowthObserver>,
    selection: Option<SelectionObserver>,
    growth_days: u32,
    selection_days: u32,
}

impl FootballGuards {
    pub(super) fn at_opening(data: &SimulatorData, days: u32) -> Self {
        Self {
            growth: Some(GrowthObserver::at_opening(data)),
            selection: Some(SelectionObserver::at_opening(data)),
            growth_days: days.min(4 * GrowthObserver::YEAR),
            selection_days: days.min(SelectionObserver::SEASON_DAYS),
        }
    }

    pub(super) fn before_day(&self, data: &SimulatorData) -> Option<DayFacts> {
        self.selection
            .as_ref()
            .map(|observer| observer.before_day(data))
    }

    pub(super) fn observe_day(
        &mut self,
        data: &SimulatorData,
        day: u32,
        facts: Option<DayFacts>,
        result: &SimulationResult,
    ) {
        if let (Some(observer), Some(facts)) = (&mut self.selection, facts) {
            observer.observe_day(data, day, &facts, result);
        }
        if let Some(observer) = &mut self.growth {
            observer.observe_day(data, day);
        }
        self.report_if_finished(day);
    }

    pub(super) fn report_if_finished(&mut self, day: u32) {
        if day == self.selection_days
            && let Some(observer) = self.selection.take()
        {
            println!("football guard selection day={day} begin");
            let report = observer.report();
            print!("{}", report.render());
            print!("{}", report.render_verdicts());
            println!("football guard selection day={day} end");
        }
        if day == self.growth_days
            && let Some(observer) = self.growth.take()
        {
            println!("football guard growth day={day} begin");
            observer.report();
            println!("football guard growth day={day} end");
        }
    }

    pub(super) fn provenance(effective_arguments: &[String]) -> Result<()> {
        let executable = std::env::current_exe()?;
        let mut file = File::open(&executable)?;
        let mut digest = Sha256::new();
        let mut buffer = [0; 65_536];
        loop {
            let bytes = file.read(&mut buffer)?;
            if bytes == 0 {
                break;
            }
            digest.update(&buffer[..bytes]);
        }
        let sha256 = CensusRun::hex(&digest.finalize());
        println!(
            "football guard executable={executable:?} sha256={sha256} effective_arguments={effective_arguments:?}"
        );
        Ok(())
    }
}
