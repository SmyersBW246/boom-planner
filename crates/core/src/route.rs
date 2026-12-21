//! Great circles and the wind triangle.

pub const EARTH_R: f64 = 6_371_008.8;

/// Great-circle distance in metres between (lat, lon) points in degrees.
pub fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la, lb) = (a.0.to_radians(), b.0.to_radians());
    let dl = (b.1 - a.1).to_radians();
    let s = ((lb - la) / 2.0).sin().powi(2) + la.cos() * lb.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_R * s.sqrt().min(1.0).asin()
}

/// Initial course from a to b, degrees true.
pub fn course(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la, lb) = (a.0.to_radians(), b.0.to_radians());
    let dl = (b.1 - a.1).to_radians();
    let y = dl.sin() * lb.cos();
    let x = la.cos() * lb.sin() - la.sin() * lb.cos() * dl.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

/// Point a fraction f of the way from a to b.
pub fn along(a: (f64, f64), b: (f64, f64), f: f64) -> (f64, f64) {
    let d = distance(a, b) / EARTH_R;
    if d < 1e-9 {
        return a;
    }
    let (p, q) = (((1.0 - f) * d).sin() / d.sin(), (f * d).sin() / d.sin());
    let v = |c: (f64, f64)| {
        let (la, lo) = (c.0.to_radians(), c.1.to_radians());
        (la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin())
    };
    let (m, n) = (v(a), v(b));
    let (x, y, z) = (p * m.0 + q * n.0, p * m.1 + q * n.1, p * m.2 + q * n.2);
    (z.atan2(x.hypot(y)).to_degrees(), y.atan2(x).to_degrees())
}

/// Heading (deg) and ground speed (m/s) that hold a course at true airspeed
/// `tas` in wind (east, north). None if the wind is too strong to hold it.
pub fn wind_triangle(course_deg: f64, tas: f64, wind: (f64, f64)) -> Option<(f64, f64)> {
    let (e, n) = crate::cutoff::unit(course_deg);
    let tail = wind.0 * e + wind.1 * n;
    let right = wind.0 * n - wind.1 * e; // wind pushing right of course
    if right.abs() >= tas {
        return None;
    }
    let crab = (-right / tas).asin();
    let gs = tas * crab.cos() + tail;
    (gs > 0.0).then_some(((course_deg + crab.to_degrees()).rem_euclid(360.0), gs))
}
