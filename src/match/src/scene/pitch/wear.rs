//! Fixed venue traffic, measured in metres on the playing surface.
use super::{Field, Textures, Upkeep};
use glam::Vec2;

#[derive(Clone, Copy)]
pub(super) struct Wear {
    spread: f32,
    severity: f32,
}

impl Wear {
    pub(super) fn new(upkeep: Upkeep, style: f32) -> Self {
        let neglect = 1. - upkeep.kept;
        Self {
            spread: 0.90 + 0.35 * neglect + 0.08 * style,
            severity: (0.36 + 0.09 * style) * upkeep.worn() + 0.30 * neglect,
        }
    }

    pub(super) fn at(self, point: Vec2) -> f32 {
        let depth = Field::HALF_LENGTH - point.x.abs();
        if depth <= 0. || point.y.abs() >= Field::HALF_WIDTH {
            return 0.;
        }
        let traffic = if depth < Field::GOAL_AREA_DEPTH {
            self.goal(Vec2::new(depth, point.y), point.x.signum())
        } else {
            self.restart(point, depth).max(self.routes(point))
        };
        (traffic * self.severity).clamp(0., 1.)
    }

    fn ease(t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    // Skew each footfall along its push. Increasing spread can only add
    // damage at a given point, so gaps close gradually as upkeep declines.
    fn scuff(self, offset: Vec2, reach: Vec2, lean: f32) -> f32 {
        let delta = Vec2::new(offset.x - lean * offset.y, offset.y);
        Self::ease(1. - (delta / (reach * self.spread)).length_squared())
    }

    fn restart(self, point: Vec2, depth: f32) -> f32 {
        let centre = point.x.abs() < 3.;
        let offset = if centre {
            point
        } else {
            Vec2::new(depth - Field::PENALTY_SPOT_DISTANCE, point.y)
        };
        if offset.length_squared() > 9. {
            return 0.;
        }
        let side = if centre { 1. } else { point.x.signum() };
        let step = Vec2::new(0.78, -0.32 * side);
        let p = offset
            + 0.13
                * Vec2::new(
                    Textures::grain(point * 2.1),
                    Textures::grain(point * 1.8 + Vec2::splat(11.)),
                );
        let spot = self.scuff(p, Vec2::new(0.91, 0.74), 0.32 * side);
        let approach = self.scuff(p - step, Vec2::new(0.76, 0.42), -0.4 * side);
        let plant = self.scuff(p + step * 0.67, Vec2::new(0.47, 0.62), 0.18);
        let pressure = if centre { 0.49 } else { 0.56 };
        pressure * spot.max(0.61 * approach).max(0.55 * plant)
    }

    fn routes(self, point: Vec2) -> f32 {
        let flank = Field::HALF_WIDTH - point.y.abs();
        let pressure = if flank < 6. && point.x.abs() < 39. {
            // Runs stray in and out from the touchline and thin near the corners.
            let lane = 2.65 + Textures::grain(point / 6.);
            let width = Self::ease(1. - (flank - lane).abs() / (1.45 * self.spread));
            0.26 * width * Self::ease(flank) * Self::ease((39. - point.x.abs()) / 8.)
        } else if point.x.abs() < 26. && point.y.abs() < 20. {
            let midfield = Self::ease(1. - (point / Vec2::new(26., 20.)).length_squared());
            let circle = (point.length() - Field::CENTRE_CIRCLE_RADIUS).abs();
            0.17 * midfield + 0.10 * Self::ease(1. - circle / (2.1 * self.spread))
        } else {
            return 0.;
        };
        // The same threshold breaks up both the circle and the running lanes.
        let traffic = Textures::grain(point * Vec2::new(0.48, 0.86))
            + 0.43 * Textures::grain(point * 1.68 + Vec2::new(9., 7.));
        pressure * Self::ease((traffic - 0.19 + 0.34 * (self.spread - 1.)) * 1.75)
    }

    fn goal(self, local: Vec2, end: f32) -> f32 {
        if local.y.abs() > Field::PHYSICS_GOAL_HALF_WIDTH + 1.5 {
            return 0.;
        }
        let seed = local * 1.52 + Vec2::new(17. * end, -9.11);
        let point = local
            + Vec2::new(
                0.19 * Textures::grain(seed),
                0.23 * Textures::grain(Vec2::new(seed.y + 22., seed.x)),
            );
        // Place the marks relative to the goal area and posts. Stagger the
        // feet and the depth of the landings differently at the two ends.
        let mut worn = 0.;
        let mut mark = |depth, side, length, width, lean, pressure| {
            let at = Vec2::new(
                depth * Field::GOAL_AREA_DEPTH,
                side * Field::PHYSICS_GOAL_HALF_WIDTH,
            );
            let impact = self.scuff(point - at, Vec2::new(length, width), lean);
            worn += (1. - worn) * impact * pressure;
        };
        // Stance and short steps forward.
        mark(0.285, -0.13 + 0.035 * end, 0.87, 0.61, 0.18, 1.);
        mark(
            0.26 - 0.052 * end,
            0.126 + 0.024 * end,
            0.73,
            0.60,
            -0.33,
            1.,
        );
        mark(0.135, -0.015 * end, 0.47, 0.86, 0.06 * end, 0.71);
        mark(0.48, -0.10 * end, 0.74, 0.87, -0.33 * end, 0.72);
        // Push-offs and landings towards the posts.
        mark(0.395, 0.38 + 0.03 * end, 0.61, 0.84, 0.48, 0.89);
        mark(0.30, -0.42 + 0.025 * end, 0.56, 0.94, -0.29, 0.87);
        mark(0.217 + 0.07 * end, 0.74, 0.66, 1.05, -0.27, 0.83);
        mark(0.23 - 0.047 * end, -0.76, 0.66, 0.97, 0.18, 0.81);
        mark(0.54, 0.65 * end, 0.51, 0.76, 0.35 * end, 0.53);

        let breaks = 1. + 0.22 * Textures::grain(seed * 1.7) + 0.12 * Textures::grain(seed * 0.52);
        worn * breaks * Self::ease(local.x / 0.48)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn wear_increases_in_busy_zones_and_leaves_quiet_grass_intact() {
        for style in [0.2, 0.65, 1.] {
            let mut last = vec![0.; 421 * 273];
            let mut previous_area = 0;
            let mut previous_soil = 0;
            for kept in [1., 0.5, 0.] {
                let wear = Wear::new(Upkeep::at(kept), style);
                let mut peaks = [0.0_f32; 2];
                let mut secondary = 0.0_f32;
                let (mut area, mut soil) = (0, 0);
                for (i, before) in last.iter_mut().enumerate() {
                    let p = Vec2::new((i % 421) as f32 - 210., (i / 421) as f32 - 136.) * 0.25;
                    let damage = wear.at(p);
                    assert!((*before..=1.).contains(&damage), "regression at {p:?}");
                    *before = damage;
                    area += usize::from(damage > 0.1);
                    soil += usize::from(damage > 0.91);
                    if Field::HALF_LENGTH - p.x.abs() < Field::GOAL_AREA_DEPTH {
                        let end = usize::from(p.x > 0.);
                        peaks[end] = peaks[end].max(damage);
                    } else {
                        secondary = secondary.max(damage);
                    }
                }
                assert!(peaks.iter().all(|&peak| peak > secondary));
                assert!(area > previous_area);
                assert!(soil >= previous_soil);
                if kept == 1. {
                    assert_eq!(soil, 0);
                } else if kept == 0. {
                    assert!(soil > previous_soil);
                }
                (previous_area, previous_soil) = (area, soil);
                for side in [-1., 1.] {
                    let mark = Field::HALF_LENGTH - Field::PENALTY_SPOT_DISTANCE;
                    let quiet = wear.at(Vec2::new(30., side * 19.));
                    assert_eq!(quiet, 0.);
                    for x in [0., mark * side] {
                        assert!(wear.at(Vec2::new(x, 0.)) > quiet + 0.15);
                    }
                    for i in -240..=240 {
                        let d = i as f32 * 0.25;
                        assert_eq!(wear.at(Vec2::new(d, Field::HALF_WIDTH * side)), 0.);
                        assert_eq!(wear.at(Vec2::new(Field::HALF_LENGTH * side, d)), 0.);
                        assert_eq!(wear.at(Vec2::new(d, (Field::HALF_WIDTH + 1.) * side)), 0.);
                    }
                }
            }
        }
    }

    #[test]
    fn the_circle_midfield_and_both_wings_have_gaps() {
        for kept in [0., 0.5, 1.] {
            let wear = Wear::new(Upkeep::at(kept), 0.2);
            let mut scuffs = [0; 4];
            let mut healthy = [0; 4];
            for i in 0..360 {
                let t = i as f32 / 360.;
                let wing = Vec2::new(t * 66. - 33., Field::HALF_WIDTH - 2.6);
                let circle = Vec2::from_angle(t * TAU) * Field::CENTRE_CIRCLE_RADIUS;
                let middle = Vec2::new(t * 34. - 17., 4.5);
                for (j, point) in [wing, -wing, circle, middle].into_iter().enumerate() {
                    let damage = wear.at(point);
                    healthy[j] += i32::from(damage == 0.);
                    scuffs[j] += i32::from(damage > 0.015);
                }
            }
            assert!(healthy.iter().all(|&n| n > 40), "{healthy:?}");
            assert!(scuffs.iter().all(|&n| n > 12), "{scuffs:?}");
        }
    }

    #[test]
    fn both_keepers_leave_broken_lateral_wear_inside_the_posts() {
        for kept in [0., 0.5, 1.] {
            let wear = Wear::new(Upkeep::at(kept), 0.2);
            let mut footprints = Vec::new();
            for end in [-1., 1.] {
                let sample =
                    |depth: f32, side| wear.at(Vec2::new(end * (Field::HALF_LENGTH - depth), side));
                let mut mask = Vec::new();
                let mut low = Vec2::splat(f32::MAX);
                let mut high = Vec2::splat(f32::MIN);
                let mut peak = 0.;
                let mut peak_at = Vec2::ZERO;
                let mut gaps = 0;
                for i in 0..=44 {
                    for j in -40..=40 {
                        let p = Vec2::new(i as f32, j as f32) * 0.125;
                        let damage = sample(p.x, p.y);
                        if damage > peak {
                            peak = damage;
                            peak_at = p;
                        }
                        mask.push(damage > 0.15);
                        if damage > 0.15 {
                            low = low.min(p);
                            high = high.max(p);
                        }
                        if (0.75..=2.5).contains(&p.x) && p.y.abs() < 3. && damage < 0.06 {
                            gaps += 1;
                        }
                    }
                }
                assert!(peak > 0.33 && peak_at.x > 0. && peak_at.x < 3.);
                assert!(peak_at.y.abs() < Field::PHYSICS_GOAL_HALF_WIDTH);
                assert!(low.y < -2.5 && high.y > 2.5 && high.y - low.y > high.x - low.x);
                assert!(gaps > 20, "no grass between scuffs at {end}, upkeep {kept}");
                for depth in [0., 5.5, 7., 8.5] {
                    assert_eq!(sample(depth, 0.), 0.);
                }
                footprints.push(mask);
            }
            let different = footprints[0]
                .iter()
                .zip(&footprints[1])
                .filter(|(a, b)| a != b)
                .count();
            assert!(different > 200, "goal outlines are too similar");
        }
    }
}
