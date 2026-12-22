//! Secondary booms: sound that climbs above the aircraft, bends in the warm,
//! windy air 30 to 60 km up and returns to the ground 150 km or more away.
//!
//! Rays are stepped in time through weather that varies in all three
//! directions, which matters here. In air that is the same everywhere, a
//! flight whose boom cannot reach the ground directly cannot send one back
//! from above either, because both would need the same ground speed. Only a
//! change of weather along the way can let one land.
//!
//! Strength follows wave action along a tube of neighbouring rays plus the
//! same weak-shock ageing as `boom`. It leaves out what focusing does to the
//! shape of the wave, so it is a rough estimate.
//!
//! Positions are metres east, north and up from the point below the aircraft
//! at sea level.

use crate::boom::{Aircraft, GRAZING_DEG, REFLECTION};
use crate::cutoff::unit;
use crate::route::EARTH_R;
use crate::{sound_speed, Profile, GAMMA, R_AIR};

/// Strength is averaged over a strip this wide, m. Ray theory gives endless
/// pressure on a focus line, and Rickley and Pierce put the real width of
/// one near 10 km.
pub const STRIP: f64 = 10_000.0;
/// Angle between neighbouring rays, degrees.
pub const FAN: f64 = 0.25;
/// Time step, s.
pub const STEP: f64 = 3.0;
/// Rays are dropped after this long, s.
const LONGEST: f64 = 3_600.0;

type V3 = [f64; 3];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Sound speed and wind on a regular grid around the aircraft.
pub struct Block {
    half: f64,
    n: usize,
    top: f64,
    layers: usize,
    /// Sound speed, east wind, north wind.
    air: Vec<[f64; 3]>,
    ground: Vec<f64>,
    /// Density of the middle column at each height.
    rho: Vec<f64>,
}

/// Air at a point: sound speed, wind, and how each changes east, north and up.
struct Air {
    v: [f64; 3],
    d: [[f64; 3]; 3],
}

impl Block {
    pub const DZ: f64 = 250.0;

    /// Square of side 2 `half` with `n` columns each way, from `column(east,
    /// north)`. None when a column is missing. The block ends at the lowest
    /// top of its columns.
    pub fn new(half: f64, n: usize, column: impl Fn(f64, f64) -> Option<Profile>) -> Option<Self> {
        Self::around(half, n, EARTH_R, column)
    }

