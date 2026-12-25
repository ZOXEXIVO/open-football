//! Settle all proposals against one pre-event profile. The lifetime charge
//! is the part above each previous high, repriced after storing f32 ratings.
use super::allocation::{Allocation, Prices, Ratings};
use super::group::DevelopmentGroup as Group;
use super::ledger::GrowthSource;
use super::skills_array::SkillKey;
use crate::PlayerPositionType;
use chrono::NaiveDate;
use std::array;

/// One event in ability points. None means pace did not apply.
#[derive(Clone, Copy, Debug, Default)]
pub struct GroupChange {
    pub initial: f64,
    pub before: f64,
    pub after: f64,
    pub requested: f64,
    pub pace: Option<f64>,
    pub charged: f64,
    pub usable: f64,
}

impl GroupChange {
    pub fn paced(&self) -> bool {
        self.pace.is_some_and(|p| p < self.requested)
    }

    fn share(&self) -> f64 {
        if self.requested <= 0. {
            return 1.;
        }
        let available = self.pace.map_or(self.before, |p| p.min(self.before));
        (available / self.requested).min(1.)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Valuation {
    original: Prices,
    current: Option<Prices>,
    pub fraction: f64,
}

impl Valuation {
    pub fn of(a: &Allocation, position: PlayerPositionType, pa: u8) -> Self {
        let current = (position != a.position).then(|| Prices::new(position));
        let fraction = current.map_or(1., |prices| {
            let room = f64::from(pa) - prices.score(&a.high);
            let remaining: f64 = a.remaining.iter().sum();
            if remaining > 0. {
                (room / remaining).clamp(0., 1.)
            } else {
                0.
            }
        });
        Self {
            original: a.prices,
            current,
            fraction,
        }
    }

    pub fn price(&self, i: usize) -> f64 {
        let original = self.original.at(i);
        self.current.map_or(original, |prices| {
            let other = prices.at(i);
            // At zero room the proposal is rejected separately. Keep its
            // nominal cost finite for reporting, including unpriced slots.
            if self.fraction > 0. {
                original.max(other / self.fraction)
            } else {
                original.max(other)
            }
        })
    }
}

pub(super) struct Settlement {
    pub groups: [GroupChange; Group::COUNT],
    pub valuation: Valuation,
    pub over: bool,
    pub clipped: bool,
    pub at_limit: bool,
}

impl Settlement {
    pub fn new(a: &Allocation, position: PlayerPositionType, pa: u8, raw: f32) -> Self {
        let valuation = Valuation::of(a, position, pa);
        let groups = array::from_fn(|g| GroupChange {
            initial: a.initial[g],
            before: a.remaining[g],
            after: a.remaining[g],
            usable: a.remaining[g] * valuation.fraction,
            ..GroupChange::default()
        });
        let ca = raw.round().clamp(1., 200.) as u8;
        Self {
            groups,
            valuation,
            clipped: false,
            over: ca > pa || (pa == 200 && raw > 200.0001),
            at_limit: ca >= pa,
        }
    }

    pub fn limit(
        &mut self,
        a: &mut Allocation,
        before: &Ratings,
        proposed: &Ratings,
        source: GrowthSource,
        pace: Option<(NaiveDate, f32)>,
    ) -> Ratings {
        let mut allowed = *proposed;
        for key in SkillKey::ALL {
            let i = key.idx();
            let Some(g) = Group::of(key).map(|g| g as usize) else {
                allowed[i] = before[i];
                continue;
            };
            if before[i] <= 0. || (self.over && proposed[i] > before[i]) {
                allowed[i] = before[i];
                continue;
            }
            if proposed[i] <= a.high[i] {
                continue;
            }
            let price = self.valuation.price(i);
            let group = &mut self.groups[g];
            let no_share = group.initial > 0. && group.before <= 0.;
            if source == GrowthSource::Layoff
                || (price == 0. && (self.at_limit || no_share))
                || (price > 0. && self.valuation.fraction == 0.)
            {
                allowed[i] = a.high[i];
            } else {
                group.requested += price * (f64::from(proposed[i]) - f64::from(a.high[i]));
            }
        }
        if let Some((date, football)) = pace {
            let total: f64 = a.initial.iter().sum();
            for (g, group) in self.groups.iter_mut().enumerate() {
                if group.requested > 0. && group.initial > 0. {
                    group.pace = Some(a.pace[g].allowance(
                        date,
                        group.initial / total,
                        group.before,
                        football,
                    ));
                }
            }
        }
        for key in SkillKey::ALL {
            let i = key.idx();
            if allowed[i] <= a.high[i] || self.valuation.price(i) == 0. {
                continue;
            }
            let g = Group::of(key).expect("lasting skill") as usize;
            let share = self.groups[g].share();
            if share < 1. {
                let high = f64::from(a.high[i]);
                let value = high + (f64::from(allowed[i]) - high) * share;
                let rounded = value as f32;
                allowed[i] = if f64::from(rounded) > value {
                    rounded.next_down()
                } else {
                    rounded
                };
            }
        }
        allowed
    }

    pub fn costs(&self, high: &Ratings, settled: &Ratings) -> [f64; SkillKey::ALL.len()] {
        array::from_fn(|i| {
            (f64::from(settled[i]) - f64::from(high[i])).max(0.) * self.valuation.price(i)
        })
    }

    pub fn charge(&mut self, a: &mut Allocation, settled: &Ratings) {
        for key in SkillKey::ALL {
            let i = key.idx();
            if settled[i] <= a.high[i] {
                continue;
            }
            let Some(g) = Group::of(key).map(|g| g as usize) else {
                continue;
            };
            let gain = f64::from(settled[i]) - f64::from(a.high[i]);
            self.groups[g].charged += gain * self.valuation.price(i);
            a.high[i] = settled[i];
        }
        for (g, group) in self.groups.iter_mut().enumerate() {
            debug_assert!(group.charged <= group.before + 1e-9);
            group.after = (group.before - group.charged).max(0.);
            a.remaining[g] = group.after;
            if let Some(available) = group.pace {
                debug_assert!(group.charged <= available + 1e-9);
                if !a.pace[g].saturated {
                    a.pace[g].available = (available - group.charged).max(0.);
                    a.pace[g].saturated =
                        group.paced() && !self.clipped && available <= group.before;
                }
            }
        }
    }
}
