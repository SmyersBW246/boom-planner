use crate::{G0, R_AIR};
use std::fmt;

/// One level of a sounding or forecast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// Geopotential height above sea level, m.
    pub z: f64,
    /// Pressure, Pa.
    pub p: f64,
    /// Temperature, K.
    pub t: f64,
    /// Wind component toward the east, m/s.
    pub east: f64,
    /// Wind component toward the north, m/s.
    pub north: f64,
}

/// Wind reported as speed and the direction it blows FROM, in degrees.
pub fn wind_components(speed: f64, from_deg: f64) -> (f64, f64) {
    let r = from_deg.to_radians();
    (-speed * r.sin(), -speed * r.cos())
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProfileError {
    TooFewLevels,
    BadValue { z: f64 },
    /// The profile ends below the requested altitude.
    TopTooLow { top: f64, needed: f64 },
    /// The ground is at or above the aircraft.
    GroundAboveAircraft,
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewLevels => write!(f, "fewer than two usable levels"),
            Self::BadValue { z } => write!(f, "impossible value near {z:.0} m"),
            Self::TopTooLow { top, needed } => {
                write!(f, "data stops at {top:.0} m, below the {needed:.0} m needed")
            }
            Self::GroundAboveAircraft => write!(f, "ground is at or above the aircraft"),
        }
    }
}

/// A vertical profile, strictly increasing in height.
#[derive(Clone, Debug)]
pub struct Profile {
    levels: Vec<Level>,
}

impl Profile {
    /// Sorts by height, drops repeated heights and rejects impossible values.
    pub fn new(mut levels: Vec<Level>) -> Result<Self, ProfileError> {
        for l in &levels {
            let ok = l.z.is_finite()
                && l.p.is_finite()
                && l.p > 0.0
                && (150.0..340.0).contains(&l.t)
                // The winter jet near 50 km can pass 150 m/s.
                && l.east.hypot(l.north) < if l.z < 25_000.0 { 150.0 } else { 300.0 };
            if !ok {
                return Err(ProfileError::BadValue { z: l.z });
            }
        }
        levels.sort_by(|a, b| a.z.total_cmp(&b.z));
        levels.dedup_by(|b, a| b.z - a.z < 0.5);
        if levels.len() < 2 {
            return Err(ProfileError::TooFewLevels);
        }
        Ok(Self { levels })
    }

    pub fn levels(&self) -> &[Level] {
        &self.levels
    }
    pub fn base(&self) -> f64 {
        self.levels[0].z
    }
    pub fn top(&self) -> f64 {
        self.levels[self.levels.len() - 1].z
    }

    /// Temperature and wind components are linear in height, pressure is
    /// linear in log. Values are held constant outside the profile; callers
    /// check `top` before relying on them.
    pub fn at(&self, z: f64) -> Level {
        let ls = &self.levels;
        if z <= ls[0].z {
            return Level { z, ..ls[0] };
        }
        let i = ls.partition_point(|l| l.z <= z);
        if i == ls.len() {
            return Level { z, ..ls[i - 1] };
        }
        let (a, b) = (ls[i - 1], ls[i]);
        let f = (z - a.z) / (b.z - a.z);
        let mix = |x: f64, y: f64| x + f * (y - x);
        Level {
            z,
            p: mix(a.p.ln(), b.p.ln()).exp(),
            t: mix(a.t, b.t),
            east: mix(a.east, b.east),
            north: mix(a.north, b.north),
        }
    }

    /// Geopotential height at which this profile reaches pressure `p`.
    pub fn height_of_pressure(&self, p: f64) -> Result<f64, ProfileError> {
        let ls = &self.levels;
        for w in ls.windows(2) {
            if w[0].p >= p && p >= w[1].p && w[0].p > w[1].p {
                let f = (w[0].p / p).ln() / (w[0].p / w[1].p).ln();
                return Ok(w[0].z + f * (w[1].z - w[0].z));
            }
        }
        if p > ls[0].p {
            return Err(ProfileError::GroundAboveAircraft);
        }
        Err(ProfileError::TopTooLow { top: self.top(), needed: standard_height(p) })
    }

    /// Height of an aircraft flying a given pressure altitude, the altitude
    /// pilots fly at cruise.
    pub fn cruise_height(&self, pressure_altitude: f64) -> Result<f64, ProfileError> {
        self.height_of_pressure(standard(pressure_altitude).p)
    }
}

const T0: f64 = 288.15;
const P0: f64 = 101_325.0;
const LAPSE: f64 = 0.0065;
const Z11: f64 = 11_000.0;
const T11: f64 = 216.65;

/// US Standard Atmosphere 1976 to 32 km geopotential, calm.
pub fn standard(z: f64) -> Level {
    let k = G0 / R_AIR;
    let p11 = P0 * (T11 / T0).powf(k / LAPSE);
    let (t, p) = if z <= Z11 {
        let t = T0 - LAPSE * z;
        (t, P0 * (t / T0).powf(k / LAPSE))
    } else if z <= 20_000.0 {
        (T11, p11 * (-k * (z - Z11) / T11).exp())
    } else {
        let p20 = p11 * (-k * 9_000.0 / T11).exp();
        let t = T11 + 0.001 * (z - 20_000.0);
        (t, p20 * (t / T11).powf(-k / 0.001))
    };
    Level { z, p, t, east: 0.0, north: 0.0 }
}

/// Inverse of `standard` for pressure.
pub fn standard_height(p: f64) -> f64 {
    let (mut lo, mut hi) = (-1_000.0, 32_000.0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if standard(mid).p > p { lo = mid } else { hi = mid }
    }
    0.5 * (lo + hi)
}

/// Standard atmosphere sampled from `ground` to 20 km, with a wind function
/// returning (east, north) at each height.
pub fn standard_profile(ground: f64, step: f64, wind: impl Fn(f64) -> (f64, f64)) -> Profile {
    let mut zs = vec![ground, Z11, 20_000.0];
    let mut z = ground + step;
    while z < 20_000.0 {
        zs.push(z);
        z += step;
    }
    let levels = zs
        .into_iter()
        .map(|z| {
            let (east, north) = wind(z);
            Level { east, north, ..standard(z) }
        })
        .collect();
    Profile::new(levels).expect("standard atmosphere is valid")
}