    /// The same over a planet of another radius. An endless one is flat, as
    /// in the layered theory this is checked against.
    pub fn around(half: f64, n: usize, radius: f64, column: impl Fn(f64, f64) -> Option<Profile>) -> Option<Self> {
        let at = |i: usize| -half + 2.0 * half * i as f64 / (n - 1) as f64;
        let mut columns = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                columns.push(column(at(i), at(j))?);
            }
        }
        let top = columns.iter().map(Profile::top).fold(f64::INFINITY, f64::min);
        let layers = (top / Self::DZ) as usize + 1;
        let mut air = Vec::with_capacity(n * n * layers);
        for c in &columns {
            for k in 0..layers {
                let z = k as f64 * Self::DZ;
                let l = c.at(z);
                // Distances are measured along the ground, and the same angle
                // around the Earth is longer higher up.
                let round = 1.0 / (1.0 + z / radius);
                air.push([sound_speed(l.t) * round, l.east * round, l.north * round]);
            }
        }
        let middle = &columns[n / 2 * n + n / 2];
        let rho = (0..layers)
            .map(|k| {
                let l = middle.at(k as f64 * Self::DZ);
                l.p / (R_AIR * l.t)
            })
            .collect();
        let ground = columns.iter().map(Profile::base).collect();
        Some(Self { half, n, top: (layers - 2) as f64 * Self::DZ, layers, air, ground, rho })
    }

    fn inside(&self, x: V3) -> bool {
        x[0].abs() < self.half && x[1].abs() < self.half && x[2] < self.top
    }

    fn cell(&self, x: f64) -> (usize, f64) {
        let g = ((x + self.half) / (2.0 * self.half) * (self.n - 1) as f64).clamp(0.0, (self.n - 1) as f64);
        let i = (g as usize).min(self.n - 2);
        (i, g - i as f64)
    }

    fn ground(&self, x: f64, y: f64) -> f64 {
        let ((i, f), (j, g)) = (self.cell(x), self.cell(y));
        let h = |i: usize, j: usize| self.ground[j * self.n + i];
        (1.0 - g) * ((1.0 - f) * h(i, j) + f * h(i + 1, j)) + g * ((1.0 - f) * h(i, j + 1) + f * h(i + 1, j + 1))
    }

    fn density(&self, z: f64) -> f64 {
        let g = (z / Self::DZ).clamp(0.0, (self.layers - 1) as f64);
        let k = (g as usize).min(self.layers - 2);
        let f = g - k as f64;
        self.rho[k].powf(1.0 - f) * self.rho[k + 1].powf(f)
    }

    /// Straight-line between columns, quadratic spline in height so that the
    /// bending has no sudden jumps.
    fn at(&self, x: V3) -> Air {
        let ((i, f), (j, g)) = (self.cell(x[0]), self.cell(x[1]));
        let side = (self.n - 1) as f64 / (2.0 * self.half);
        let h = (x[2] / Self::DZ).clamp(0.0, (self.layers - 1) as f64);
        let k = (h.round() as usize).clamp(1, self.layers - 2);
        let t = (h - k as f64).clamp(-0.5, 0.5);
        let up = [0.5 * (0.5 - t).powi(2), 0.75 - t * t, 0.5 * (0.5 + t).powi(2)];
        let dup = [t - 0.5, -2.0 * t, t + 0.5].map(|d| d / Self::DZ);
        let mut out = Air { v: [0.0; 3], d: [[0.0; 3]; 3] };
        for (di, wx, dx) in [(0, 1.0 - f, -side), (1, f, side)] {
            for (dj, wy, dy) in [(0, 1.0 - g, -side), (1, g, side)] {
                let base = ((j + dj) * self.n + i + di) * self.layers + k - 1;
                for q in 0..3 {
                    let (mut v, mut dv) = (0.0, 0.0);
                    for m in 0..3 {
                        let a = self.air[base + m][q];
                        v += up[m] * a;
                        dv += dup[m] * a;
                    }
                    out.v[q] += wx * wy * v;
                    out.d[q][0] += dx * wy * v;
                    out.d[q][1] += wx * dy * v;
                    out.d[q][2] += wx * wy * dv;
                }
            }
        }
        out
    }

    /// Velocity of the ray and the rate at which its slowness turns.
    fn rate(&self, x: V3, k: V3) -> (V3, V3) {
        let air = self.at(x);
        let [a, u, v] = air.v;
        let size = dot(k, k).sqrt();
        let go = [a * k[0] / size + u, a * k[1] / size + v, a * k[2] / size];
        let bend = |q: usize| -(size * air.d[0][q] + k[0] * air.d[1][q] + k[1] * air.d[2][q]);
        (go, [bend(0), bend(1), bend(2)])
    }

    fn step(&self, x: V3, k: V3, h: f64) -> (V3, V3) {
        let add = |a: V3, b: V3, h: f64| [a[0] + h * b[0], a[1] + h * b[1], a[2] + h * b[2]];
        let (x1, k1) = self.rate(x, k);
        let (x2, k2) = self.rate(add(x, x1, 0.5 * h), add(k, k1, 0.5 * h));
        let (x3, k3) = self.rate(add(x, x2, 0.5 * h), add(k, k2, 0.5 * h));
        let (x4, k4) = self.rate(add(x, x3, h), add(k, k3, h));
        let mean = |a: V3, b: V3, c: V3, d: V3| {
            [0, 1, 2].map(|i| (a[i] + 2.0 * b[i] + 2.0 * c[i] + d[i]) / 6.0)
        };
        (add(x, mean(x1, x2, x3, x4), h), add(k, mean(k1, k2, k3, k4), h))
    }
}

/// Which way the sound left the aircraft. The FAA calls these direct and
/// indirect secondary booms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The ordinary boom, straight down. `landings` leaves it out.
    Primary,
    /// Up from the aircraft, then bent down.
    Direct,
    /// Down first, back up from the ground or from the air above it, then
    /// bent down.
    Indirect,
}

