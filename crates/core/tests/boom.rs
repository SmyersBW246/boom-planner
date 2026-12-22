//! Boom pressure against hand formulas and published numbers.
use boom_core::atmosphere::standard_profile;
use boom_core::boom::{Aircraft, Boom, Ground, Path};
use boom_core::*;

fn close(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() <= part, "got {got:.4}, wanted {want}");
}
fn hit(g: Ground) -> Boom {
    match g {
        Ground::Hits(b) => b,
        other => panic!("{other:?}"),
    }
}
fn calm(ground: f64) -> Profile {
    let mut l = standard_profile(ground, 100.0, |_| (0.0, 0.0)).levels().to_vec();
    l.push(atmosphere::standard(26_000.0));
    Profile::new(l).unwrap()
}
fn uniform(wind: (f64, f64)) -> Profile {
    let l = |z| Level { z, p: 50_000.0, t: 250.0, east: wind.0, north: wind.1 };
    Profile::new(vec![l(0.0), l(5_000.0), l(20_000.0)]).unwrap()
}

/// TP-1122 equations 1 and 2 with K_p = K_t = 1, on and off the track.
#[test]
fn uniform_air_gives_carlsons_equations() {
    let path = Path::new(&uniform((0.0, 0.0)), 0.0, 15_000.0);
    for (m, phi) in [(1.2, 0.0), (1.7, 0.0), (1.7, 40.0), (2.0, -60.0)] {
        let b = hit(path.ray(70.0, m, phi, 1.5));
        let r = 15_000.0 / f64::to_radians(phi).cos();
        let q: f64 = m * m - 1.0;
        close(b.pressure, 2.0 * 50_000.0 * q.powf(0.125) * r.powf(-0.75) * 1.5, 0.002);
        close(b.duration, 3.42 / sound_speed(250.0) * m / q.powf(0.375) * r.powf(0.25) * 1.5, 0.004);
        close(b.side.abs() + 1.0, 15_000.0 * f64::to_radians(phi).tan().abs() + 1.0, 0.001);
    }
}

/// A wind that is the same everywhere only carries the picture along.
#[test]
fn uniform_wind_keeps_pressure() {
    let (a, b) = (uniform((0.0, 0.0)), uniform((30.0, -18.0)));
    for phi in [-50.0, 0.0, 35.0] {
        let f = |p| hit(Path::new(p, 0.0, 14_000.0).ray(110.0, 1.4, phi, 1.5)).pressure;
        close(f(&b), f(&a), 1e-6);
    }
}

/// TP-1122 appendix B, sample problem 1: SR-71, 74 Pa and 0.17 s. Figure 10
/// shows the measured point for this flight on the same curve.
#[test]
fn published_on_track() {
    let b = hit(Path::new(&calm(760.0), 760.0, 15_240.0).ray(0.0, 1.99, 0.0, 0.087 * 32.7f64.powf(0.75)));
    close(b.pressure, 74.0, 0.04);
    close(b.duration, 0.17, 0.05);
}

/// Sample problem 2: medium bomber, 52 degrees off track, 36.1 Pa and 0.19 s,
/// 30.2 km out. The report reads its factors off hand-drawn charts whose own
/// program points scatter by about this much (figure 6(b)).
#[test]
fn published_off_track() {
    let b = hit(Path::new(&calm(760.0), 760.0, 18_600.0).ray(0.0, 2.0, 52.0, 0.088 * 30f64.powf(0.75)));
    close(b.side, 30_200.0, 0.05);
    close(b.pressure, 36.1, 0.11);
    close(b.duration, 0.19, 0.06);
}

/// PCBoom's own answer for an F-18B at Mach 1.255 and 36,750 ft in the
/// standard atmosphere, read off figure 2 of Cliatt et al. 2015: pressure over
/// the pressure under the track, against distance over the distance to the
/// edge. Ours holds the aircraft's strength the same in every direction.
#[test]
fn published_pcboom_footprint() {
    let path = Path::new(&calm(0.0), 0.0, 36_750.0 * FT);
    let at = |phi| match path.ray(0.0, 1.255, phi, 1.0) {
        Ground::Hits(b) => Some(b),
        _ => None,
    };
    let all: Vec<Boom> = (0..9_000).map_while(|i| at(i as f64 * 0.01)).collect();
    let (mid, edge) = (all[0], all[all.len() - 1]);
    for (x, want) in [(0.25, 0.965), (0.75, 0.804), (0.9, 0.766), (0.98, 0.745)] {
        let b = all.iter().find(|b| b.side >= x * edge.side).unwrap();
        let got = b.pressure / mid.pressure;
        assert!((got - want).abs() < 0.02, "at {x}: got {got:.3}, PCBoom {want}");
    }
}

/// The spread used for pressure is the real spread of landing points, in wind
/// that turns with height.
#[test]
fn tube_matches_neighbouring_rays() {
    let p = standard_profile(200.0, 150.0, |z| (z * 0.003, 12.0 - z * 0.0015));
    let path = Path::new(&p, 200.0, 13_000.0);
    for (h, m, phi) in [(80.0, 1.35, 0.0), (80.0, 1.35, 25.0), (260.0, 1.4, -30.0), (170.0, 1.7, 45.0)] {
        let side = |x| hit(path.ray(h, m, x, 1.0)).side;
        let real = (side(phi + 0.01) - side(phi - 0.01)) / f64::to_radians(0.02);
        close(hit(path.ray(h, m, phi, 1.0)).spread, real, 0.002);
    }
}

