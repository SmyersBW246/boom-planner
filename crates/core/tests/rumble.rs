//! Rumble under a turned-back boom against NASA's flight tests with an F-18B
//! (Cliatt and others, "Mach Cutoff Analysis", NTRS 20160007348, table 3).

use boom_core::atmosphere::standard_profile;
use boom_core::boom::{Aircraft, Path, Rumble};
use boom_core::sound_speed;

const HORNET: Aircraft = Aircraft { length: 17.1, weight: 150_000.0 };
const CONCORDE: Aircraft = Aircraft { length: 61.66, weight: 1.45e6 };
const GROUND: f64 = 700.0;

/// How far the turn was above the safe altitude, in buffers, and the pressure
/// in psf, for every pass with the turn above the ground. The safe altitude
/// is itself one buffer up, so the turn was one more buffer above the ground.
const FAINT: [(f64, f64); 25] = [
    (-0.2, 0.11), (-0.3, 0.06), (-0.8, 0.33), (-0.2, 0.03), (-0.3, 0.03), (-0.5, 0.08),
    (0.5, 0.07), (1.8, 0.07), (1.9, 0.10), (0.2, 0.05), (1.0, 0.08), (0.9, 0.03), (0.2, 0.09),
    (0.3, 0.09), (0.4, 0.07), (0.4, 0.03), (6.8, 0.01), (1.4, 0.02), (1.4, 0.01), (1.9, 0.01),
    (2.0, 0.01), (2.1, 0.02), (0.4, 0.07), (2.2, 0.03), (1.3, 0.05),
];

/// Calm standard air, where the buffer is 900 m deep.
fn rumble(craft: Aircraft, cruise: f64, ratio: f64) -> Rumble {
    let p = standard_profile(GROUND, 100.0, |_| (0.0, 0.0));
    let mach = sound_speed(p.at(GROUND + 900.0 * ratio).t) / sound_speed(p.at(cruise).t);
    Path::new(&p, GROUND, cruise).rumble(90.0, mach, craft).unwrap()
}

#[test]
fn against_nasa_flights() {
    let psf = |r: f64| rumble(HORNET, 12_000.0, r).pressure / 47.88;
    for (over, measured) in FAINT {
        let r = 1.0 + over;
        println!("{r} measured {measured} worked out {:.3}", psf(r));
        // With a buffer of room or more it is always too low.
        if r > 1.0 {
            assert!(psf(r) < measured);
        } else {
            assert!((0.2..2.5).contains(&(psf(r) / measured)), "{r}");
        }
    }
}

#[test]
fn a_longer_boom_leaks_further() {
    let (small, big) = (rumble(HORNET, 12_000.0, 1.0), rumble(CONCORDE, 12_000.0, 1.0));
    assert!(big.duration > 2.0 * small.duration);
    assert!(big.pressure > 5.0 * small.pressure);
    let mut last = f64::INFINITY;
    for i in 1..=12 {
        let b = rumble(CONCORDE, 12_000.0, 0.25 * i as f64);
        assert!(b.pressure < last);
        assert!((b.clear - 225.0 * i as f64).abs() < 30.0);
        last = b.pressure;
    }
}
