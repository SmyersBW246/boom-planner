//! One route with its weather, and the questions the app and the command line
//! both ask about it. They share this code, so their numbers cannot differ.
use boom_core::boom::{Aircraft, Path};
use boom_core::route::{along, course, distance, wind_triangle};
use boom_core::{rays, sound_speed, Buffer, Column, Limit, Profile, FT, KT};
use serde_json::{json, Value};

use crate::openmeteo;

pub struct Session {
    pub(crate) points: Vec<Point>,
    pub(crate) times: Vec<String>,
    /// The shortest path, when this one bends. An airliner is flown on that.
    pub(crate) direct: Option<Box<Session>>,
}

pub(crate) struct Point {
    pub(crate) pos: (f64, f64),
    /// Distance flown to get here from the first point, m.
    pub(crate) along: f64,
    /// Course when flying the route forwards, and backwards, degrees.
    pub(crate) course: [f64; 2],
    /// Highest ground near this part of the route, m.
    pub(crate) ground: f64,
    /// Distances (m) from land and from land where people live.
    pub(crate) clear: [f64; 2],
    pub(crate) hours: Vec<Result<Profile, String>>,
}

/// The aircraft behind every pressure shown: Concorde, partway through its fuel.
pub(crate) const CRAFT: Aircraft = Aircraft { length: 61.7, weight: 1.4e6 };
/// One pound per square foot, Pa.
pub(crate) const PSF: f64 = 47.880_26;

pub(crate) type Res<T> = Result<T, String>;

pub(crate) fn num(q: &Value, k: &str) -> Res<f64> {
    q[k].as_f64().filter(|v| v.is_finite()).ok_or(format!("missing number: {k}"))
}

pub(crate) fn pair(v: &Value) -> Res<(f64, f64)> {
    match (v[0].as_f64(), v[1].as_f64()) {
        (Some(a), Some(b)) => Ok((a, b)),
        _ => Err("bad coordinates".into()),
    }
}

pub(crate) struct Settings {
    pub(crate) altitude: f64,
    pub(crate) buffer: Buffer,
    /// Mach flown where no boom-free supersonic speed exists.
    pub(crate) subsonic: f64,
    /// Fastest Mach number the aircraft can fly.
    pub(crate) top: f64,
    /// Height step of the search for the fastest layer, m. Maps and
    /// comparisons use a coarser one.
    pub(crate) step: f64,
    /// Mach taken off the limit for the forecast being wrong: a fixed part, a
    /// part for each hour since the forecast was made, and that age in hours
    /// at the first hour held.
    allowance: [f64; 3],
    /// Where booms are allowed: nowhere, far enough from land (0), or far
    /// enough from land where people live (1).
    pub(crate) open: Option<usize>,
    /// Stay below Mach 1 wherever booms are not allowed, even where a quiet speed exists.
    pub(crate) slow: bool,
}

/// How far from the coast (m) a route point must be before booms are allowed.
/// Points are up to 80 km apart, so between two such points the aircraft is
/// always at least 160 km out. In the forecast looked at, 99% of booms strong
/// enough to matter landed within about that far, at Mach 1.1 and above
/// (results/reach-check.json). `flight` then checks each flight's own booms.
pub(crate) const KEEP: f64 = 200_000.0;

/// Whether booms are allowed at a place, from its distances to land.
pub(crate) fn open_at(s: &Settings, clear: [f64; 2]) -> bool {
    s.open.is_some_and(|k| clear[k] >= KEEP)
}

impl Settings {
    pub(crate) fn care(&self, hour: usize) -> f64 {
        if self.slow { return f64::INFINITY; } // no planned limit survives this
        let [base, per_hour, age] = self.allowance;
        base + per_hour * (age + hour as f64).max(0.0)
    }
}

