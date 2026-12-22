//! Properties that must hold for any weather. Random profiles come from a
//! small fixed-seed generator so a failure always reproduces.
use boom_core::atmosphere::standard;
use boom_core::rays::trace;
use boom_core::route::{along, course, distance, wind_triangle};
use boom_core::*;

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn r(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f()
    }
}
const CRUISE: f64 = 13_716.0;

fn random_levels(r: &mut Rng) -> Vec<Level> {
    let (dt, je, jn) = (r.r(-15.0, 15.0), r.r(-60.0, 60.0), r.r(-40.0, 40.0));
    (0..=32)
        .map(|i| {
            let z = i as f64 * 500.0;
            let f = (z / 11_000.0).min(1.0);
            Level {
                t: standard(z).t + dt * (1.0 - f) + r.r(-2.0, 2.0),
                east: je * f + r.r(-4.0, 4.0),
                north: jn * f + r.r(-4.0, 4.0),
                ..standard(z)
            }
        })
        .collect()
}
fn lim(ls: &[Level], heading: f64, b: Buffer) -> Limit {
    let p = Profile::new(ls.to_vec()).unwrap();
    Column::new(&p, 0.0, CRUISE).unwrap().limit(heading, b)
}
fn cases(mut f: impl FnMut(&mut Rng, Vec<Level>, f64)) {
    let mut r = Rng(0x9E3779B97F4A7C15);
    for _ in 0..300 {
        let ls = random_levels(&mut r);
        let h = r.r(0.0, 360.0);
        f(&mut r, ls, h);
    }
}
const SIG: Buffer = Buffer::Signal(91.4);

