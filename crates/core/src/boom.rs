//! Boom pressure on the ground for a steady, level aircraft in layered air
//! with wind.
//!
//! Sound energy is followed along each ray (wave action through a ray tube)
//! and the wave is aged into an N-wave by weak-shock theory. The strength of
//! the source comes from Carlson's shape factor K_S (NASA TP-1122), scaled so
//! that in uniform air the answer is his equation 1 exactly.
//!
//! Directions: `phi` is Carlson's ray azimuth, degrees, 0 straight down and
//! positive to the right of the heading.

use crate::cutoff::unit;
use crate::{sound_speed, Profile, GAMMA, R_AIR};

/// Pressure doubles at hard ground (TP-1122; flight tests gave 1.8 to 2.0).
pub const REFLECTION: f64 = 2.0;
/// Rays flatter than this at the ground are not trusted. The program behind
/// TP-1122 stops at the same angle.
pub const GRAZING_DEG: f64 = 2.0;

/// Aircraft as a boom source.
#[derive(Clone, Copy, Debug)]
pub struct Aircraft {
    /// Length, m.
    pub length: f64,
    /// Weight, N.
    pub weight: f64,
}

/// Shape factor of Concorde, TP-1122 figure 4(b), at K_L = 0, 0.01 ... 0.05.
const CONCORDE: [f64; 6] = [0.050, 0.080, 0.108, 0.131, 0.150, 0.168];