pub(crate) fn settings(q: &Value) -> Res<Settings> {
    let ft = num(q, "alt_ft")?;
    if !(25_000.0..=60_000.0).contains(&ft) {
        return Err("altitude must be between 25,000 and 60,000 ft".into());
    }
    let l = num(q, "signal_m")?;
    if !(0.0..=500.0).contains(&l) {
        return Err("signal length must be between 0 and 500 m".into());
    }
    let mut allowance = [0.0; 3];
    if !q["allowance"].is_null() {
        for (v, k) in allowance.iter_mut().zip(["base", "per_hour", "age_h"]) {
            *v = num(&q["allowance"], k)?;
        }
        if !(0.0..=0.2).contains(&allowance[0]) || !(0.0..=0.01).contains(&allowance[1]) || !(-400.0..=400.0).contains(&allowance[2]) {
            return Err("the forecast allowance is out of range".into());
        }
    }
    let open = match q["open"].as_str() {
        None => None,
        Some("sea") => Some(0),
        Some("empty") => Some(1),
        _ => return Err("booms can be allowed over the sea or over empty land".into()),
    };
    let slow = match q["land"].as_str() {
        None | Some("quiet") => false,
        Some("slow") => true,
        _ => return Err("over land a flight can keep to the quiet limit or stay slow".into()),
    };
    Ok(Settings {
        open,
        slow,
        allowance,
        altitude: ft * FT,
        buffer: Buffer::Signal(l),
        subsonic: q["subsonic"].as_f64().unwrap_or(0.95),
        top: f64::INFINITY,
        step: q["step_m"].as_f64().filter(|s| (10.0..=200.0).contains(s)).unwrap_or(Column::STEP),
    })
}

impl Session {
    /// Length of the route, m.
    pub(crate) fn length(&self) -> f64 { self.points[self.points.len() - 1].along }

    /// `weather` is the Open-Meteo reply for equally spaced points from a to b.
    /// `terrain` holds ground heights (m) to consider around each point.
    pub fn load(a: (f64, f64), b: (f64, f64), weather: &str, terrain: &[Vec<f64>]) -> Res<Self> {
        let places = openmeteo::parse(weather)?;
        let n = places.len();
        if n < 2 || (!terrain.is_empty() && terrain.len() != n) {
            return Err("weather and terrain do not match the route".into());
        }
        let times = places[0].times.clone();
        let mut points = Vec::new();
        let route = path(&[a, b], n);
        for (i, p) in places.into_iter().enumerate() {
            let (pos, along, course) = route[i];
            if distance(pos, (p.lat, p.lon)) > 40_000.0 {
                return Err(format!("weather point {i} is not on the route"));
            }
            if p.times != times {
                return Err("weather points cover different hours".into());
            }
            let ground = terrain.get(i).into_iter().flatten().fold(p.elevation, |m, &h| m.max(h));
            points.push(Point { pos, along, course, ground, clear: [0.0; 2], hours: p.hours });
        }
        Ok(Self { points, times, direct: None })
    }

    /// Answers a question given as JSON.
    pub fn ask(&self, q: &Value) -> Res<Value> {
        match q["op"].as_str() {
            Some("route") => self.route(q),
            Some("flight") => self.flight(q),
            Some("spot") => self.spot(q),
            Some("ray") => self.ray(q),
            _ => Err("unknown question".into()),
        }
    }

    pub(crate) fn column(&self, i: usize, hour: usize, altitude: f64, step: f64) -> Res<(&Profile, Column)> {
        let p = self.points.get(i).ok_or("no such point")?;
        let prof = p
            .hours
            .get(hour)
            .ok_or("the forecast does not reach this time")?
            .as_ref()
            .map_err(Clone::clone)?;
        let cruise = prof.cruise_height(altitude).map_err(|e| e.to_string())?;
        let ground = p.ground.max(prof.base());
        Ok((prof, Column::with_step(prof, ground, cruise, step).map_err(|e| e.to_string())?))
    }

    /// Heading, ground speed and limit when holding `track` at the fastest
    /// allowed speed. The heading depends on the speed and the speed on the
    /// heading, so repeat until they settle. `care` is the forecast allowance.
    pub(crate) fn fly(&self, c: &Column, prof: &Profile, track: f64, s: &Settings, care: f64, fixed: Option<f64>) -> Res<(Limit, f64, f64)> {
        let l = prof.at(c.cruise);
        let a0 = sound_speed(l.t);
        let mut heading = track;
        let mut out = None;
        for _ in 0..12 {
            let lim = c.limit(heading, s.buffer);
            let mach = fixed.unwrap_or_else(|| flown(&lim, care, s));
            let (h, gs) = wind_triangle(track, mach * a0, (l.east, l.north))
                .ok_or("the wind is too strong to hold this course")?;
            let change = (h - heading + 540.0).rem_euclid(360.0) - 180.0;
            heading = h;
            out = Some((lim, mach, gs));
            if change.abs() < 1e-4 {
                break;
            }
        }
        Ok(out.unwrap())
    }

