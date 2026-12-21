//! Ray straight ahead and down from a steadily flying aircraft.
//!
//! In layered air the trace speed of the shock along the track equals the
//! aircraft's ground speed V_G at every height (Snell's law in moving air):
//! a / cos(theta) + w = V_G, with w the tailwind. The ray turns level where
//! cos(theta) = 1, that is V_P = V_G.

use crate::cutoff::unit;
use crate::{sound_speed, Profile};

pub struct Ray {
    /// (distance along track from the emission point, height above sea level,
    /// seconds since emission), m, m, s.
    pub points: Vec<(f64, f64, f64)>,
    pub reaches_ground: bool,
    /// Height of the turning point, if it turns.
    pub caustic: Option<f64>,
    pub ground_speed: f64,
}

pub fn trace(p: &Profile, ground: f64, cruise: f64, heading: f64, mach: f64) -> Ray {
    const DZ: f64 = 5.0;
    let h = unit(heading);
    let state = |z: f64| {
        let l = p.at(z);
        (sound_speed(l.t), l.east * h.0 + l.north * h.1)
    };
    let (a0, w0) = state(cruise);
    let vg = mach * a0 + w0;
    let (mut x, mut t, mut z) = (0.0, 0.0, cruise);
    let mut points = vec![(x, z, t)];
    let mut caustic = None;
    while z > ground {
        let dz = DZ.min(z - ground);
        let (a, w) = state(z - 0.5 * dz);
        let c = a / (vg - w);
        if !(0.0..1.0).contains(&c) {
            caustic = Some(z);
            break;
        }
        // Exact for sin(theta) varying as sqrt(height) near the turn would
        // need a finer step; 5 m keeps the error below plotting accuracy.
        let s = (1.0 - c * c).sqrt();
        x += dz * (a * c + w) / (a * s);
        t += dz / (a * s);
        z -= dz;
        points.push((x, z, t));
    }
    Ray { points, reaches_ground: caustic.is_none(), caustic, ground_speed: vg }
}
