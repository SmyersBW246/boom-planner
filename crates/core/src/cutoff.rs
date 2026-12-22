use crate::{sound_speed, Level, Profile, ProfileError};

/// Unit vector (east, north) for a heading in degrees true.
pub fn unit(heading_deg: f64) -> (f64, f64) {
    let r = heading_deg.to_radians();
    (r.sin(), r.cos())
}

/// Headwind along a heading, positive when the air opposes the aircraft.
pub fn headwind(l: &Level, heading_deg: f64) -> f64 {
    let (e, n) = unit(heading_deg);
    -(l.east * e + l.north * n)
}

/// How far the caustic must stay above the height where V_P peaks.
#[derive(Clone, Copy, Debug)]
pub enum Buffer {
    /// A fixed depth in metres.
    Fixed(f64),
    /// Haglund and Kane's buffer for a signal of length L metres, using the
    /// effective R over the buffer depth (NASA CR-2417).
    Signal(f64),
}

/// The air between the ground and the aircraft on a fine height grid.
pub struct Column {
    pub ground: f64,
    pub cruise: f64,
    z: Vec<f64>,
    a: Vec<f64>,
    east: Vec<f64>,
    north: Vec<f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub heading: f64,
    /// Theoretical cutoff Mach: the ray straight ahead just grazes the ground
    /// or the fastest layer above it.
    pub mach_cutoff: f64,
    /// Limit with the safety buffer kept in every direction the shock spreads.
    /// Never above `mach_offtrack`. None when no height below the aircraft
    /// gives enough room straight ahead.
    pub mach_buffered: Option<f64>,
    /// Lowest cutoff over every off-track direction. Never above `mach_cutoff`.
    pub mach_offtrack: f64,
    /// Height above sea level where V_P peaks, m.
    pub z_peak: f64,
    /// Lowest allowed caustic height above sea level, m.
    pub z_safe: Option<f64>,
    /// Largest V_P below the aircraft, m/s.
    pub vp_peak: f64,
    /// Sound speed and headwind at the aircraft, m/s.
    pub a0: f64,
    pub headwind0: f64,
}

impl Column {
    pub const STEP: f64 = 25.0;

    pub fn new(p: &Profile, ground: f64, cruise: f64) -> Result<Self, ProfileError> {
        Self::with_step(p, ground, cruise, Self::STEP)
    }

    pub fn with_step(p: &Profile, ground: f64, cruise: f64, step: f64) -> Result<Self, ProfileError> {
        if p.top() < cruise {
            return Err(ProfileError::TopTooLow { top: p.top(), needed: cruise });
        }
        if ground >= cruise {
            return Err(ProfileError::GroundAboveAircraft);
        }
        // Regular grid plus every data level, so no reported extreme is missed.
        let n = ((cruise - ground) / step).ceil() as usize;
        let mut z: Vec<f64> =
            (0..=n).map(|i| ground + (cruise - ground) * i as f64 / n as f64).collect();
        z.extend(p.levels().iter().map(|l| l.z).filter(|&h| h > ground && h < cruise));
        z.sort_by(f64::total_cmp);
        z.dedup_by(|b, a| *b - *a < 1e-6);
        let ls: Vec<Level> = z.iter().map(|&h| p.at(h)).collect();
        Ok(Self {
            ground,
            cruise,
            a: ls.iter().map(|l| sound_speed(l.t)).collect(),
            east: ls.iter().map(|l| l.east).collect(),
            north: ls.iter().map(|l| l.north).collect(),
            z,
        })
    }

    pub fn heights(&self) -> &[f64] {
        &self.z
    }

    /// Propagation speed over the ground, V_P = a - u_n, at grid index i.
    fn vp_dir(&self, i: usize, (e, n): (f64, f64)) -> f64 {
        self.a[i] + self.east[i] * e + self.north[i] * n
    }

    pub fn vp(&self, heading: f64) -> Vec<f64> {
        let h = unit(heading);
        (0..self.z.len()).map(|i| self.vp_dir(i, h)).collect()
    }

    /// Fastest V_P met by sound travelling toward `n`, and where.
    fn peak_toward(&self, n: (f64, f64)) -> (f64, usize) {
        let (mut best, mut at) = (f64::MIN, 0);
        for i in 0..self.z.len() {
            let v = self.vp_dir(i, n);
            if v > best {
                (best, at) = (v, i);
            }
        }
        (best, at)
    }

    /// Limit in steady level flight.
    pub fn limit(&self, heading: f64, buffer: Buffer) -> Limit {
        self.limit_on_path(heading, 0.0, buffer)
    }