#[derive(Clone, Copy, Debug)]
pub struct Landing {
    pub kind: Kind,
    /// Azimuth around the aircraft, degrees, 0 straight down, positive right.
    pub phi: f64,
    pub east: f64,
    pub north: f64,
    /// Seconds after the sound left the aircraft.
    pub time: f64,
    /// Angle above the ground, degrees.
    pub angle: f64,
    /// Highest point of the path, m.
    pub peak: f64,
    /// Pressure jump, Pa, averaged over `STRIP`, with reflection.
    pub pressure: f64,
    /// Time from the first jump to the last, s.
    pub duration: f64,
    /// Pressure squared times width covered per radian of `phi`.
    energy: f64,
    side: f64,
}

#[derive(Clone, Copy)]
struct Ray {
    x: V3,
    k: V3,
    live: bool,
    /// Bounced off the ground or turned up above it.
    returned: bool,
    peak: f64,
}

/// Every secondary boom from a steady, level flight at height `z` over the
/// middle of the block.
pub fn landings(block: &Block, z: f64, heading: f64, mach: f64, craft: Aircraft) -> Vec<Landing> {
    let mut all = landings_with(block, z, heading, mach, craft, FAN, STEP);
    all.retain(|l| l.kind != Kind::Primary);
    all
}

pub fn landings_with(
    block: &Block, z: f64, heading: f64, mach: f64, craft: Aircraft, fan: f64, dt: f64,
) -> Vec<Landing> {
    let mut out = Vec::new();
    if mach.is_nan() || mach <= 1.0 {
        return out;
    }
    let start = [0.0, 0.0, z];
    let [a0, u0, v0] = block.at(start).v;
    let rho0 = block.density(z);
    let p0 = rho0 * a0 * a0 / GAMMA;
    let beta = (mach * mach - 1.0).sqrt();
    let h = unit(heading);
    let fly = [mach * a0 * h.0 + u0, mach * a0 * h.1 + v0, 0.0];
    let speed = fly[0].hypot(fly[1]);
    // Unit vectors around the flight path at azimuth `phi`, and the wave normal.
    let around = |phi: f64| {
        let (s, c) = phi.to_radians().sin_cos();
        [s * h.1, -s * h.0, -c]
    };
    let normal = |phi: f64| {
        let e = around(phi);
        [h.0 / mach + beta / mach * e[0], h.1 / mach + beta / mach * e[1], beta / mach * e[2]]
    };
    let count = (360.0 / fan).round() as usize;
    let phi = |i: usize| -180.0 + (i as f64 + 0.5) * fan;
    let mut rays: Vec<Ray> = (0..count)
        .map(|i| {
            let n = normal(phi(i));
            let k0 = 1.0 / (a0 + u0 * n[0] + v0 * n[1]);
            Ray { x: start, k: n.map(|c| c * k0), live: true, returned: phi(i).abs() > 90.0, peak: z }
        })
        .collect();
    let first = rays.clone();
    // Pressure per unit F-function: b^2 = share * rho a^2 (a |k|) / tube.
    let share: Vec<f64> = (0..count)
        .map(|i| {
            let k = dot(first[i].k, first[i].k).sqrt();
            let n = normal(phi(i));
            let go = [a0 * n[0] + u0, a0 * n[1] + v0, a0 * n[2]];
            // Tube per metre of distance from the flight path, close in.
            let e = around(phi(i) + 90.0);
            let tube = dot(fly, cross(e, go)).abs();
            (GAMMA * p0 * mach * mach).powi(2) / (2.0 * beta) * tube / (rho0 * a0 * a0 * a0 * k)
        })
        .collect();
    let mut age = vec![0.0; count];
    let mut tube = vec![0.0; count];
    let steps = (LONGEST / dt) as usize;
    for step in 0..steps {
        if !rays.iter().any(|r| r.live) {
            break;
        }
        let before = rays.clone();
        for r in rays.iter_mut().filter(|r| r.live) {
            let (x, k) = block.step(r.x, r.k, dt);
            if r.k[2] < 0.0 && k[2] >= 0.0 {
                r.returned = true;
            }
            (r.x, r.k) = (x, k);
            r.peak = r.peak.max(x[2]);
            r.live = block.inside(x);
        }
        // Area of each tube, from the ray next to it.
        for i in 0..count {
            if !rays[i].live {
                continue;
            }
            let next = (i + 1) % count;
            let (r, o) = (&rays[i], &rays[next]);
            if o.live && o.returned == r.returned {
                let gap = [0, 1, 2].map(|q| (o.x[q] - r.x[q]) / fan.to_radians());
                let (go, _) = block.rate(r.x, r.k);
                let now = dot(fly, cross(gap, go));
                // A tube that turns inside out during the step still has a
                // finite average.
                let was: f64 = tube[i];
                let mean = if step == 0 {
                    0.25 * now.abs() // makes the integral of 1/sqrt exact from zero
                } else if was * now > 0.0 {
                    (0.5 * (was.abs().sqrt() + now.abs().sqrt())).powi(2)
                } else {
                    0.25 * was.abs().max(now.abs())
                };
                tube[i] = now;
                let mid = 0.5 * (before[i].x[2] + r.x[2]);
                let a = block.at([r.x[0], r.x[1], mid]).v[0];
                let size = dot(r.k, r.k).sqrt();
                let stiff = block.density(mid) * a * a;
                let b = (share[i] * stiff * a * size / mean.max(1.0)).sqrt();
                let k0 = dot(first[i].k, first[i].k).sqrt();
                age[i] += 0.5 * (GAMMA + 1.0) * mach / k0 * b * a * size / stiff * dt;
            }
        }
        for i in 0..count {
            let r = rays[i];
            if !r.live {
                continue;
            }
            let ground = block.ground(r.x[0], r.x[1]);
            if r.x[2] > ground || r.k[2] >= 0.0 {
                continue;
            }
            let b = before[i];
            let f = ((b.x[2] - ground) / (b.x[2] - r.x[2])).clamp(0.0, 1.0);
            let hit = [0, 1].map(|q| b.x[q] + f * (r.x[q] - b.x[q]));
            let primary = !r.returned;
            if primary {
                rays[i].returned = true;
                rays[i].k[2] = -r.k[2];
                rays[i].x[2] = 2.0 * ground - r.x[2];
            } else {
                rays[i].live = false;
            }
            let size = dot(r.k, r.k).sqrt();
            let angle = (-r.k[2] / size).asin().to_degrees();
            if angle < GRAZING_DEG {
                continue;
            }
            let up = phi(i).abs() > 90.0;
            // Lift works against the volume above the wing, so sound leaving
            // upward gets the strength of the volume alone.
            let around = if up { 90.0 } else { phi(i) };
            let Some(ks) = craft.shape_factor(mach, p0, around) else { continue };
            let front = ks * craft.length.powf(0.75) * (GAMMA + 1.0).sqrt() / (2f64.powf(0.25) * GAMMA);
            let front = front * front;
            let a = block.at([hit[0], hit[1], ground]).v[0];
            let stiff = block.density(ground) * a * a;
            let sink = a * -r.k[2] / size;
            let k0 = dot(first[i].k, first[i].k).sqrt();
            out.push(Landing {
                kind: if primary { Kind::Primary } else if up { Kind::Direct } else { Kind::Indirect },
                phi: phi(i),
                east: hit[0],
                north: hit[1],
                time: (step as f64 + f) * dt,
                angle,
                peak: r.peak,
                pressure: 0.0,
                duration: 2.0 * (2.0 * front * age[i]).sqrt() * k0 / mach,
                energy: REFLECTION.powi(2) * share[i] * stiff * a * size / (speed * sink) * 2.0 * front / age[i],
                side: (hit[0] * fly[1] - hit[1] * fly[0]) / speed,
            });
        }
    }
    let strip = |l: &Landing| {
        let near = out.iter().filter(|o| o.kind == l.kind && (o.side - l.side).abs() < 0.5 * STRIP);
        (near.map(|o| o.energy).sum::<f64>() * fan.to_radians() / STRIP).sqrt()
    };
    let strength: Vec<f64> = out.iter().map(strip).collect();
    for (l, p) in out.iter_mut().zip(strength) {
        l.pressure = p;
    }
    out
}