#[test]
fn finer_steps_agree() {
    let p = standard_profile(300.0, 200.0, |z| (z * 0.003, -z * 0.001));
    let f = |step| hit(Path::with_step(&p, 300.0, 14_000.0, step).ray(80.0, 1.4, 20.0, 1.5)).pressure;
    close(f(25.0), f(3.0), 0.002);
}

/// Booms start landing at the same speed the cutoff formula gives.
#[test]
fn lands_where_cutoff_says() {
    let p = standard_profile(0.0, 100.0, |z| (z * 0.002, z * 0.001));
    let col = Column::new(&p, 0.0, 13_716.0).unwrap();
    let path = Path::new(&p, 0.0, 13_716.0);
    let craft = Aircraft { length: 62.0, weight: 1.4e6 };
    for h in [0.0, 60.0, 200.0, 290.0] {
        let edge = col.limit(h, Buffer::Fixed(0.0)).mach_offtrack;
        assert!(path.carpet(h, edge - 0.003, craft, 0.0).is_none());
        assert!(path.carpet(h, edge + 0.003, craft, 0.0).is_some());
    }
}

/// TP-1122 figure 9: Concorde at Mach 1.97 and 15.8 km was measured at about
/// 78 Pa and predicted at 92 Pa. Weight is not given; 130 t is mid-cruise.
#[test]
fn concorde() {
    let path = Path::new(&calm(0.0), 0.0, 15_800.0);
    let c = path.carpet(0.0, 1.97, Aircraft { length: 62.0, weight: 130e3 * G0 }, 0.11 * 47.880_26).unwrap();
    let b = c.strongest.unwrap();
    println!("{:.1} Pa, {:.3} s, {:.0} km wide", b.pressure, b.duration, (c.right - c.left) / 1e3);
    assert!(b.pressure > 78.0 && b.pressure < 110.0);
    close(c.right, -c.left, 1e-6);
}

/// Landing places agree with the sideways distance of `ray` and with the ray
/// tracer under the aircraft, and `reach` is the farthest of them.
#[test]
fn landing_places() {
    let p = standard_profile(300.0, 200.0, |z| (z * 0.003, -z * 0.001));
    let path = Path::new(&p, 200.0, 13_000.0);
    for (h, m) in [(80.0, 1.35), (260.0, 1.4), (170.0, 1.7), (10.0, 2.5)] {
        for phi in [-20.0, 0.0, 15.0] {
            let (ahead, side) = path.lands(h, m, phi).unwrap();
            close(side, hit(path.ray(h, m, phi, 1.0)).side, 1e-6);
            assert!(path.reach(h, m, Aircraft { length: 62.0, weight: 1.4e6 }, 0.0) >= ahead.hypot(side));
        }
        let r = boom_core::rays::trace(&p, 200.0, 13_000.0, h, m);
        let end = r.points[r.points.len() - 1];
        assert!((path.lands(h, m, 0.0).unwrap().0 - end.0).abs() < 0.01 * end.0);
    }
}

/// The landing places reach as far as `reach` says, on both sides alike in still air,
/// and a boom made while speeding up can land farther ahead than one made at cruise.
#[test]
fn footprint_covers_the_reach() {
    let craft = Aircraft { length: 62.0, weight: 1.4e6 };
    let path = Path::new(&calm(0.0), 0.0, 13_000.0);
    for m in [1.2, 1.7] {
        let all = path.footprint(90.0, m, craft, 5.27, 5.0);
        let far = all.iter().map(|p| p.0.hypot(p.1)).fold(0.0, f64::max);
        let edge = |s: f64| all.iter().map(|p| p.1 * s).fold(0.0, f64::max);
        assert!((far / path.reach(90.0, m, craft, 5.27) - 1.0).abs() < 0.03, "Mach {m}: {far}");
        assert!(edge(1.0) > 10_000.0 && (edge(1.0) / edge(-1.0) - 1.0).abs() < 0.01);
    }
    let ahead = |m: f64| path.footprint(90.0, m, craft, 5.27, 5.0).iter().map(|p| p.0).fold(0.0, f64::max);
    assert!(ahead(1.2) > ahead(1.7));
}

/// The strip ends where the boom drops to the floor. A ray that skims the
/// ground can run on far past there with almost no pressure.
#[test]
fn strip_stops_at_the_floor() {
    let path = Path::new(&calm(0.0), 0.0, 15_240.0);
    let strip = |floor: f64| {
        let c = path.carpet(90.0, 1.9, Aircraft { length: 62.0, weight: 130e3 * G0 }, floor).unwrap();
        (c.right - c.left, c.strongest.unwrap().pressure)
    };
    let ((all, top), (some, same)) = (strip(0.0), strip(80.0));
    assert!(some > 0.0 && some < 0.95 * all, "{some} {all}");
    assert_eq!(top, same);
    assert_eq!(strip(2.0 * top).0, 0.0);
}
