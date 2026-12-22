//! The coarse knots carry tension between panels. The render mesh samples
//! their displacement, so the weave can be much finer than the wave solver.
use super::motion::Strike;
use super::{NetPanel, Netting, Vec2, Vec3};
use std::mem;

struct Knot {
    rest: Vec3,
    normal: Vec3,
    fixed: bool,
}

struct Link {
    a: usize,
    b: usize,
    weight: f32,
}

struct Grid {
    width: usize,
    height: usize,
    knots: Vec<usize>,
}

impl Grid {
    fn build(panel: &NetPanel, size: [usize; 2], cloth: &mut Cloth) -> Self {
        let [width, height] = size;
        let mut knots = Vec::with_capacity((width + 1) * (height + 1));
        for row in 0..=height {
            for col in 0..=width {
                let u = 2. * col as f32 / width as f32 - 1.;
                let v = row as f32 / height as f32;
                let rest = panel.point(u, v) + panel.origin;
                let id = cloth.knot(rest, panel.normal);
                let i = knots.len();
                if row != 0 {
                    cloth.join(knots[i - width - 1], id);
                }
                if col != 0 {
                    cloth.join(knots[i - 1], id);
                }
                knots.push(id);
            }
        }
        Self {
            width,
            height,
            knots,
        }
    }

    // Catmull-Rom interpolation keeps a smooth silhouette between knots
    // and passes exactly through the supports at the boundaries.
    fn interpolate(&self, uv: Vec2, offsets: &[Vec3]) -> Vec3 {
        let x = (uv.x * 0.5 + 0.5) * self.width as f32;
        let y = uv.y * self.height as f32;
        Self::curve(y, self.height, |row| {
            let start = row * (self.width + 1);
            Self::curve(x, self.width, |col| offsets[self.knots[start + col]])
        })
    }

    fn curve(at: f32, end: usize, point: impl Fn(usize) -> Vec3) -> Vec3 {
        let i = at as usize;
        if i >= end {
            return point(end);
        }
        let t = at - i as f32;
        let a = point(i.saturating_sub(1));
        let b = point(i);
        let c = point(i + 1);
        let d = point((i + 2).min(end));
        let tangent = (c - a) * (1. - t) - (d - b) * t;
        b.lerp(c, t * t * (3. - 2. * t)) + tangent * (0.5 * t * (1. - t))
    }
}

#[derive(Default)]
struct Cloth {
    knots: Vec<Knot>,
    links: Vec<Link>,
    mode: Vec<f32>,
    frequency: f32,
}

impl Cloth {
    /// Joined edges use the very same masses. Only the frame, foot and
    /// two rear suspension points can take momentum out of the cloth.
    fn knot(&mut self, rest: Vec3, normal: Vec3) -> usize {
        if let Some(i) = self
            .knots
            .iter()
            .position(|k| k.rest.distance_squared(rest) < 1e-8)
        {
            self.knots[i].normal += normal;
            return i;
        }
        let fixed = Netting::freedom(rest) == 0.;
        let id = self.knots.len();
        self.knots.push(Knot {
            rest,
            normal,
            fixed,
        });
        id
    }

    fn join(&mut self, i: usize, j: usize) {
        let a = i.min(j);
        let b = i.max(j);
        let length = self.knots[a].rest.distance(self.knots[b].rest);
        // Pre-tension gives c² dt² / length² for a transverse wave.
        // Cap the sum over four neighbours below the stability limit.
        let across = (self.knots[a].rest.z - self.knots[b].rest.z).abs() > 0.1;
        let speed = if across { 18. } else { 10. };
        let weight = (speed * Pulse::DT / length).powi(2).min(0.35);
        self.links.push(Link { a, b, weight });
    }

    fn finish(&mut self) {
        self.links.sort_unstable_by_key(|link| (link.a, link.b));
        self.links.dedup_by_key(|link| (link.a, link.b));
        for knot in &mut self.knots {
            knot.normal = knot.normal.normalize();
        }
        self.suspension();
    }

    fn tension(&self, positions: &[f32], next: &mut [f32]) {
        for link in &self.links {
            let pull = (positions[link.b] - positions[link.a]) * link.weight;
            next[link.a] += pull;
            next[link.b] -= pull;
        }
        for (value, knot) in next.iter_mut().zip(&self.knots) {
            if knot.fixed {
                *value = 0.;
            }
        }
    }

    /// Find the broadest swing permitted by the actual cords and pins.
    /// Relax a uniform displacement to remove the short wavelengths, then
    /// take the ratio of elastic energy to modal mass (Rayleigh quotient).
    fn suspension(&mut self) {
        let mut mode: Vec<_> = self
            .knots
            .iter()
            .map(|k| if k.fixed { 0. } else { 1. })
            .collect();
        let mut next = mode.clone();
        for _ in 0..48 {
            next.copy_from_slice(&mode);
            self.tension(&mode, &mut next);
            mem::swap(&mut mode, &mut next);
        }
        let peak = mode.iter().copied().fold(0., f32::max);
        for amplitude in &mut mode {
            *amplitude /= peak;
        }
        let mass = mode.iter().map(|x| x * x).sum::<f32>();
        let stiffness = self
            .links
            .iter()
            .map(|l| l.weight * (mode[l.a] - mode[l.b]).powi(2))
            .sum::<f32>();
        self.frequency = (stiffness / mass).sqrt() / Pulse::DT;
        self.mode = mode;
    }
}

