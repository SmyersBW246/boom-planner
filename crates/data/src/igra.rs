//! NOAA IGRA v2.2 balloon soundings (fixed-width text).
use boom_core::atmosphere::wind_components;
use boom_core::{Level, Profile, G0, R_AIR};

pub struct Sounding {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub profile: Result<Profile, Reject>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Reject {
    NoSurface,
    TemperatureGap,
    WindGap,
    TopTooLow,
    BadValue,
}

/// Largest vertical gap between readings that we will interpolate across, m.
pub const MAX_GAP: f64 = 2_500.0;

fn int(line: &str, a: usize, b: usize) -> Option<f64> {
    let v: f64 = line.get(a - 1..b.min(line.len()))?.trim().parse().ok()?;
    // -9999 is missing, -8888 was removed by NOAA's quality control.
    (v > -8888.0).then_some(v)
}

struct Raw {
    surface: bool,
    p: Option<f64>,
    z: Option<f64>,
    t: Option<f64>,
    wind: Option<(f64, f64)>,
}

/// The station's ground height: the surface height reported most often. Much of
/// the 2022 and 2023 archive leaves it out while giving everything else.
fn station_height(text: &str) -> Option<f64> {
    let mut seen = std::collections::BTreeMap::<i64, usize>::new();
    for l in text.lines().filter(|l| l.as_bytes().get(1) == Some(&b'1') && !l.starts_with('#')) {
        if let Some(z) = int(l, 17, 21) {
            *seen.entry(z as i64).or_default() += 1;
        }
    }
    seen.into_iter().max_by_key(|x| x.1).map(|x| x.0 as f64)
}

/// Reads every sounding, checking that each covers the surface up to the
/// pressure `p_top` (Pa). A missing surface height is filled from the
/// station's other soundings in `text`.
pub fn parse(text: &str, p_top: f64) -> Vec<Sounding> {
    let ground = station_height(text);
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(h) = lines.next() {
        if !h.starts_with('#') {
            continue;
        }
        let n = |a: usize, b: usize| h.get(a - 1..b).and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
        let mut raws = Vec::new();
        while let Some(l) = lines.peek() {
            if l.starts_with('#') {
                break;
            }
            let l = lines.next().unwrap();
            let wind = match (int(l, 47, 51), int(l, 41, 45)) {
                (Some(s), Some(d)) => Some(wind_components(s / 10.0, d)),
                _ => None,
            };
            raws.push(Raw {
                surface: l.as_bytes().get(1) == Some(&b'1'),
                p: int(l, 10, 15),
                z: int(l, 17, 21),
                t: int(l, 23, 27).map(|t| t / 10.0 + 273.15),
                wind,
            });
        }
        out.push(Sounding {
            year: n(14, 17),
            month: n(19, 20) as u32,
            day: n(22, 23) as u32,
            hour: n(25, 26) as u32,
            profile: build(&raws, p_top, ground),
        });
    }
    out
}

fn interp(xs: &[(f64, f64)], x: f64) -> f64 {
    let i = xs.partition_point(|q| q.0 <= x);
    if i == 0 {
        return xs[0].1;
    }
    if i == xs.len() {
        return xs[i - 1].1;
    }
    let (a, b) = (xs[i - 1], xs[i]);
    a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
}

fn build(raws: &[Raw], p_top: f64, ground: Option<f64>) -> Result<Profile, Reject> {
    let s = raws.iter().find(|r| r.surface).ok_or(Reject::NoSurface)?;
    let (sp, sz, st, sw) = match (s.p, s.z.or(ground), s.t, s.wind) {
        (Some(p), Some(z), Some(t), Some(w)) => (p, z, t, w),
        _ => return Err(Reject::NoSurface),
    };
    // Temperatures with pressure, from the surface up.
    let mut temps: Vec<(f64, f64, Option<f64>)> =
        raws.iter().filter_map(|r| Some((r.p?, r.t?, r.z))).filter(|r| r.0 < sp).collect();
    temps.push((sp, st, Some(sz)));
    temps.sort_by(|a, b| b.0.total_cmp(&a.0));
    temps.dedup_by(|b, a| a.0 - b.0 < 1.0);
    // Height of every level: reported where given, otherwise the hypsometric
    // equation from the level below. (Dry air; humidity shifts a rebuilt
    // height by well under 1 percent and the next reported height resets it.)
    let mut col: Vec<(f64, f64, f64)> = Vec::with_capacity(temps.len()); // (ln p, z, T)
    for (p, t, z) in temps {
        let z = match (z, col.last()) {
            (Some(z), _) => z,
            (None, Some(&(lp, z0, t0))) => z0 + R_AIR / G0 * 0.5 * (t + t0) * (lp - p.ln()),
            (None, None) => return Err(Reject::NoSurface),
        };
        if col.last().map_or(true, |c| z > c.1 + 0.5) {
            col.push((p.ln(), z, t));
        }
    }
    let top = col.last().unwrap();
    if top.0 > p_top.ln() {
        return Err(Reject::TopTooLow);
    }
    // First level at or above the cruise pressure bounds the range we need.
    let need = col.iter().find(|c| c.0 <= p_top.ln()).unwrap().1;
    if col.windows(2).any(|w| w[0].1 < need && w[1].1 - w[0].1 > MAX_GAP) {
        return Err(Reject::TemperatureGap);
    }
    // Pressure is linear in log with height between temperature levels.
    let by_lnp: Vec<(f64, f64)> = col.iter().map(|c| (-c.0, c.1)).collect();
    let mut winds: Vec<(f64, f64, f64)> = raws
        .iter()
        .filter_map(|r| {
            let w = r.wind?;
            let z = r.z.or_else(|| r.p.map(|p| interp(&by_lnp, -p.ln())))?;
            (z > sz).then_some((z, w.0, w.1))
        })
        .collect();
    winds.push((sz, sw.0, sw.1));
    winds.sort_by(|a, b| a.0.total_cmp(&b.0));
    winds.dedup_by(|b, a| b.0 - a.0 < 0.5);
    let wtop = winds.last().unwrap().0;
    if wtop < need && need - wtop > 500.0 || winds.windows(2).any(|w| w[0].0 < need && w[1].0 - w[0].0 > MAX_GAP) {
        return Err(Reject::WindGap);
    }
    let zt: Vec<(f64, f64)> = col.iter().map(|c| (c.1, c.2)).collect();
    let zp: Vec<(f64, f64)> = col.iter().map(|c| (c.1, c.0)).collect();
    let we: Vec<(f64, f64)> = winds.iter().map(|w| (w.0, w.1)).collect();
    let wn: Vec<(f64, f64)> = winds.iter().map(|w| (w.0, w.2)).collect();
    let ztop = top.1;
    let levels = zt
        .iter()
        .map(|q| q.0)
        .chain(winds.iter().map(|w| w.0).filter(|&z| z < ztop))
        .map(|z| Level {
            z,
            p: interp(&zp, z).exp(),
            t: interp(&zt, z),
            east: interp(&we, z),
            north: interp(&wn, z),
        })
        .collect();
    Profile::new(levels).map_err(|_| Reject::BadValue)
}
