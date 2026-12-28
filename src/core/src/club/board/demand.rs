use chrono::NaiveDate;
use std::collections::VecDeque;
use std::mem::take;

#[derive(Clone, Copy, Debug)]
pub struct HomeGate {
    pub date: NaiveDate,
    pub capacity: u32,
    pub attendance: u32,
    pub unmet: u32,
    pub ordinary: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DemandSummary {
    pub matches: u32,
    pub sellouts: u32,
    pub occupancy: f32,
    pub excess: f32,
    pub trajectory: f32,
}

impl DemandSummary {
    pub fn sustained(self) -> bool {
        self.matches >= 6
            && self.sellouts * 3 >= self.matches * 2
            && self.occupancy >= 0.95
            && self.excess >= 0.04
            && self.trajectory >= -0.05
    }
}

#[derive(Clone, Debug, Default)]
pub struct GateHistory {
    pub gates: VecDeque<HomeGate>,
    pub approved_on: Option<(NaiveDate, DemandSummary)>,
    pending: u64,
}

impl GateHistory {
    pub fn record(&mut self, date: NaiveDate, capacity: u32, demand: f32, ordinary: bool) {
        if capacity == 0 {
            return;
        }
        let sold = (capacity as f32 * demand).round() as u32;
        let attendance = sold.min(capacity);
        self.pending += u64::from(attendance);
        if self.gates.len() >= 40 {
            self.gates.pop_front();
        }
        self.gates.push_back(HomeGate {
            date,
            capacity,
            attendance,
            unmet: sold.saturating_sub(capacity),
            ordinary,
        });
    }

    pub fn take_paid_attendance(&mut self) -> u64 {
        take(&mut self.pending)
    }

    pub fn summary(&self, today: NaiveDate) -> DemandSummary {
        let mut summary = DemandSummary::default();
        let mut recent = 0.0;
        for gate in self
            .gates
            .iter()
            .rev()
            .filter(|g| g.ordinary && (0..=365).contains(&(today - g.date).num_days()))
            .take(16)
        {
            let ratio = gate.attendance as f32 / gate.capacity as f32;
            summary.matches += 1;
            summary.sellouts += u32::from(gate.attendance == gate.capacity);
            summary.occupancy += ratio;
            summary.excess += gate.unmet as f32 / gate.capacity as f32;
            if summary.matches <= 4 {
                recent += ratio;
            }
        }
        let count = summary.matches.max(1) as f32;
        summary.occupancy /= count;
        summary.excess /= count;
        summary.trajectory = recent / count.min(4.0) - summary.occupancy;
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::board::{
        BoardContext, BoardDecision, BoardFacility, ClubBoard, InfrastructurePriority,
    };
    use chrono::Duration;

    #[test]
    fn one_derby_cannot_replace_ordinary_sellouts_with_unmet_demand() {
        let mut board = ClubBoard::new();
        board.vision.infrastructure_priority = InfrastructurePriority::Stadium;
        let mut ctx = BoardContext::new();
        ctx.balance = 120_000_000;
        ctx.date = NaiveDate::from_ymd_opt(2027, 6, 1).unwrap();
        for index in 1..=8 {
            board
                .gates
                .record(ctx.date - Duration::days(index * 7), 40000, 0.5, true);
        }
        board.gates.record(ctx.date, 40000, 1.8, false);
        ctx.demand = board.gates.summary(ctx.date);
        assert_eq!(ctx.demand.sellouts, 0);
        let approved = |decision: &BoardDecision| {
            matches!(
                decision,
                BoardDecision::ApproveFacilityUpgrade {
                    facility: BoardFacility::Stadium,
                    ..
                }
            )
        };
        assert!(!board.run_facility_review(&ctx, 2027).iter().any(approved));
        ctx.date += Duration::days(366);
        for index in 1..=10 {
            board
                .gates
                .record(ctx.date - Duration::days(index * 7), 40000, 1.12, true);
        }
        ctx.demand = board.gates.summary(ctx.date);
        assert_eq!(ctx.demand.sellouts, 10);
        assert!(board.run_facility_review(&ctx, 2028).iter().any(approved));
        assert_eq!(board.gates.approved_on.unwrap().1.matches, 10);
    }
}