impl Aircraft {
    /// Concorde's shape factor for this flight condition, or None above the
    /// charted lift. `p` is the air pressure at the aircraft.
    pub fn shape_factor(&self, mach: f64, p: f64, phi: f64) -> Option<f64> {
        let kl = (mach * mach - 1.0).sqrt() * self.weight * phi.to_radians().cos()
            / (GAMMA * p * mach * mach * self.length * self.length);
        let x = kl / 0.01;
        if !(0.0..=5.0).contains(&x) {
            return None;
        }
        let i = (x as usize).min(4);
        Some(CONCORDE[i] + (x - i as f64) * (CONCORDE[i + 1] - CONCORDE[i]))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Boom {
    /// Pressure jump at the ground, Pa, with reflection.
    pub pressure: f64,
    /// Time from the first jump to the last, s.
    pub duration: f64,
    /// Landing point right of the ground track, m.
    pub side: f64,
    /// How fast the landing point moves across the track with `phi`, m per radian.
    pub spread: f64,
    /// Angle of the ray above the ground where it lands, degrees.
    pub angle: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum Ground {
    /// The ray turns back up before the ground.
    Misses,
    /// Neighbouring rays cross on the way; this theory gives no pressure.
    Focus,
    Hits(Boom),
}

struct Node {
    z: f64,
    a: f64,
    rho: f64,
    w: (f64, f64),
}

/// The air below the aircraft, from the aircraft down.
pub struct Path {
    nodes: Vec<Node>,
    p0: f64,
}

fn dot(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

impl Path {
    pub const STEP: f64 = 25.0;

    pub fn new(p: &Profile, ground: f64, cruise: f64) -> Self {
        Self::with_step(p, ground, cruise, Self::STEP)
    }

    pub fn with_step(p: &Profile, ground: f64, cruise: f64, step: f64) -> Self {
        let n = ((cruise - ground) / step).ceil().max(1.0) as usize;
        let mut z: Vec<f64> = (0..=n).map(|i| ground + (cruise - ground) * i as f64 / n as f64).collect();
        z.extend(p.levels().iter().map(|l| l.z).filter(|&h| h > ground && h < cruise));
        z.sort_by(|a, b| b.total_cmp(a));
        z.dedup_by(|b, a| *a - *b < 1e-3);
        let nodes = z
            .into_iter()
            .map(|z| {
                let l = p.at(z);
                Node { z, a: sound_speed(l.t), rho: l.p / (R_AIR * l.t), w: (l.east, l.north) }
            })
            .collect();
        Self { nodes, p0: p.at(cruise).p }
    }

    /// Air pressure at the aircraft, Pa.
    pub fn pressure(&self) -> f64 {
        self.p0
    }

    /// Follow the ray leaving at azimuth `phi`. `source` is K_S l^(3/4).
    ///
    /// The horizontal slowness s of a ray never changes in layered air. With
    /// k = (1 - w.s)/a the slowness along the wave normal, the vertical part
    /// is q^(1/2), q = k^2 - s^2, and the ray moves dX = (s + k w/a)/q^(1/2) dz.
    /// Every point of the track sends out the same rays, so a ray tube covers
    /// D = |dX/dphi x track| per metre flown and
    /// P^2 q^(1/2) D / (rho a^2 k^2) stays constant.
    pub fn ray(&self, heading: f64, mach: f64, phi: f64, source: f64) -> Ground {
        let top = &self.nodes[0];
        let h = unit(heading);
        let right = (h.1, -h.0);
        let (sin, cos) = phi.to_radians().sin_cos();
        let beta = (mach * mach - 1.0).sqrt();
        if beta.is_nan() || beta <= 0.0 || cos <= 0.0 {
            return Ground::Misses;
        }
        let c = beta / mach;
        let n = (h.0 / mach + c * sin * right.0, h.1 / mach + c * sin * right.1);
        let dn = (c * cos * right.0, c * cos * right.1);
        let k0 = 1.0 / (top.a + dot(top.w, n));
        let s = (n.0 * k0, n.1 * k0);
        let turn = k0 * k0 * dot(top.w, dn);
        let ds = (dn.0 * k0 - n.0 * turn, dn.1 * k0 - n.1 * turn);
        let v = (mach * top.a * h.0 + top.w.0, mach * top.a * h.1 + top.w.1);
        let speed = dot(v, v).sqrt();
        let track = (v.0 / speed, v.1 / speed);
        let across = |x: (f64, f64)| x.0 * track.1 - x.1 * track.0;

        let slow = |a: f64, w: (f64, f64)| (1.0 - dot(w, s)) / a;
        let root = |a: f64, w: (f64, f64)| (slow(a, w).powi(2) - dot(s, s)).max(0.0).sqrt();
        // Sideways speeds of the ray and of the tube edge, times vertical slowness.
        let shift = |a: f64, w: (f64, f64)| {
            let k = slow(a, w);
            let dk = -dot(w, ds) / a;
            let x = across((s.0 + k * w.0 / a, s.1 + k * w.1 / a));
            let y = across((ds.0 + dk * w.0 / a, ds.1 + dk * w.1 / a));
            (x, y, x * (k * dk - dot(s, ds)))
        };

        let r0 = root(top.a, top.w);
        let (_, y, x) = shift(top.a, top.w);
        let d0 = y / r0 - x / r0.powi(3);
        // Whitham's near field, p = gamma p0 M^2 F / sqrt(2 beta r), r = depth / cos(phi).
        let start = (GAMMA * self.p0 * mach * mach).powi(2) / (2.0 * beta) * cos * d0 * r0
            / (top.rho * top.a * top.a * k0 * k0);
        // Pressure per unit F times the square root of depth.
        let strength = |n: &Node, r: f64, tube: f64| {
            (start * n.rho * (n.a * slow(n.a, n.w)).powi(2) / (r * tube)).sqrt()
        };

        let (mut side, mut tube, mut age) = (0.0, 0.0, 0.0);
        let (mut r1, mut b1) = (r0, strength(top, r0, d0));
        for pair in self.nodes.windows(2) {
            let (up, down) = (&pair[0], &pair[1]);
            let r2 = root(down.a, down.w);
            if r2 <= 0.0 {
                return Ground::Misses;
            }
            let dz = up.z - down.z;
            let a = 0.5 * (up.a + down.a);
            let w = (0.5 * (up.w.0 + down.w.0), 0.5 * (up.w.1 + down.w.1));
            let (x, y, xk) = shift(a, w);
            // Exact for q linear in height, which is what lets a ray graze.
            let one = 2.0 * dz / (r1 + r2);
            side += x * one;
            tube += y * one - xk * one / (r1 * r2);
            if tube <= 0.0 {
                return Ground::Focus;
            }
            let (z1, z2) = (top.z - up.z, top.z - down.z);
            let b2 = strength(down, r2, tube / z2);
            let k = slow(a, w);
            age += 0.5 * (GAMMA + 1.0) * mach / k0 * 0.5 * (b1 + b2) * 2.0 * (z2.sqrt() - z1.sqrt()) * k * k
                / (0.5 * (up.rho + down.rho) * a * a)
                * 2.0 / (r1 + r2);
            (r1, b1) = (r2, b2);
        }
        let last = &self.nodes[self.nodes.len() - 1];
        // Area under the front half of the F-function, from K_S.
        let front = (source * (GAMMA + 1.0).sqrt() / (2f64.powf(0.25) * GAMMA)).powi(2);
        Ground::Hits(Boom {
            pressure: REFLECTION * b1 / (top.z - last.z).sqrt() * (2.0 * front / age).sqrt(),
            duration: 2.0 * (2.0 * front * age).sqrt() * k0 / mach,
            side,
            spread: tube,
            angle: (r1 / slow(last.a, last.w)).asin().to_degrees(),
        })
    }

    /// Strongest boom on the ground and the strip it covers, for an aircraft
    /// shaped like Concorde. None when nothing lands.
    pub fn carpet(&self, heading: f64, mach: f64, craft: Aircraft) -> Option<Carpet> {
        let at = |phi: f64| {
            let ks = craft.shape_factor(mach, self.p0, phi)?;
            match self.ray(heading, mach, phi, ks * craft.length.powf(0.75)) {
                Ground::Hits(b) => Some((phi, b)),
                _ => None,
            }
        };
        let hits: Vec<_> = (-89..=89).filter_map(|i| at(i as f64)).collect();
        let edge = |(mut inside, mut b): (f64, Boom), step: f64| {
            let mut outside = inside + step;
            for _ in 0..12 {
                let mid = 0.5 * (inside + outside);
                match at(mid) {
                    Some(m) => (inside, b) = m,
                    None => outside = mid,
                }
            }
            b.side
        };
        let (left, right) = (edge(*hits.first()?, -1.0), edge(*hits.last()?, 1.0));
        let strongest = hits
            .iter()
            .map(|h| h.1)
            .filter(|b| b.angle >= GRAZING_DEG)
            .max_by(|a, b| a.pressure.total_cmp(&b.pressure));
        Some(Carpet { strongest, left, right })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Carpet {
    /// Strongest boom. None when every ray only grazes the ground.
    pub strongest: Option<Boom>,
    /// Edges of the strip, m right of the ground track.
    pub left: f64,
    pub right: f64,
}