    /// `fly` at a route point. Where the route turns, the aircraft is still on the
    /// old course as it arrives, so the lowest limit from the old course round to
    /// the new one counts.
    pub(crate) fn pass(&self, c: &Column, prof: &Profile, i: usize, back: bool, s: &Settings, care: f64, fixed: Option<f64>) -> Res<(Limit, f64, f64)> {
        let course = self.points[i].course;
        let (new, old) = (course[back as usize], course[!back as usize] + 180.0);
        let mut best = self.fly(c, prof, new, s, care, fixed)?;
        let turn = (new - old + 540.0).rem_euclid(360.0) - 180.0;
        if turn.abs() < 0.5 { return Ok(best); }
        let low = |l: &Limit| l.mach_buffered.unwrap_or(0.0);
        let n = (turn.abs() / 10.0).ceil();
        for k in 0..n as usize {
            let one = self.fly(c, prof, old + turn * k as f64 / n, s, care, fixed)?;
            if low(&one.0) < low(&best.0) { best = one; }
        }
        // The speed over the ground is the one on the course ahead.
        let l = prof.at(c.cruise);
        best.2 = wind_triangle(new, best.1 * sound_speed(l.t), (l.east, l.north)).ok_or("the wind is too strong to hold this course")?.1;
        Ok(best)
    }

    /// The whole flight at the limit, and the same flight at an ordinary
    /// airliner's Mach 0.85 for comparison.
    fn route(&self, q: &Value) -> Res<Value> {
        let s = settings(q)?;
        let depart = num(q, "hour")?.max(0.0);
        let back = q["reverse"].as_bool().unwrap_or(false);
        let n = self.points.len();
        let total = self.points[n - 1].along;
        let mut runs = Vec::new();
        for fixed in [None, Some(0.85)] {
            let (mut t, mut last_gs, mut flown_m) = (0.0_f64, None::<f64>, 0.0);
            let mut rows = Vec::new();
            for k in 0..n {
                let i = if back { n - 1 - k } else { k };
                let here = &self.points[i];
                let track = here.course[back as usize];
                let km = if back { total - here.along } else { here.along };
                let leg = km - flown_m;
                flown_m = km;
                // Use the previous speed to estimate the arrival time here,
                // then the average slowness of both ends.
                let mut arrive = t + last_gs.map_or(0.0, |g| leg / g);
                let mut got = Err(String::new());
                for _ in 0..3 {
                    let hour = (depart + arrive / 3600.0).round() as usize;
                    got = self.column(i, hour, s.altitude, s.step).and_then(|(prof, c)| {
                        let f = self.pass(&c, prof, i, back, &s, s.care(hour), fixed)?;
                        Ok((hour, c.ground, f))
                    });
                    match (&got, last_gs) {
                        (Ok((_, _, f)), Some(g)) => arrive = t + leg * 0.5 * (1.0 / g + 1.0 / f.2),
                        _ => break,
                    }
                }
                let (hour, ground, (lim, mach, gs)) =
                    got.map_err(|e| format!("point {} of {n}: {e}", k + 1))?;
                t = arrive;
                last_gs = Some(gs);
                rows.push(json!({
                    "i": i, "lat": here.pos.0, "lon": here.pos.1, "km": km / 1000.0,
                    "minutes": t / 60.0, "hour": hour, "track": track, "ground_m": ground,
                    "flown": mach, "ground_speed_kt": gs / KT,
                    "limit": limit_json(&lim), "planned": planned(&lim, s.care(hour)),
                }));
            }
            runs.push((t / 60.0, rows));
        }
        let (base, _) = runs.pop().unwrap();
        let (fast, rows) = runs.pop().unwrap();
        // Each point stands for the leg halves on either side of it.
        let at = |k: usize| rows[k]["km"].as_f64().unwrap();
        let share = (0..n)
            .filter(|&k| rows[k]["flown"].as_f64().unwrap() > 1.0)
            .map(|k| 0.5 * (at((k + 1).min(n - 1)) - at(k.saturating_sub(1))))
            .sum::<f64>()
            / (total / 1000.0);
        Ok(json!({
            "km": total / 1000.0, "minutes": fast, "minutes_at_085": base,
            "supersonic_share": share, "depart": self.times.get(depart.round() as usize),
            "points": rows,
        }))
    }