#[test]
fn uniform_wind_changes_nothing() {
    cases(|r, ls, h| {
        let (e, n) = (r.r(-40.0, 40.0), r.r(-40.0, 40.0));
        let moved: Vec<_> =
            ls.iter().map(|l| Level { east: l.east + e, north: l.north + n, ..*l }).collect();
        let (a, b) = (lim(&ls, h, SIG), lim(&moved, h, SIG));
        assert!((a.mach_cutoff - b.mach_cutoff).abs() < 1e-9);
        assert!((a.mach_offtrack - b.mach_offtrack).abs() < 1e-9);
        assert_eq!(a.mach_buffered.is_some(), b.mach_buffered.is_some());
        if let (Some(x), Some(y)) = (a.mach_buffered, b.mach_buffered) {
            assert!((x - y).abs() < 1e-6);
        }
    });
}
#[test]
fn reversing_heading_and_wind_changes_nothing() {
    cases(|_, ls, h| {
        let rev: Vec<_> =
            ls.iter().map(|l| Level { east: -l.east, north: -l.north, ..*l }).collect();
        let (a, b) = (lim(&ls, h, SIG), lim(&rev, h + 180.0, SIG));
        assert!((a.mach_cutoff - b.mach_cutoff).abs() < 1e-9);
    });
}
#[test]
fn warm_inversion_never_lowers_cutoff() {
    cases(|r, ls, h| {
        let (mid, amp) = (r.r(300.0, 3_000.0), r.r(1.0, 12.0));
        let warm: Vec<_> = ls
            .iter()
            .map(|l| Level { t: l.t + amp * (1.0 - ((l.z - mid) / 800.0).abs()).max(0.0), ..*l })
            .collect();
        assert!(lim(&warm, h, SIG).mach_cutoff >= lim(&ls, h, SIG).mach_cutoff - 1e-12);
    });
}
#[test]
fn larger_buffer_never_raises_limit() {
    cases(|_, ls, h| {
        for make in [Buffer::Signal as fn(f64) -> Buffer, Buffer::Fixed] {
            let mut last = f64::MAX;
            for k in 0..12 {
                match lim(&ls, h, make(k as f64 * 40.0)).mach_buffered {
                    Some(m) => {
                        assert!(m <= last + 1e-9);
                        last = m;
                    }
                    None => last = f64::MIN,
                }
            }
        }
    });
}
#[test]
fn finer_spacing_converges() {
    cases(|_, ls, h| {
        let p = Profile::new(ls).unwrap();
        let m = |s| Column::with_step(&p, 0.0, CRUISE, s).unwrap().limit(h, SIG);
        let (a, b) = (m(25.0), m(2.5));
        assert!((a.mach_cutoff - b.mach_cutoff).abs() < 1e-4);
        if let (Some(x), Some(y)) = (a.mach_buffered, b.mach_buffered) {
            assert!((x - y).abs() < 1e-3, "{x} {y}");
        }
    });
}
#[test]
fn ordering_of_limits() {
    cases(|_, ls, h| {
        let l = lim(&ls, h, SIG);
        assert!(l.mach_cutoff >= 1.0 - 1e-12);
        assert!(l.mach_offtrack <= l.mach_cutoff + 1e-12);
        if let Some(b) = l.mach_buffered {
            assert!(b <= l.mach_cutoff + 1e-12);
        }
    });
}
/// Independent route to the same answer: trace the ray and see where it goes.
#[test]
fn ray_tracing_agrees_with_cutoff() {
    cases(|_, ls, h| {
        let l = lim(&ls, h, SIG);
        let p = Profile::new(ls).unwrap();
        assert!(trace(&p, 0.0, CRUISE, h, l.mach_cutoff + 0.0005).reaches_ground);
        let below = l.mach_cutoff - 0.0005;
        if below > 1.0 {
            let ray = trace(&p, 0.0, CRUISE, h, below);
            assert!(!ray.reaches_ground);
            assert!(ray.caustic.unwrap() >= l.z_peak - 5.0);
        }
    });
}
/// At the quiet limit every part of the shock turns back with the full margin.
/// The part heading `s` degrees off the track moves like a jet pointed that
/// way at M cos(s), so ordinary ray tracing can check it.
#[test]
fn margin_holds_off_to_the_side() {
    let mut checked = 0;
    cases(|_, ls, h| {
        let l = lim(&ls, h, Buffer::Fixed(500.0));
        let Some(m) = l.mach_buffered else { return };
        let p = Profile::new(ls.clone()).unwrap();
        for s in (-30..=30).step_by(3) {
            let part = m * (s as f64).to_radians().cos();
            if part <= 1.0005 {
                continue;
            }
            let ray = trace(&p, 0.0, CRUISE, h + s as f64, part - 1e-4);
            let peak = lim(&ls, h + s as f64, SIG).z_peak;
            assert!(!ray.reaches_ground && ray.caustic.unwrap() >= peak + 495.0, "{s} degrees off at Mach {m}");
            checked += 1;
        }
    });
    assert!(checked > 500, "{checked}");
}
/// Climbing and descending, checked by brute force: take sound all round the
/// Mach cone, trace each piece as a level jet with the same speed over the
/// ground, and see whether any lands.
#[test]
fn limit_on_a_sloping_path_matches_tracing_the_whole_cone() {
    let mut k = 0;
    cases(|r, ls, h| {
        k += 1;
        if k % 4 != 0 {
            return;
        }
        let climb: f64 = r.r(-6.0, 6.0);
        let p = Profile::new(ls).unwrap();
        let l = Column::new(&p, 0.0, CRUISE).unwrap().limit_on_path(h, climb, SIG);
        let (sg, cg) = climb.to_radians().sin_cos();
        let lands = |m: f64| {
            let (along, out) = (1.0 / m, (1.0 - 1.0 / (m * m)).sqrt());
            (-600..=600).any(|i| {
                // Angle round the cone, 0 straight down.
                let t = (i as f64 * 0.1).to_radians();
                let (fwd, up) = (along * cg + out * t.cos() * sg, along * sg - out * t.cos() * cg);
                let side = out * t.sin();
                let level = fwd.hypot(side);
                up < 0.0
                    && 1.0 / level > 1.0 + 1e-9
                    && trace(&p, 0.0, CRUISE, h + side.atan2(fwd).to_degrees(), 1.0 / level).reaches_ground
            })
        };
        let edge = l.mach_offtrack;
        assert!(lands(edge + 0.001), "climb {climb}: nothing lands above {edge}");
        if edge - 0.001 > 1.0 {
            assert!(!lands(edge - 0.001), "climb {climb}: lands below {edge}");
        }
        if let Some(m) = l.mach_buffered.filter(|&m| m > 1.0) {
            assert!(!lands(m) && m <= edge + 1e-12);
        }
    });
}
#[test]
fn climbing_raises_the_limit_and_descending_lowers_it() {
    let ls: Vec<_> = (0..=40).map(|i| standard(i as f64 * 500.0)).collect();
    let p = Profile::new(ls).unwrap();
    let c = Column::new(&p, 0.0, CRUISE).unwrap();
    let at = |g| c.limit_on_path(90.0, g, SIG).mach_cutoff;
    // Straight ahead in calm air: 1/M = sin(asin(1/M_level) - climb).
    for g in [-3.0f64, 3.0] {
        let want = 1.0 / ((1.0 / at(0.0)).asin() - g.to_radians()).sin();
        assert!((at(g) - want).abs() < 1e-9, "{} {want}", at(g));
    }
    assert!(at(-3.0) < at(0.0) && at(0.0) < at(3.0));
}
#[test]
fn calm_air_has_no_offtrack_penalty() {
    let ls: Vec<_> = (0..=40).map(|i| standard(i as f64 * 500.0)).collect();
    let l = lim(&ls, 45.0, SIG);
    assert!((l.mach_cutoff - l.mach_offtrack).abs() < 1e-12);
}
#[test]
fn missing_top_and_bad_ground_are_errors() {
    let p = Profile::new((0..=20).map(|i| standard(i as f64 * 500.0)).collect()).unwrap();
    assert!(matches!(Column::new(&p, 0.0, CRUISE), Err(ProfileError::TopTooLow { .. })));
    assert!(matches!(Column::new(&p, 9_500.0, 9_000.0), Err(ProfileError::GroundAboveAircraft)));
}
#[test]
fn route_geometry() {
    let (den, jfk) = ((39.8617, -104.6731), (40.6398, -73.7789));
    let d = distance(den, jfk) / 1852.0;
    assert!((d - 1411.0).abs() < 5.0, "{d}"); // published DEN-JFK is about 1,411 nmi
    assert!(distance(along(den, jfk, 0.0), den) < 1.0);
    assert!(distance(along(den, jfk, 1.0), jfk) < 1.0);
    let m = along(den, jfk, 0.5);
    assert!((distance(den, m) - distance(m, jfk)).abs() < 1.0);
    assert!((course((0.0, 0.0), (0.0, 10.0)) - 90.0).abs() < 1e-9);
}
#[test]
fn wind_triangle_closes() {
    let (tas, wind) = (330.0, (25.0, -18.0));
    let (h, gs) = wind_triangle(70.0, tas, wind).unwrap();
    let (a, c) = (boom_core::cutoff::unit(h), boom_core::cutoff::unit(70.0));
    assert!((tas * a.0 + wind.0 - gs * c.0).abs() < 1e-9);
    assert!((tas * a.1 + wind.1 - gs * c.1).abs() < 1e-9);
}
