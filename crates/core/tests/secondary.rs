//! Secondary booms against the ray program the FAA used in 1979 (Rickley and
//! Pierce, FAA-AEE-80-22, figures A-6 and A-7) and against `boom`.

use boom_core::boom::{Aircraft, Ground, Path};
use boom_core::secondary::{landings, landings_with, Block, Kind, Landing};
use boom_core::{Level, Profile, GAMMA, R_AIR};

const CONCORDE: Aircraft = Aircraft { length: 61.66, weight: 1.45e6 };

/// Figure A-7: height, wind toward 277.93 degrees and sound speed.
const BOSTON: [(f64, f64, f64); 36] = [
    (0.0, 3.9, 342.2), (681.0, 4.3, 339.3), (1362.0, 4.6, 336.6), (2147.0, 4.5, 333.6),
    (2932.0, 4.0, 330.7), (4231.0, 2.1, 325.5), (5530.0, -0.2, 320.1), (6343.0, -1.6, 316.5),
    (7156.0, -2.9, 312.8), (8147.5, -4.4, 308.3), (9139.0, -6.0, 303.9), (9740.0, -6.9, 301.6),
    (10341.0, -7.6, 299.9), (11062.0, -7.8, 298.9), (11783.0, -7.5, 298.3), (12712.0, -6.2, 297.9),
    (13641.0, -4.6, 297.5), (14724.6, -2.5, 297.0), (14942.5, -2.1, 296.9), (16244.0, -0.7, 296.3),
    (17378.5, -0.3, 296.0), (18513.0, -0.5, 296.0), (19587.5, -0.4, 296.3), (20662.0, 0.2, 296.9),
    (22310.0, 1.5, 298.1), (23958.0, 2.7, 299.8), (27689.5, 5.7, 304.6), (31421.0, 10.3, 309.4),
    (33899.5, 14.9, 312.4), (36378.0, 20.1, 315.3), (39782.0, 25.5, 319.4), (43186.0, 28.5, 323.4),
    (45870.5, 29.2, 325.7), (48555.0, 28.8, 326.9), (52094.0, 27.6, 326.8), (55633.0, 26.2, 326.2),
];

fn boston() -> Profile {
    let (sin, cos) = 277.93f64.to_radians().sin_cos();
    let mut p = 101_325.0;
    let mut last: Option<(f64, f64)> = None;
    let levels = BOSTON
        .iter()
        .map(|&(z, u, c)| {
            let t = c * c / (GAMMA * R_AIR);
            if let Some((z0, t0)) = last {
                p *= (-9.80665 * (z - z0) / (R_AIR * 0.5 * (t + t0))).exp();
            }
            last = Some((z, t));
            Level { z, p, t, east: u * sin, north: u * cos }
        })
        .collect();
    Profile::new(levels).unwrap()
}

fn even(p: &Profile) -> Block {
    Block::new(700_000.0, 3, |_, _| Some(p.clone())).unwrap()
}

fn show(l: &[Landing]) {
    for l in l.iter().step_by(4) {
        println!(
            "{:?} phi {:6.1} range {:4.0} km side {:5.0} time {:5.0} angle {:4.1} peak {:5.0} psf {:.3} s {:.2}",
            l.kind, l.phi, l.east.hypot(l.north) / 1e3, l.east / 1e3, l.time, l.angle, l.peak, l.pressure / 47.88, l.duration
        );
    }
}

#[test]
fn matches_the_1979_ray() {
    let all = landings(&even(&boston()), 15_934.44, 251.7, 1.37, CONCORDE);
    show(&all);
    let bearing = |l: &Landing| l.east.atan2(l.north).to_degrees().rem_euclid(360.0);
    let ray = all
        .iter()
        .filter(|l| l.kind == Kind::Indirect)
        .min_by(|a, b| (bearing(a) - 281.73).abs().total_cmp(&(bearing(b) - 281.73).abs()))
        .unwrap();
    println!("{:.1} {:.1} {:.0} {:.0}", bearing(ray), ray.time, ray.east.hypot(ray.north), ray.peak);
    assert!((ray.time / 935.6 - 1.0).abs() < 0.03, "{}", ray.time);
    assert!((ray.east.hypot(ray.north) / 279_089.0 - 1.0).abs() < 0.04);
    assert!((ray.peak / 42_802.0 - 1.0).abs() < 0.03, "{}", ray.peak);
}

#[test]
fn primary_boom_agrees_with_the_layered_model() {
    let p = boston();
    let all = landings_with(&even(&p), 15_934.44, 251.7, 1.6, CONCORDE, 0.5, 1.0);
    let path = Path::new(&p, 0.0, 15_934.44);
    let mut checked = 0;
    for l in all.iter().filter(|l| l.kind == Kind::Primary && l.phi.abs() < 30.0) {
        let source = CONCORDE.shape_factor(1.6, path.pressure(), l.phi).unwrap() * CONCORDE.length.powf(0.75);
        let Ground::Hits(b) = path.ray(251.7, 1.6, l.phi, source) else { panic!("{}", l.phi) };
        assert!((l.pressure / b.pressure - 1.0).abs() < 0.03, "{} {} {}", l.phi, l.pressure, b.pressure);
        assert!((l.duration / b.duration - 1.0).abs() < 0.03, "{} {}", l.duration, b.duration);
        checked += 1;
    }
    assert!(checked > 100);
}

#[test]
fn finer_steps_change_little() {
    let b = even(&boston());
    let mean = |fan: f64, dt: f64, k: Kind| {
        let v: Vec<f64> = landings_with(&b, 15_934.44, 251.7, 1.37, CONCORDE, fan, dt)
            .iter().filter(|l| l.kind == k).map(|l| l.pressure).collect();
        println!("{fan} {dt} {k:?} {} {:.3}", v.len(), v.iter().sum::<f64>() / v.len() as f64 / 47.88);
        v.iter().sum::<f64>() / v.len() as f64
    };
    for k in [Kind::Direct, Kind::Indirect] {
        let (used, fine) = (mean(0.5, 3.0, k), mean(0.125, 1.0, k));
        assert!((used / fine - 1.0).abs() < 0.25, "{k:?} {used} {fine}");
    }
}

/// Below the cutoff speed in air that is the same everywhere, nothing lands.
#[test]
fn quiet_flight_in_even_air_sends_nothing_back() {
    let b = even(&boston());
    // The ground needs 346.0 m/s toward 277.93; Mach 1.10 there gives 325.
    assert!(landings(&b, 15_934.44, 277.93, 1.10, CONCORDE).is_empty());
}