    /// Everything about one place: the limit, the profile, every heading and
    /// every altitude.
    fn spot(&self, q: &Value) -> Res<Value> {
        let s = settings(q)?;
        let (i, hour) = (num(q, "i")? as usize, num(q, "hour")? as usize);
        let (prof, c) = self.column(i, hour, s.altitude, s.step)?;
        let heading = num(q, "heading")?;
        let lim = c.limit(heading, s.buffer);
        let vp = c.vp(heading);
        let l = prof.at(c.cruise);
        // Thin the fine grid for drawing; keep the peak.
        let step = (vp.len() / 150).max(1);
        let peak = c.heights().iter().position(|&z| z == lim.z_peak).unwrap_or(0);
        let col: Vec<Value> = c
            .heights()
            .iter()
            .zip(&vp)
            .enumerate()
            .filter(|(k, _)| k % step == 0 || *k == peak || k + 1 == vp.len())
            .map(|(_, (&z, &v))| {
                let l = prof.at(z);
                json!([z, v, l.t - 273.15, l.east, l.north])
            })
            .collect();
        let dial: Vec<Value> = (0..72)
            .map(|k| {
                let m = c.limit(k as f64 * 5.0, s.buffer);
                json!([k as f64 * 5.0, m.mach_buffered, m.mach_offtrack])
            })
            .collect();
        let heights: Vec<Value> = (0..=15)
            .filter_map(|k| {
                let ft = 30_000.0 + 2_000.0 * k as f64;
                let (_, c) = self.column(i, hour, ft * FT, s.step).ok()?;
                let m = c.limit(heading, s.buffer);
                Some(json!([ft, m.mach_buffered, m.mach_offtrack]))
            })
            .collect();
        Ok(json!({
            "limit": limit_json(&lim), "ground_m": c.ground, "cruise_m": c.cruise,
            "time": self.times[hour], "temperature_c": l.t - 273.15,
            "wind_kt": l.east.hypot(l.north) / KT,
            "wind_from": (-l.east).atan2(-l.north).to_degrees().rem_euclid(360.0),
            "column": col, "dial": dial, "altitudes": heights,
        }))
    }

    /// Where the sound goes at a chosen Mach number.
    fn ray(&self, q: &Value) -> Res<Value> {
        let (i, hour) = (num(q, "i")? as usize, num(q, "hour")? as usize);
        let (prof, c) = self.column(i, hour, settings(q)?.altitude, Column::STEP)?;
        let mach = num(q, "mach")?;
        if !(1.0..=3.0).contains(&mach) || mach <= 1.0 {
            return Err("there is no shock wave at or below Mach 1".into());
        }
        let heading = num(q, "heading")?;
        let r = rays::trace(prof, c.ground, c.cruise, heading, mach);
        // Null when nothing lands. `psf` and `seconds` are null when the boom
        // only grazes the ground, where this theory gives no pressure.
        let boom = Path::new(prof, c.ground, c.cruise).carpet(heading, mach, CRAFT, crate::flight::HEARD * PSF).map(|b| {
            json!({
                "psf": b.strongest.map(|s| s.pressure / PSF), "seconds": b.strongest.map(|s| s.duration),
                "left_km": b.left / 1000.0, "right_km": b.right / 1000.0,
            })
        });
        let step = (r.points.len() / 120).max(1);
        let last = r.points.len() - 1;
        let pts: Vec<Value> = r
            .points
            .iter()
            .enumerate()
            .filter(|(k, _)| k % step == 0 || *k == last)
            .map(|(_, p)| json!([p.0, p.1, p.2]))
            .collect();
        Ok(json!({
            "points": pts, "reaches_ground": r.reaches_ground, "caustic_m": r.caustic,
            "ground_speed_kt": r.ground_speed / KT, "ground_m": c.ground, "cruise_m": c.cruise,
            "boom": boom,
        }))
    }
}

