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

/// Where a ray turns back up, and the wave it carries there.
struct Turn {
    /// First node below the turn.
    node: usize,
    /// Horizontal slowness, s/m.
    s: (f64, f64),
    /// Pressure times the square root of the vertical slowness, which stays
    /// finite at the turn. Not doubled by the ground.
    strength: f64,
    duration: f64,
}

/// What reaches the ground under a boom that turned back up.
#[derive(Clone, Copy, Debug)]
pub struct Rumble {
    /// Highest pressure at the ground, Pa, with reflection.
    pub pressure: f64,
    /// Height of the turn above the ground, m.
    pub clear: f64,
    /// Length of the boom that turned, s.
    pub duration: f64,
}

/// Airy function Ai for x >= 0.
fn airy(x: f64) -> f64 {
    if x > 5.0 {
        let z = 2.0 / 3.0 * x.powf(1.5);
        let tail = 1.0 - 5.0 / (72.0 * z) + 385.0 / (10_368.0 * z * z);
        return (-z).exp() / (2.0 * std::f64::consts::PI.sqrt() * x.powf(0.25)) * tail;
    }
    let (mut f, mut g) = (1.0, x);
    let (mut df, mut dg) = (1.0, x);
    let c = x * x * x;
    for n in 1..40 {
        let m = 3.0 * n as f64;
        df *= c / (m * (m - 1.0));
        dg *= c / (m * (m + 1.0));
        f += df;
        g += dg;
    }
    0.355_028_053_887_817_2 * f - 0.258_819_403_792_806_8 * g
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
        self.follow(heading, mach, phi, source).unwrap_or(Ground::Misses)
    }

    /// The strongest rumble at any angle to the side, with the least room any
    /// of them has. None when the boom lands under the aircraft or beside it.
    pub fn rumble(&self, heading: f64, mach: f64, craft: Aircraft) -> Option<Rumble> {
        let mut top = self.rumble_at(heading, mach, 0.0, craft)?;
        for i in (-12..=12).filter(|&i| i != 0) {
            let phi = 5.0 * i as f64;
            let source = craft.shape_factor(mach, self.p0, phi)? * craft.length.powf(0.75);
            if self.follow(heading, mach, phi, source).is_ok() {
                return None;
            }
            if let Some(r) = self.rumble_at(heading, mach, phi, craft) {
                let clear = top.clear.min(r.clear);
                if r.pressure > top.pressure {
                    top = r;
                }
                top.clear = clear;
            }
        }
        Some(top)
    }

    /// The part of the sound leaving at azimuth `phi` that leaks below the
    /// height where its ray turns. None when it lands or cannot be followed.
    ///
    /// Below the turn each frequency w fades as an Airy function of
    /// (1.5 w S)^(2/3), where S adds up how far the air is from carrying the
    /// wave, so only the deepest part of an N-wave gets through. Linear
    /// theory: Haglund and Kane (NASA CR-2417) found it too low far below
    /// the turn.
    pub fn rumble_at(&self, heading: f64, mach: f64, phi: f64, craft: Aircraft) -> Option<Rumble> {
        let source = craft.shape_factor(mach, self.p0, phi)? * craft.length.powf(0.75);
        let turn = self.follow(heading, mach, phi, source).err()??;
        let short = |n: &Node| {
            let k = (1.0 - dot(n.w, turn.s)) / n.a;
            (dot(turn.s, turn.s) - k * k).max(0.0).sqrt()
        };
        let (mut fade, mut thick) = (0.0, 0.0);
        for pair in self.nodes[turn.node - 1..].windows(2) {
            let (a, b) = (short(&pair[0]), short(&pair[1]));
            let dz = pair[0].z - pair[1].z;
            fade += 0.5 * (a + b) * dz;
            thick += if a.max(b) > 0.0 { dz } else { 0.0 };
        }
        if fade <= 0.0 {
            return None;
        }
        let (edge, last) = (&self.nodes[turn.node], &self.nodes[self.nodes.len() - 1]);
        // Slope of an even layer with the same thickness and the same fade.
        let slope = (1.5 * fade).powi(2) / thick.powi(3);
        let pi = std::f64::consts::PI;
        let scale = REFLECTION * 2.0 * pi.sqrt() * turn.strength * slope.powf(-1.0 / 6.0)
            * (last.rho / edge.rho).sqrt();
        // Add up the frequencies of an N-wave, a quarter turn of phase at
        // the turn split between the two ways through it.
        const PARTS: usize = 400;
        let half = 0.5 * turn.duration;
        let highest = (200.0 / half).min(12.0 / fade);
        let dw = highest / PARTS as f64;
        let parts: Vec<(f64, f64)> = (0..PARTS)
            .map(|i| {
                let w = (i as f64 + 0.5) * dw;
                let x = w * half;
                let wave = 2.0 / half * (x.sin() / (w * w) - half * x.cos() / w);
                (w, wave * w.powf(1.0 / 6.0) * airy((1.5 * w * fade).powf(2.0 / 3.0)) * dw / pi)
            })
            .collect();
        let long = half + 3.0 * fade;
        let peak = (-100..=100)
            .map(|i| {
                let t = long * i as f64 / 100.0;
                parts.iter().map(|&(w, p)| -p * (w * t + 0.25 * pi).sin()).sum::<f64>().abs()
            })
            .fold(0.0, f64::max);
        Some(Rumble { pressure: scale * peak, clear: edge.z - last.z, duration: turn.duration })
    }

    /// The ray to the ground, or where it turned back.
    fn follow(&self, heading: f64, mach: f64, phi: f64, source: f64) -> Result<Ground, Option<Turn>> {
        let top = &self.nodes[0];
        let h = unit(heading);
        let right = (h.1, -h.0);
        let (sin, cos) = phi.to_radians().sin_cos();
        let beta = (mach * mach - 1.0).sqrt();
        if beta.is_nan() || beta <= 0.0 || cos <= 0.0 {
            return Err(None);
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
        // Area under the front half of the F-function, from K_S.
        let front = (source * (GAMMA + 1.0).sqrt() / (2f64.powf(0.25) * GAMMA)).powi(2);
        let length = |age: f64| 2.0 * (2.0 * front * age).sqrt() * k0 / mach;
        for (i, pair) in self.nodes.windows(2).enumerate() {
            let (up, down) = (&pair[0], &pair[1]);
            let r2 = root(down.a, down.w);
            if r2 <= 0.0 {
                if age <= 0.0 {
                    return Err(None);
                }
                let strength = b1 * r1.sqrt() / (top.z - up.z).sqrt() * (2.0 * front / age).sqrt();
                return Err(Some(Turn { node: i + 1, s, strength, duration: length(age) }));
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
                return Ok(Ground::Focus);
            }
            let (z1, z2) = (top.z - up.z, top.z - down.z);
            let b2 = strength(down, r2, tube / z2);
            // Pressure grows as the ray flattens, like r^(-1/2), which this
            // average follows exactly.
            let mean = (b1 * r1.sqrt() + b2 * r2.sqrt()) / (r1.sqrt() + r2.sqrt());
            let k = slow(a, w);
            age += 0.5 * (GAMMA + 1.0) * mach / k0 * mean * 2.0 * (z2.sqrt() - z1.sqrt()) * k * k
                / (0.5 * (up.rho + down.rho) * a * a)
                * 2.0 / (r1 + r2);
            (r1, b1) = (r2, b2);
        }
        let last = &self.nodes[self.nodes.len() - 1];
        Ok(Ground::Hits(Boom {
            pressure: REFLECTION * b1 / (top.z - last.z).sqrt() * (2.0 * front / age).sqrt(),
            duration: length(age),
            side,
            spread: tube,
            angle: (r1 / slow(last.a, last.w)).asin().to_degrees(),
        }))
    }

    /// Where the ray leaving at azimuth `phi` lands, in metres ahead along the
    /// ground track and to its right. None when it turns back up. Unlike `ray`
    /// this also answers where neighbouring rays cross.
    pub fn lands(&self, heading: f64, mach: f64, phi: f64) -> Option<(f64, f64)> {
        let top = &self.nodes[0];
        let h = unit(heading);
        let (sin, cos) = phi.to_radians().sin_cos();
        if mach <= 1.0 || cos <= 0.0 {
            return None;
        }
        let c = (mach * mach - 1.0).sqrt() / mach;
        let n = (h.0 / mach + c * sin * h.1, h.1 / mach - c * sin * h.0);
        let k0 = 1.0 / (top.a + dot(top.w, n));
        let s = (n.0 * k0, n.1 * k0);
        let v = (mach * top.a * h.0 + top.w.0, mach * top.a * h.1 + top.w.1);
        let speed = dot(v, v).sqrt();
        let slow = |a: f64, w: (f64, f64)| (1.0 - dot(w, s)) / a;
        let root = |a: f64, w: (f64, f64)| (slow(a, w).powi(2) - dot(s, s)).max(0.0).sqrt();
        let (mut x, mut r1) = ((0.0, 0.0), root(top.a, top.w));
        for pair in self.nodes.windows(2) {
            let (up, down) = (&pair[0], &pair[1]);
            let r2 = root(down.a, down.w);
            if r2 <= 0.0 {
                return None;
            }
            let a = 0.5 * (up.a + down.a);
            let w = (0.5 * (up.w.0 + down.w.0), 0.5 * (up.w.1 + down.w.1));
            let (k, one) = (slow(a, w) / a, 2.0 * (up.z - down.z) / (r1 + r2));
            x.0 += (s.0 + k * w.0) * one;
            x.1 += (s.1 + k * w.1) * one;
            r1 = r2;
        }
        Some((dot(x, v) / speed, (x.0 * v.1 - x.1 * v.0) / speed))
    }

    /// Farthest from the aircraft, m, that a boom of at least `floor` Pa lands.
    /// 0 when none does. A ray that only just grazes the ground can run on for
    /// a thousand kilometres, but it carries almost nothing by then, so the
    /// floor is what makes this distance mean something. Where neighbouring
    /// rays cross there is no pressure to compare, so those always count.
    pub fn reach(&self, heading: f64, mach: f64, craft: Aircraft, floor: f64) -> f64 {
        let size = craft.length.powf(0.75);
        let far = |phi: f64| {
            let (ahead, side) = self.lands(heading, mach, phi)?;
            let source = craft.shape_factor(mach, self.p0, phi)? * size;
            Some(match self.ray(heading, mach, phi, source) {
                Ground::Hits(b) if b.pressure < floor => 0.0,
                Ground::Misses => 0.0,
                _ => ahead.hypot(side),
            })
        };
        let mut most = 0.0_f64;
        let mut last: Option<(f64, Option<f64>)> = None;
        for i in -89..=89 {
            let phi = i as f64;
            let d = far(phi);
            most = most.max(d.unwrap_or(0.0));
            // The farthest landing is at the edge, between a ray that lands and one that does not.
            if let Some((before, was)) = last.filter(|l| l.1.is_some() != d.is_some()) {
                let (mut lands, mut misses) = if was.is_some() { (before, phi) } else { (phi, before) };
                for _ in 0..20 {
                    let mid = 0.5 * (lands + misses);
                    match far(mid) {
                        Some(x) => { most = most.max(x); lands = mid; }
                        None => misses = mid,
                    }
                }
            }
            last = Some((phi, d));
        }
        most
    }

    /// Where booms of at least `floor` Pa land: metres ahead and to the right of
    /// the aircraft's path over the ground, from the left edge to the right.
    /// `gap` is the spacing between rays, degrees; the edges are found more
    /// closely. Rays that cross count, as in `reach`.
    pub fn footprint(&self, heading: f64, mach: f64, craft: Aircraft, floor: f64, gap: f64) -> Vec<(f64, f64)> {
        let size = craft.length.powf(0.75);
        let at = |phi: f64| {
            let place = self.lands(heading, mach, phi)?;
            let source = craft.shape_factor(mach, self.p0, phi)? * size;
            match self.ray(heading, mach, phi, source) {
                Ground::Misses => None,
                Ground::Hits(b) if b.pressure < floor => None,
                _ => Some(place),
            }
        };
        let n = (89.0 / gap).ceil();
        let mut out = Vec::new();
        let mut last: Option<(f64, bool)> = None;
        for i in -(n as i32)..=n as i32 {
            let phi = 89.0 * i as f64 / n;
            let here = at(phi);
            if let Some((before, _)) = last.filter(|l| l.1 != here.is_some()) {
                let (mut lands, mut misses) = if here.is_some() { (phi, before) } else { (before, phi) };
                let mut edge = None;
                for _ in 0..10 {
                    let mid = 0.5 * (lands + misses);
                    match at(mid) { Some(p) => { edge = Some(p); lands = mid; } None => misses = mid }
                }
                out.extend(edge);
            }
            out.extend(here);
            last = Some((phi, here.is_some()));
        }
        out
    }

    /// Strongest boom on the ground and the strip it covers, for an aircraft
    /// shaped like Concorde. None when nothing lands. The strip ends where the
    /// boom drops below `floor` Pa, for the reason given at `reach`.
    pub fn carpet(&self, heading: f64, mach: f64, craft: Aircraft, floor: f64) -> Option<Carpet> {
        let at = |phi: f64| {
            let ks = craft.shape_factor(mach, self.p0, phi)?;
            match self.ray(heading, mach, phi, ks * craft.length.powf(0.75)) {
                Ground::Hits(b) => Some((phi, b)),
                _ => None,
            }
        };
        let hits: Vec<_> = (-89..=89).filter_map(|i| at(i as f64)).collect();
        let loud = |h: &(f64, Boom)| h.1.pressure >= floor;
        let edge = |(mut inside, mut b): (f64, Boom), step: f64| {
            let mut outside = inside + step;
            for _ in 0..12 {
                let mid = 0.5 * (inside + outside);
                match at(mid).filter(loud) {
                    Some(m) => (inside, b) = m,
                    None => outside = mid,
                }
            }
            b.side
        };
        hits.first()?;
        let (left, right) = match (hits.iter().find(|h| loud(h)), hits.iter().rfind(|h| loud(h))) {
            (Some(&l), Some(&r)) => (edge(l, -1.0), edge(r, 1.0)),
            _ => (0.0, 0.0),
        };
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
    /// Edges of the strip, m right of the ground track. Both 0 when no boom
    /// is as strong as the floor.
    pub left: f64,
    pub right: f64,
}

#[cfg(test)]
mod tests {
    use super::airy;

    /// Values from the NIST Digital Library of Mathematical Functions, 9.
    #[test]
    fn airy_matches_known_values() {
        for (x, known) in [(0.0, 0.355_028), (1.0, 0.135_292), (5.0, 1.083_44e-4)] {
            assert!((airy(x) / known - 1.0).abs() < 0.005, "{x} {}", airy(x));
        }
    }
}
