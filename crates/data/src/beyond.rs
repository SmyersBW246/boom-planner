//! What reaches the ground besides the ordinary boom: the rumble left under a
//! turned-back boom, and secondary booms from high in the atmosphere.
use boom_core::boom::Path;
use boom_core::route::{course, EARTH_R};
use boom_core::secondary::{landings, Block, Kind};
use boom_core::Column;
use serde_json::{json, Value};

use crate::planner::{Planner, MISSING};
use crate::session::{num, settings, Res, CRAFT, PSF};

/// The block of weather around the aircraft: half its width (m), and columns each way.
const HALF: f64 = 800_000.0;
const COLUMNS: usize = 17;

impl Planner {
    /// `{"op":"beyond","i","hour","heading","mach","alt_ft","signal_m"}` for a
    /// point on the route. `rumble` is null when the boom itself lands.
    pub(crate) fn beyond(&self, q: &Value) -> Res<Value> {
        let s = settings(q)?;
        let route = self.route.as_ref().ok_or("no route chosen yet")?;
        let (i, hour) = (num(q, "i")? as usize, num(q, "hour")? as usize);
        let (heading, mach) = (num(q, "heading")?, num(q, "mach")?);
        if !(1.0..=3.0).contains(&mach) || mach <= 1.0 {
            return Err("there is no shock wave at or below Mach 1".into());
        }
        let (prof, c) = route.column(i, hour, s.altitude, Column::STEP)?;
        let air = self.hours.get(&hour).ok_or_else(|| format!("{MISSING} {hour}"))?;
        // A forecast without the upper air still has the rumble.
        let low = q["low"] == true;
        if self.upper.is_none() && !low {
            return Ok(json!({ "need": "upper" }));
        }
        let path = Path::new(prof, c.ground, c.cruise);
        // Clearance in units of the one that the quiet limit leaves.
        let quiet = c.limit(heading, s.buffer).mach_buffered.filter(|&m| m > 1.0)
            .and_then(|m| path.rumble(heading, m, CRAFT)).map(|r| r.clear);
        let rumble = path.rumble(heading, mach, CRAFT).map(|r| json!({
            "psf": r.pressure / PSF, "seconds": r.duration, "clear_m": r.clear, "buffers": quiet.map(|q| r.clear / q),
        }));
        let Some(upper) = self.upper.as_ref().filter(|_| !low) else {
            return Ok(json!({ "rumble": rumble, "secondary": null }));
        };
        let here = route.points[i].pos;
        let block = Block::new(HALF, COLUMNS, |east, north| {
            let pos = place(here, east, north);
            let l = air.tall(upper, pos.0, pos.1).ok()?;
            Some(if east.hypot(north) < 1.0 { l } else { turned(l, swing(here, pos, east, north))? })
        }).ok_or("the air around this place is incomplete")?;
        let all = landings(&block, c.cruise, heading, mach, CRAFT);
        let secondary: Vec<Value> = [(Kind::Direct, "direct"), (Kind::Indirect, "indirect")].into_iter().filter_map(|(kind, name)| {
            let mut some: Vec<_> = all.iter().filter(|l| l.kind == kind).collect();
            some.sort_by(|a, b| b.pressure.total_cmp(&a.pressure));
            let top = some.first()?;
            let far = |l: &boom_core::secondary::Landing| l.east.hypot(l.north) / 1000.0;
            let step = some.len().div_ceil(60);
            Some(json!({
                "kind": name, "psf": top.pressure / PSF, "seconds": top.duration, "km": far(top), "minutes": top.time / 60.0,
                "peak_m": top.peak, "near_km": some.iter().map(|l| far(l)).fold(f64::INFINITY, f64::min),
                "far_km": some.iter().map(|l| far(l)).fold(0.0, f64::max),
                "points": some.iter().step_by(step).map(|l| {
                    let p = place(here, l.east, l.north);
                    json!([p.0, p.1, l.pressure / PSF])
                }).collect::<Vec<_>>(),
            }))
        }).collect();
        Ok(json!({ "rumble": rumble, "secondary": secondary }))
    }
}

/// The place so many metres east and north of another, along a great circle.
fn place(from: (f64, f64), east: f64, north: f64) -> (f64, f64) {
    let (d, b) = (east.hypot(north) / EARTH_R, east.atan2(north));
    let (la, lo) = (from.0.to_radians(), from.1.to_radians());
    let lat = (la.sin() * d.cos() + la.cos() * d.sin() * b.cos()).asin();
    let lon = lo + (b.sin() * d.sin() * la.cos()).atan2(d.cos() - la.sin() * lat.sin());
    (lat.to_degrees(), lon.to_degrees())
}

/// How far north there is turned from north here, degrees.
fn swing(here: (f64, f64), there: (f64, f64), east: f64, north: f64) -> f64 {
    course(there, here) - 180.0 - east.atan2(north).to_degrees()
}

fn turned(p: boom_core::Profile, by: f64) -> Option<boom_core::Profile> {
    let (sin, cos) = by.to_radians().sin_cos();
    let ls = p.levels().iter().map(|l| boom_core::Level { east: l.east * cos - l.north * sin, north: l.east * sin + l.north * cos, ..*l }).collect();
    boom_core::Profile::new(ls).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use boom_core::route::{along, distance};

    #[test]
    fn places_and_directions_agree_with_the_route() {
        let here = (40.0, -100.0);
        for (e, n) in [(3e5, 4e5), (-6e5, 1e5), (2e5, -7e5)] {
            let p = place(here, e, n);
            assert!((distance(here, p) - e.hypot(n)).abs() < 1.0);
            // A wind blowing straight away from here still does once turned.
            let away = (course(p, here) + 180.0).to_radians();
            let by = swing(here, p, e, n).to_radians();
            let (east, north) = (away.sin(), away.cos());
            let t = (east * by.cos() - north * by.sin(), east * by.sin() + north * by.cos());
            let d = e.hypot(n);
            assert!((t.0 - e / d).abs() < 1e-9 && (t.1 - n / d).abs() < 1e-9, "{t:?}");
            let half = along(here, p, 0.5);
            assert!(distance(half, place(here, e / 2.0, n / 2.0)) < 1.0);
        }
    }
}