/// The quiet limit with the forecast allowance taken off.
pub(crate) fn planned(l: &Limit, care: f64) -> Option<f64> {
    l.mach_buffered.filter(|_| care.is_finite()).map(|m| m - care)
}

/// The speed to fly: the planned limit if it is supersonic, up to the
/// fastest this aircraft can go, otherwise the
/// subsonic setting.
fn flown(l: &Limit, care: f64, s: &Settings) -> f64 {
    planned(l, care).map(|m| m.min(s.top)).filter(|&m| m > 1.0).unwrap_or(s.subsonic)
}

pub(crate) fn limit_json(l: &Limit) -> Value {
    json!({
        "heading": l.heading, "cutoff": l.mach_cutoff, "buffered": l.mach_buffered,
        "offtrack": l.mach_offtrack, "peak_m": l.z_peak, "safe_m": l.z_safe,
        "peak_speed_kt": l.vp_peak / KT, "headwind_kt": l.headwind0 / KT,
        "sound_speed_kt": l.a0 / KT,
    })
}

/// Equally spaced points along the shortest path through `stops`, `n` for each
/// stretch: position, distance from the start (m), and the course forwards and
/// backwards. A stop in the middle takes the course of the stretch ahead.
pub(crate) fn path(stops: &[(f64, f64)], n: usize) -> Vec<((f64, f64), f64, [f64; 2])> {
    let mut out: Vec<((f64, f64), f64, [f64; 2])> = Vec::new();
    let mut before = 0.0;
    let turn = |d: f64| (d + 180.0) % 360.0;
    for w in stops.windows(2) {
        let (a, b, d) = (w[0], w[1], distance(w[0], w[1]));
        for i in 0..n {
            let f = i as f64 / (n - 1) as f64;
            let p = along(a, b, f);
            let ahead = if i + 1 < n { course(p, b) } else { turn(course(p, a)) };
            let back = if i > 0 { course(p, a) } else { turn(course(p, b)) };
            if let (0, Some(stop)) = (i, out.last_mut()) {
                stop.2[0] = ahead;
                continue;
            }
            out.push((p, before + f * d, [ahead, back]));
        }
        before += d;
    }
    out
}

/// The points to ask the weather service about, and the terrain samples
/// around each: 9 per point, across half a leg either way.
pub fn sample(a: (f64, f64), b: (f64, f64)) -> (Vec<(f64, f64)>, Vec<Vec<(f64, f64)>>) {
    let n = ((distance(a, b) / 105_000.0).ceil() as usize + 1).clamp(2, 60);
    let at = |f: f64| along(a, b, f.clamp(0.0, 1.0));
    let points = (0..n).map(|i| at(i as f64 / (n - 1) as f64)).collect();
    let around = (0..n)
        .map(|i| (0..9).map(|k| at((i as f64 + (k as f64 - 4.0) / 8.0) / (n - 1) as f64)).collect())
        .collect();
    (points, around)
}

pub struct App(Option<Session>);

impl App {
    pub const fn new() -> Self {
        App(None)
    }

    /// Text in, text out. Errors come back as {"error": "..."}.
    pub fn call(&mut self, text: &str) -> String {
        let r = serde_json::from_str::<Value>(text)
            .map_err(|e| format!("bad question: {e}"))
            .and_then(|q| self.handle(&q));
        r.unwrap_or_else(|e| json!({ "error": e })).to_string()
    }

    fn handle(&mut self, q: &Value) -> Res<Value> {
        match q["op"].as_str() {
            Some("sample") => {
                let (p, t) = sample(pair(&q["from"])?, pair(&q["to"])?);
                Ok(json!({ "points": p, "terrain": t, "variables": openmeteo::variables() }))
            }
            Some("load") => {
                self.0 = None;
                let terrain: Vec<Vec<f64>> =
                    serde_json::from_value(q["terrain"].clone()).map_err(|_| "bad terrain data")?;
                let w = q["weather"].as_str().ok_or("no weather")?;
                let s = Session::load(pair(&q["from"])?, pair(&q["to"])?, w, &terrain)?;
                let r = json!({ "points": s.points.len(), "times": s.times });
                self.0 = Some(s);
                Ok(r)
            }
            _ => self.0.as_ref().ok_or("no weather loaded yet")?.ask(q),
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
