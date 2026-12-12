use super::{Crowd, Stature, Terrace, Throng};

/// A block and the access space on either side, in the bank's own frame.
/// Slot numbers are continuous across aisles so ticket hashes and capacity
/// do not depend on the number of openings.
#[derive(Clone, Copy)]
pub(crate) struct Block {
    pub left: f32,
    pub right: f32,
    pub first: usize,
    pub count: usize,
}

impl Block {
    pub fn pitch(self) -> f32 {
        (self.right - self.left) / self.count as f32
    }

    pub fn centre(self, index: usize) -> f32 {
        self.left + (index as f32 + 0.5) * self.pitch()
    }
}

pub(crate) struct Seating {
    pub slots: usize,
    pub tier: Option<usize>,
    blocks: usize,
    length: f32,
}

impl Seating {
    pub fn plan(terrace: &Terrace, throng: Throng) -> Self {
        let run = (terrace.length - 2. * Crowd::REACH * (1. + Crowd::SPREAD)).max(0.);
        let slots = (run / throng.spacing).floor() as usize;
        let tier = Stature::tiered(terrace.rows)
            .then(|| (terrace.rows as f32 * Stature::TIER).ceil() as usize);
        Self {
            slots,
            tier,
            blocks: (terrace.length / 22.).ceil().max(1.) as usize,
            length: terrace.length,
        }
    }

    pub fn entrance(&self, row: usize) -> bool {
        self.tier.is_some_and(|tier| row < tier && row + 3 >= tier)
    }

    pub fn spans(&self, row: usize) -> impl Iterator<Item = Block> + '_ {
        let step = self.length / self.blocks as f32;
        // A widened landing at the upper tier keeps even raised hands behind
        // the rails. Reserve the same jambs across all three opening rows.
        let margin = if self.entrance(row) { 1.55 } else { 0.96 };
        (0..self.blocks).filter_map(move |i| {
            let first = self.slots * i / self.blocks;
            let count = self.slots * (i + 1) / self.blocks - first;
            let edge = |n: usize| step * n as f32 - self.length * 0.5;
            (count > 0).then(|| Block {
                first,
                count,
                left: edge(i) + if i == 0 { 0.56 } else { margin },
                right: edge(i + 1) - if i + 1 == self.blocks { 0.56 } else { margin },
            })
        })
    }

    pub fn aisles(&self) -> impl Iterator<Item = f32> + '_ {
        (1..self.blocks).map(|i| self.length * (i as f32 / self.blocks as f32 - 0.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::config::VenueInfo;
    use crate::scene::pitch::Stands;
    use bevy::prelude::default;

    #[test]
    fn the_same_tickets_fit_around_each_landing() {
        for (capacity, youth) in [(300, false), (5000, true), (62000, false)] {
            let stature = Stature::of(&VenueInfo {
                capacity,
                attendance: capacity,
                youth,
                ..default()
            });
            for plan in Stands::plan(stature) {
                let t = plan.terrace();
                let full = Seating::plan(t, Throng::FULL);
                let spare = Seating::plan(t, Throng::SPARE);
                assert_eq!(full.slots, spare.slots);
                for row in 0..t.rows {
                    let mut next = 0;
                    for block in full.spans(row) {
                        assert_eq!(block.first, next);
                        assert!(block.pitch() > 0.54);
                        for seat in 0..block.count {
                            let x = block.centre(seat);
                            assert!(x.abs() + 0.44 < t.length * 0.5);
                            let width = if full.entrance(row) { 1.30 } else { 0.70 };
                            assert!(full.aisles().all(|a| (x - a).abs() > width + 0.44));
                            next += 1;
                        }
                    }
                    assert_eq!(next, full.slots);
                }
            }
        }
    }
}
