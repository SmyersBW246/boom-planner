//! The website's planner: any route on Earth, using a
//! saved forecast instead of a weather service.
//!
//! The page hands over forecast hours as it downloads them (`add_hour`), then
//! asks questions as JSON. A question that needs an hour not yet loaded is
//! answered with {"need": hour}.
use boom_core::boom::Path;
use boom_core::route::{course, distance, EARTH_R};
use boom_core::{sound_speed, Buffer, Column, Profile};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::grid::{self, Away, Frames, Grid, Hour, Terrain, Upper, US};
use crate::coast::{room, FAR, MARGIN};
use crate::flight::HEARD;
use crate::session::{num, planned, pair, path, settings, Point, Res, Session, CRAFT, PSF};

/// Longest distance between points on a route, m.
const SPACING: f64 = 80_000.0;
pub(crate) const MISSING: &str = "need this forecast hour";

#[derive(Default)]
pub struct Planner {
    pub(crate) terrain: Option<Terrain>,
    /// How far places are from land, and from land where people live. Until
    /// they are loaded, everywhere counts as land.
    away: [Option<Arc<Away>>; 2],
    /// The air above 20 km, downloaded only when a question needs it.
    pub(crate) upper: Option<Upper>,
    /// Weather files loaded, by whole hours after the forecast's first one.
    hours: BTreeMap<usize, Hour>,
    /// How many hours the forecast covers, how many apart its files are, and
    /// when the first one is.
    count: usize,
    every: usize,
    first: i64,
    /// The chosen places, and the route through them.
    stops: Vec<(f64, f64)>,
    pub(crate) route: Option<Session>,
}

impl Planner {
    pub const fn new() -> Self {
        Self { terrain: None, away: [None, None], upper: None, hours: BTreeMap::new(), count: 0, every: 1, first: 0, stops: Vec::new(), route: None }
    }

    pub fn add_terrain(&mut self, b: &[u8]) -> Res<()> {
        self.terrain = Some(Terrain::decode(b)?);
        Ok(())
    }

    /// Distances from land, or with `people` from land where people live.
    pub fn add_away(&mut self, b: &[u8], people: bool) -> Res<()> {
        self.away[people as usize] = Some(Arc::new(Away::decode(b)?));
        Ok(())
    }

    /// Distances (m) from land and from land where people live.
    pub(crate) fn clear(&self, pos: (f64, f64)) -> [f64; 2] {
        [0, 1].map(|k| self.away[k].as_ref().map_or(0.0, |a| a.from(pos.0, pos.1)))
    }

    pub fn add_upper(&mut self, b: &[u8]) -> Res<()> {
        self.upper = Some(Upper::decode(b)?);
        Ok(())
    }

    /// Adds one downloaded hour. Hours must belong to the forecast given in
    /// the last "forecast" question.
    pub fn add_hour(&mut self, b: &[u8]) -> Res<()> {
        let h = Hour::decode(b)?;
        let k = (h.valid - self.first) / 3600;
        if (h.valid - self.first) % (3600 * self.every as i64) != 0 || !(0..self.count as i64).contains(&k)
            || self.hours.values().next().is_some_and(|o| o.grid != h.grid) {
            return Err("this weather file belongs to another forecast".into());
        }
        let k = k as usize;
        self.hours.insert(k, h);
        let mut route = self.route.take();
        if let Some(s) = &mut route {
            for p in s.points.iter_mut().chain(s.direct.iter_mut().flat_map(|d| d.points.iter_mut())) {
                // The hours between this file and its neighbours may now be known too.
                for t in (k + 1).saturating_sub(self.every)..(k + self.every).min(self.count) {
                    p.hours[t] = self.air(t).and_then(|a| a.profile(p.pos.0, p.pos.1));
                }
            }
        }
        self.route = route;
        Ok(())
    }

