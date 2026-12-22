//! Mach cutoff physics. No I/O, no dependencies, SI units throughout.
//!
//! Sign conventions: wind is stored as the components the air moves TOWARD
//! (`east`, `north`, m/s). `headwind` is positive when the air moves against
//! the aircraft, which matches `u_n` in NASA's FaINT paper, Eqs. 2 to 4.

pub mod atmosphere;
pub mod boom;
pub mod cutoff;
pub mod rays;
pub mod route;
pub mod secondary;

pub use atmosphere::{Level, Profile, ProfileError};
pub use cutoff::{Buffer, Column, Limit};

/// Ratio of specific heats for air.
pub const GAMMA: f64 = 1.4;
/// Specific gas constant for dry air, J/(kg K).
pub const R_AIR: f64 = 287.05;
/// Standard gravity, m/s^2. Heights are geopotential, so g is constant.
pub const G0: f64 = 9.80665;
pub const FT: f64 = 0.3048;
pub const KT: f64 = 1852.0 / 3600.0;

/// Speed of sound, a = sqrt(gamma R T).
pub fn sound_speed(t_kelvin: f64) -> f64 {
    (GAMMA * R_AIR * t_kelvin).sqrt()
}