/// One impulse response. Superposition lets a second touch arrive before
/// the first one has died away. Only the two bracketing steps are stored.
#[derive(Default)]
struct Pulse {
    strike: Option<Strike>,
    step: usize,
    current: Vec<f32>,
    next: Vec<f32>,
}

impl Pulse {
    const DT: f32 = 0.008;
    // The slack weave gathers into the pocket. The rest of the impulse
    // loads the suspended net, which swings on a longer time scale.
    const SWING: f32 = 0.36;

    fn start(&mut self, cloth: &Cloth, strike: Strike) {
        self.strike = Some(strike);
        self.step = 0;
        self.current.resize(cloth.knots.len(), 0.);
        self.current.fill(0.);
        self.next.clear();
        // Spread the impulse across the cords gathered into the pocket.
        // Beyond the footprint, movement can only arrive through links.
        for k in &cloth.knots {
            let r2 = k.rest.distance_squared(strike.point);
            let weight = (1. - r2 / 1.6_f32.powi(2)).max(0.).powi(3);
            self.next.push(if k.fixed {
                0.
            } else {
                strike.speed * (1. - Self::SWING) * Self::DT * weight
            });
        }
    }

    /// Damped central differences. Each stretched link applies equal and
    /// opposite forces. The fixed knots reflect the arriving wave.
    fn advance(&mut self, cloth: &Cloth) {
        let drag = (-3.4 * Self::DT).exp();
        for (old, &here) in self.current.iter_mut().zip(&self.next) {
            *old = here + (here - *old) * drag;
        }
        cloth.tension(&self.next, &mut self.current);
        mem::swap(&mut self.current, &mut self.next);
        self.step += 1;
    }

    fn sample(&mut self, cloth: &Cloth, strike: Strike, now: f64, offsets: &mut [Vec3]) {
        let age = (now - strike.at) as f32 * 0.001;
        let time = age / Self::DT;
        let step = time as usize;
        if self.strike != Some(strike) || step < self.step {
            self.start(cloth, strike);
        }
        while self.step < step {
            self.advance(cloth);
        }
        let fraction = time - step as f32;
        let fade = ((Strike::LIFETIME_MS as f32 * 0.001 - age) / 0.45).clamp(0., 1.);
        let swing = strike.speed * Self::SWING / cloth.frequency;
        for (i, offset) in offsets.iter_mut().enumerate() {
            // A pull travels along the taut perimeter before each part
            // of the bag takes up the load. The pins never move.
            let delay = cloth.knots[i].rest.distance(strike.point) / 30.;
            let t = (age - delay).max(0.);
            let sway = swing * cloth.mode[i] * (cloth.frequency * t).sin() * (-2.45 * t).exp();
            let a = self.current[i];
            let displacement = a + (self.next[i] - a) * fraction + sway;
            // The whole bag follows the shot. At a fold some of the
            // tension also lifts the roof or opens the side outwards.
            let direction = strike.normal.lerp(cloth.knots[i].normal, 0.45);
            *offset += direction * (displacement * fade);
        }
    }
}

pub(super) struct Fabric {
    cloth: Cloth,
    grids: [Grid; 4],
    pulses: Vec<Pulse>,
    offsets: Vec<Vec3>,
}

impl Fabric {
    pub(super) fn new(panels: &[NetPanel; 4]) -> Self {
        // Equal division counts along matching seams. The back is 7.25 m
        // wide, the walls 1.15 m high at the rear and the roof 2.3 m long.
        let mut cloth = Cloth::default();
        let sizes = [[24, 4], [7, 4], [7, 4], [24, 7]];
        let grids = [0, 1, 2, 3].map(|i| Grid::build(&panels[i], sizes[i], &mut cloth));
        cloth.finish();
        let offsets = vec![Vec3::ZERO; cloth.knots.len()];
        Self {
            cloth,
            grids,
            pulses: Vec::new(),
            offsets,
        }
    }

    pub(super) fn solve(&mut self, strikes: &[Strike], now: f64) {
        self.offsets.fill(Vec3::ZERO);
        if self.pulses.len() < strikes.len() {
            self.pulses.resize_with(strikes.len(), Pulse::default);
        }
        for (pulse, &strike) in self.pulses.iter_mut().zip(strikes) {
            pulse.sample(&self.cloth, strike, now, &mut self.offsets);
        }
    }

    pub(super) fn displacement(&self, face: usize, uv: Vec2) -> Vec3 {
        self.grids[face].interpolate(uv, &self.offsets)
    }
}