    /// The weather at an hour, or an error naming the file still needed.
    pub(crate) fn air(&self, hour: usize) -> Res<Frames<'_>> {
        if hour >= self.count { return Err("the forecast does not reach this time".into()); }
        let get = |k: usize| self.hours.get(&k).ok_or_else(|| format!("{MISSING} {k}"));
        let k = hour - hour % self.every;
        let before = get(k)?;
        if k == hour { return Ok(Frames::one(before)); }
        Ok(Frames::between(before, get(k + self.every)?, (hour - k) as f64 / self.every as f64))
    }

    /// The area the loaded weather covers.
    fn grid(&self) -> &'static Grid {
        self.hours.values().next().map_or(&US, |h| h.grid)
    }

    /// Text in, text out. Errors come back as {"error": "..."}.
    pub fn call(&mut self, text: &str) -> String {
        let q = match serde_json::from_str::<Value>(text) {
            Ok(q) => q,
            Err(e) => return json!({ "error": format!("bad question: {e}") }).to_string(),
        };
        match self.handle(&q) {
            Ok(v) => v,
            Err(e) => json!({ "error": e }),
        }
        .to_string()
    }

    fn handle(&mut self, q: &Value) -> Res<Value> {
        match q["op"].as_str() {
            Some("forecast") => {
                self.first = q["first"].as_i64().ok_or("missing first hour")?;
                self.count = num(q, "count")? as usize;
                self.every = q["every"].as_u64().unwrap_or(1) as usize;
                // The last hour has to be a stored one.
                if !(1..=400).contains(&self.count) || !(1..=6).contains(&self.every) || !(self.count - 1).is_multiple_of(self.every) {
                    return Err("bad number of hours".into());
                }
                self.hours.clear();
                self.upper = None;
                self.route = None;
                self.stops.clear();
                Ok(json!({}))
            }
            Some("path") => self.path(q),
            Some("field") => self.field(q),
            Some("compare") => self.compare(q),
            Some("bend") => needs(self.bend(q)),
            Some("beyond") => needs(self.beyond(q)),
            _ => self.ask(q),
        }
    }

    /// Passes a question to the route, turning "not loaded" into {"need": h}.
    fn ask(&self, q: &Value) -> Res<Value> {
        let s = self.route.as_ref().ok_or("no route chosen yet")?;
        let s = if q["shortest"] == true { s.direct.as_deref().unwrap_or(s) } else { s };
        needs(s.ask(q))
    }

    pub(crate) fn stops(&self) -> &[(f64, f64)] {
        &self.stops
    }

    /// The air over a place, and the highest ground near it.
    pub(crate) fn weather(&self, hour: usize, pos: (f64, f64)) -> Res<(Profile, f64)> {
        Ok((self.air(hour)?.profile(pos.0, pos.1)?, highest(self.terrain.as_ref().ok_or("terrain is not loaded")?, pos, SPACING / 2.0)))
    }

    /// Sets the route: two to six places as [latitude, longitude], and for each
    /// leg the turning points on the way, if the path is not the shortest.
    fn path(&mut self, q: &Value) -> Res<Value> {
        let stops: Vec<(f64, f64)> =
            q["stops"].as_array().ok_or("no route given")?.iter().map(pair).collect::<Res<_>>()?;
        if !(2..=6).contains(&stops.len()) {
            return Err("a route needs two to six places".into());
        }
        if stops.windows(2).any(|w| distance(w[0], w[1]) < 50_000.0) {
            return Err("two places on the route are less than 50 km apart".into());
        }
        let mut bends: Vec<Vec<(f64, f64)>> = Vec::new();
        if let Some(legs) = q["bends"].as_array() {
            for l in legs {
                bends.push(l.as_array().ok_or("bad turning points")?.iter().map(pair).collect::<Res<_>>()?);
            }
            if bends.len() != stops.len() - 1 || bends.iter().any(|l| l.len() > 8) {
                return Err("bad turning points".into());
            }
        }
        let mut s = self.build(&stops, &bends, 0..self.count)?;
        if bends.iter().any(|l| !l.is_empty()) {
            let d = self.build(&stops, &[], 0..self.count)?;
            // Turning points far off the way would not be a sensible flight.
            if s.length() > 1.3 * d.length() { return Err("bad turning points".into()); }
            s.direct = Some(Box::new(d));
        }
        let line = |s: &Session| -> Vec<Value> { s.points.iter().map(|p| json!([p.pos.0, p.pos.1, p.ground])).collect() };
        // Farthest a turning point sits from the shortest path.
        let aside = stops.windows(2).zip(&bends).flat_map(|(w, l)| l.iter().map(|p| {
            let off = (course(w[0], *p) - course(w[0], w[1])).to_radians();
            ((distance(w[0], *p) / EARTH_R).sin() * off.sin()).asin().abs() * EARTH_R / 1000.0
        })).fold(0.0, f64::max);
        let out = json!({ "points": line(&s), "km": s.length() / 1000.0, "hours": self.count,
            "shortest": s.direct.as_deref().map(line), "aside_km": aside });
        self.route = Some(s);
        self.stops = stops;
        Ok(out)
    }

    /// A route through places and turning points, with the weather for some hours.
    pub(crate) fn build(&self, places: &[(f64, f64)], bends: &[Vec<(f64, f64)>], hours: std::ops::Range<usize>) -> Res<Session> {
        let mut stops = vec![places[0]];
        for (k, p) in places[1..].iter().enumerate() {
            stops.extend(bends.get(k).into_iter().flatten());
            stops.push(*p);
        }
        if stops.windows(2).any(|w| distance(w[0], w[1]) < 20_000.0) { return Err("bad turning points".into()); }
        let terrain = self.terrain.as_ref().ok_or("terrain is not loaded")?;
        let longest = stops.windows(2).map(|w| distance(w[0], w[1])).fold(0.0, f64::max);
        let n = (longest / SPACING).ceil() as usize + 1;
        let half = longest / (n - 1) as f64 / 2.0;
        let mut points = Vec::new();
        for (pos, along, course) in path(&stops, n) {
            // Before any hour is loaded, the area is not known yet.
            if !self.hours.is_empty() && self.grid().spot(pos.0, pos.1).is_none() {
                return Err("this route leaves the area of the forecast that is loaded".into());
            }
            let hours = (0..self.count)
                .map(|k| match self.air(k) {
                    Ok(a) if hours.contains(&k) => a.profile(pos.0, pos.1),
                    Err(e) => Err(e),
                    _ => Err("outside the hours looked at".into()),
                })
                .collect();
            points.push(Point { pos, along, course, ground: highest(terrain, pos, half), clear: self.clear(pos), hours });
        }
        let times = (0..self.count).map(|k| grid::stamp(self.first + 3600 * k as i64)).collect();
        Ok(Session { points, times, direct: None, away: self.away.clone() })
    }

    /// The limit at every grid point for one altitude and direction of flight.
    /// Rows run from north to south; null where the forecast cannot answer and
    /// -1 far out where booms are allowed, so nothing limits the speed. `room` is how
    /// far from land, km, the booms made there at top speed would stay.
    fn field(&self, q: &Value) -> Res<Value> {
        let s = settings(q)?;
        let (hour, heading) = (num(q, "hour")? as usize, num(q, "heading")?);
        let h = match self.air(hour) { Ok(h) => h, e => return needs(e.map(|_| Value::Null)) };
        let terrain = self.terrain.as_ref().ok_or("terrain is not loaded")?;
        let g = h.grid();
        // Only the places the page shows: [latitude, longitude, km around it].
        let near = match q["near"].as_array().map(Vec::as_slice) {
            None => None,
            Some([a, b, km]) => Some((a.as_f64().ok_or("bad place")?, b.as_f64().ok_or("bad place")?, km.as_f64().ok_or("bad distance")? * 1000.0)),
            _ => return Err("the part of the map needs a place and a distance".into()),
        };
        // The aircraft's top speed, and how far places are from land.
        let top = q["top_mach"].as_f64().filter(|m| (1.0..=3.0).contains(m));
        let sea = s.open.and_then(|k| Some((k, top?, self.away[k].as_deref()?)));
        let clear = |pos: (f64, f64)| -> Option<f64> {
            let (k, top, away) = sea?;
            let land = self.clear(pos)[k];
            if !(MARGIN..=FAR).contains(&land) { return Some(land); }
            let p = h.profile(pos.0, pos.1).ok()?;
            let z = p.cruise_height(s.altitude).ok()?;
            let l = p.at(z);
            let track = wind_track(heading, top * sound_speed(l.t), (l.east, l.north));
            let lands = Path::with_step(&p, p.base(), z, 200.0).footprint(heading, top, CRAFT, HEARD * PSF, 12.0);
            Some(room(away, pos, track, &lands).map_or(land, |r| r.min(land)))
        };
        let mut rooms = Vec::new();
        let mut out = Vec::with_capacity(g.cells());
        for r in 0..g.rows {
            for c in 0..g.cols {
                let pos = g.place(r, c);
                if near.is_some_and(|(a, b, d)| distance((a, b), pos) > d) { out.push(None); rooms.push(None); continue; }
                let far = clear(pos).map(|r| r / 1000.0);
                rooms.push(far.map(f64::round));
                // Near land the quiet limit is still wanted, for the places between here and the coast.
                let land = sea.map_or(0.0, |(k, ..)| self.clear(pos)[k]);
                if land >= 200_000.0 && far.is_some_and(|r| r * 1000.0 >= MARGIN) { out.push(Some(-1.0)); continue; }
                if s.slow { out.push(None); continue; }
                let one = || -> Option<f64> {
                    let p = h.profile(pos.0, pos.1).ok()?;
                    let ground = highest(terrain, pos, 56_000.0 * g.step).max(p.base());
                    let col = Column::with_step(&p, ground, p.cruise_height(s.altitude).ok()?, s.step).ok()?;
                    planned(&col.limit(heading, s.buffer), s.care(hour))
                };
                out.push(one().map(|m| (m * 1e4).round() / 1e4));
            }
        }
        Ok(json!({ "rows": g.rows, "cols": g.cols, "north": g.north, "west": g.west,
            "step": g.step, "time": grid::stamp(h.valid()), "mach": out,
            "room": sea.map(|_| rooms), "margin_km": MARGIN / 1000.0 }))
    }

    /// Flight time for one departure at several altitudes.
    fn compare(&self, q: &Value) -> Res<Value> {
        let mut rows = Vec::new();
        for ft in q["altitudes"].as_array().ok_or("no altitudes")? {
            let mut one = q.clone();
            one["op"] = json!("flight");
            // A bend suits one departure and altitude, so the comparison is always on the shortest path.
            one["shortest"] = json!(true);
            one["alt_ft"] = ft.clone();
            // An altitude that cannot be flown is left blank, not hidden.
            rows.push(match self.ask(&one) {
                Ok(r) if r["need"].is_number() => return Ok(r),
                Ok(r) => json!({ "alt_ft": ft, "minutes": r["minutes"], "minutes_airliner": r["minutes_airliner"],
                    "supersonic_share": r["supersonic_share"],
                    "holds": r["fuel"]["holds"], "enough": r["fuel"]["enough"] }),
                Err(e) => json!({ "alt_ft": ft, "why": e }),
            });
        }
        Ok(json!({ "rows": rows }))
    }

    /// Used by checks: the limit at one place straight from the grid.
    pub fn limit_at(&self, hour: usize, pos: (f64, f64), heading: f64, altitude: f64, buffer: Buffer) -> Res<f64> {
        let p = self.air(hour)?.profile(pos.0, pos.1)?;
        let cruise = p.cruise_height(altitude).map_err(|e| e.to_string())?;
        let c = Column::new(&p, p.base(), cruise).map_err(|e| e.to_string())?;
        c.limit(heading, buffer).mach_buffered.ok_or("no limit".into())
    }
}

/// Turns "not loaded" into {"need": h}, so the page can fetch that hour and ask again.
fn needs(r: Res<Value>) -> Res<Value> {
    match r {
        Err(e) if e.contains(MISSING) => {
            let hour = e.rsplit(' ').next().and_then(|n| n.parse::<usize>().ok());
            Ok(json!({ "need": hour.ok_or(e)? }))
        }
        r => r,
    }
}

/// The direction moved over the ground, degrees, with the nose on a heading.
fn wind_track(heading: f64, tas: f64, wind: (f64, f64)) -> f64 {
    let (s, c) = heading.to_radians().sin_cos();
    (tas * s + wind.0).atan2(tas * c + wind.1).to_degrees()
}

/// Highest ground within a box reaching `half` metres each way. Raising the
/// ground can only lower the limit, so taking the highest is the safe side.
fn highest(t: &Terrain, pos: (f64, f64), half: f64) -> f64 {
    let d = (half / EARTH_R).to_degrees();
    t.highest(pos.0, pos.1, d, (d / pos.0.to_radians().cos().max(1e-6)).min(180.0))
}
