//! The shipped-world test configures its comparison once, before starting
//! country workers. Ordinary builds always run the full simulation.
#[cfg(test)]
use std::cell::RefCell;
#[cfg(test)]
use std::mem::take;
#[cfg(any(test, feature = "career-census"))]
use std::sync::Arc;
#[cfg(all(not(test), feature = "career-census"))]
use std::sync::OnceLock;

use super::GoalKind;
use super::objective::Objective;
use crate::Player;
use crate::club::player::model::settlement::AssuranceOutcome;
use chrono::NaiveDate;

#[derive(Debug, Clone, Copy)]
pub struct CareerReading {
    pub date: NaiveDate,
    pub player: u32,
    pub registration: u32,
    pub club: Option<u32>,
    pub leading: Option<GoalKind>,
    pub objective: Option<Objective>,
}

pub trait CareerObserver: Send + Sync {
    fn reflected(&self, reading: CareerReading);
    fn registered(&self, reading: CareerReading);
    fn settled(&self, outcome: AssuranceOutcome);
}

#[derive(Default)]
pub struct CareerComparison {
    #[cfg(any(test, feature = "career-census"))]
    control: bool,
    #[cfg(any(test, feature = "career-census"))]
    observer: Option<Arc<dyn CareerObserver>>,
}

#[cfg(all(not(test), feature = "career-census"))]
static RUN: OnceLock<CareerComparison> = OnceLock::new();

#[cfg(test)]
thread_local! {
    static RUN: RefCell<CareerComparison> = RefCell::default();
}

impl CareerComparison {
    #[cfg(all(not(test), feature = "career-census"))]
    pub fn install(control: bool, observer: Option<Arc<dyn CareerObserver>>) -> bool {
        RUN.set(Self { control, observer }).is_ok()
    }

    #[cfg(test)]
    pub(crate) fn fixture<T>(
        control: bool,
        observer: Option<Arc<dyn CareerObserver>>,
        run: impl FnOnce() -> T,
    ) -> T {
        struct Reset(CareerComparison);

        impl Drop for Reset {
            fn drop(&mut self) {
                RUN.replace(take(&mut self.0));
            }
        }

        let _previous = Reset(RUN.replace(Self { control, observer }));
        run()
    }

    #[inline]
    pub fn enabled() -> bool {
        #[cfg(test)]
        {
            !RUN.with_borrow(|mode| mode.control)
        }
        #[cfg(all(not(test), feature = "career-census"))]
        {
            RUN.get().is_none_or(|mode| !mode.control)
        }
        #[cfg(not(any(test, feature = "career-census")))]
        {
            true
        }
    }

    #[inline]
    fn read(_emit: impl FnOnce(&dyn CareerObserver)) {
        #[cfg(test)]
        RUN.with_borrow(|mode| {
            if let Some(reader) = mode.observer.as_deref() {
                _emit(reader);
            }
        });
        #[cfg(all(not(test), feature = "career-census"))]
        if let Some(reader) = RUN.get().and_then(|mode| mode.observer.as_deref()) {
            _emit(reader);
        }
    }

    pub(crate) fn settled(outcome: AssuranceOutcome) {
        Self::read(|reader| reader.settled(outcome));
    }
}

impl Player {
    fn career_reading(&self, date: NaiveDate, club: Option<u32>) -> CareerReading {
        CareerReading {
            date,
            player: self.id,
            registration: self.registration,
            club,
            leading: self.mind.strongest_goal().map(|goal| goal.kind),
            objective: self.mind.career.objective,
        }
    }

    pub(crate) fn observe_reflection(&self, date: NaiveDate, club: Option<u32>) {
        CareerComparison::read(|reader| reader.reflected(self.career_reading(date, club)));
    }

    pub(crate) fn observe_registration(&self, date: NaiveDate, club: u32) {
        CareerComparison::read(|reader| reader.registered(self.career_reading(date, Some(club))));
    }
}