    /// Limit at this height on a straight path `climb` degrees above level,
    /// measured through the air. Negative going down. The margin was derived
    /// for level flight, and speeding up or turning is not covered. Straight
    /// ahead in still air this is equation 2 of NASA TN D-235 (1960).
    ///
    /// Sound leaving toward `off` degrees from the heading and `e` below level
    /// is on the Mach cone when
    ///   cos(e) cos(off) cos(climb) - sin(e) sin(climb) = 1/M.
    /// In layered air it moves over the ground at a/cos(e) plus the wind that
    /// way, and lands if that beats V_P at every height below. So each `off`
    /// has a steepest safe `e`, and M must keep the whole cone above it.
    pub fn limit_on_path(&self, heading: f64, climb: f64, buffer: Buffer) -> Limit {
        let top = self.z.len() - 1;
        let h = unit(heading);
        let a0 = self.a[top];
        let headwind0 = -(self.east[top] * h.0 + self.north[top] * h.1);
        let (sg, cg) = climb.to_radians().sin_cos();
        // Mach number at which sound toward `off` first moves over the ground at `v`.
        let mach = |v: f64, n: (f64, f64), off: f64| {
            let k = ((v - self.east[top] * n.0 - self.north[top] * n.1) / a0).max(1.0);
            let across = off.to_radians().cos() * cg;
            // Going down, the cone is at its steepest useful angle or beyond it.
            let e = (1.0 / k).acos().max((-sg).atan2(across));
            let f = e.cos() * across - e.sin() * sg;
            if f > 0.0 { 1.0 / f } else { f64::INFINITY }
        };
        let (vp_peak, peak) = self.peak_toward(h);
        let mach_cutoff = mach(vp_peak, h, 0.0);
        let mut mach_offtrack = mach_cutoff;
        let safe = self.safe_speed(h, peak, buffer);
        let mut mach_safe = safe.map(|(v, _)| {
            // Below Mach 1 in level flight this says how far off a quiet speed is.
            if climb == 0.0 { (v + headwind0) / a0 } else { mach(v, h, 0.0) }
        });
        for k in 1..=60 {
            let off = k as f64 * 0.5;
            for s in [off, -off] {
                let n = unit(heading + s);
                let (v, peak) = self.peak_toward(n);
                mach_offtrack = mach_offtrack.min(mach(v, n, s));
                if let Some(m) = mach_safe.as_mut() {
                    // With no safe height this way, only sound leaving level is allowed.
                    let v = self.safe_speed(n, peak, buffer).map_or(f64::MIN, |(v, _)| v);
                    *m = m.min(mach(v, n, s));
                }
            }
        }
        Limit {
            heading,
            mach_cutoff,
            mach_buffered: mach_safe.map(|m| m.min(mach_offtrack)),
            mach_offtrack,
            z_peak: self.z[peak],
            z_safe: safe.map(|(_, z)| z),
            vp_peak,
            a0,
            headwind0,
        }
    }

    /// Largest ground speed that keeps the caustic at or above the buffer,
    /// and the height of that caustic.
    ///
    /// CR-2417 gives dZ = R^(1/3) L^(2/3) with R = -a / (dV_P/dz) and uses an
    /// average R over the buffer. Writing the average slope as dV/dZ turns
    /// that into dV * dZ^2 = a L^2, which needs no iteration: walk up from the
    /// peak until it holds. Using the lowest V_P met on the way keeps the
    /// answer conservative when the profile wiggles.
    fn safe_speed(&self, h: (f64, f64), peak: usize, buffer: Buffer) -> Option<(f64, f64)> {
        let v0 = self.vp_dir(peak, h);
        let mut low = v0;
        for i in peak..self.z.len() {
            let v = self.vp_dir(i, h);
            let dz = self.z[i] - self.z[peak];
            let done = match buffer {
                Buffer::Fixed(d) => dz >= d,
                Buffer::Signal(l) => (v0 - low.min(v)) * dz * dz >= self.a[peak] * l * l,
            };
            if done {
                if i == peak {
                    return Some((v0, self.z[peak]));
                }
                // Interpolate inside the last step.
                let vb = self.vp_dir(i - 1, h);
                let db = self.z[i - 1] - self.z[peak];
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..40 {
                    let f = 0.5 * (lo + hi);
                    let (d, vf) = (db + f * (dz - db), low.min(vb + f * (v - vb)));
                    let ok = match buffer {
                        Buffer::Fixed(x) => d >= x,
                        Buffer::Signal(l) => (v0 - vf) * d * d >= self.a[peak] * l * l,
                    };
                    if ok { hi = f } else { lo = f }
                }
                return Some((low.min(vb + hi * (v - vb)), self.z[peak] + db + hi * (dz - db)));
            }
            low = low.min(v);
        }
        None
    }
}
