//! Finds a faster quiet path by bending the route sideways around bad winds.
//!
//! First a search over a grid of places either side of the shortest path, which
//! is quick and rough. Then the path is reduced to a few turning points, and
//! each is moved while the full flight, worked out as for any other route, gets
//! shorter. The answer is therefore never slower than the shortest path, but it
//! is the best one found, not proven to be the best there is.
use boom_core::route::{along, course, distance, wind_triangle, EARTH_R};
use boom_core::{sound_speed, Column, Profile};
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::flight::Craft;
use crate::planner::{Planner, MISSING};
use crate::session::{num, planned, settings, Res, Settings};

/// Distance between stages along the path, and between places across it, m.
const STAGE: f64 = 100_000.0;
const ACROSS: f64 = 25_000.0;
/// Farthest from the shortest path, m, and as a share of the leg.
const WIDEST: f64 = 600_000.0;
const SHARE: f64 = 0.2;
/// Time lost each time the aircraft speeds up or slows down through Mach 1, s.
const CHANGE: f64 = 60.0;
/// One turning point for each this far, m, and the most on a leg.
const EACH: f64 = 450_000.0;
const MOST: usize = 8;
/// Sharpest turn allowed, degrees.
const TURN: f64 = 30.0;
/// A smaller gain than this is not worth a different path, minutes.
const GAIN: f64 = 1.0;

type Pos = (f64, f64);

/// The place a distance (m) from another along a bearing (degrees).
pub(crate) fn toward(p: Pos, bearing: f64, d: f64) -> Pos {
    let (lat, lon, b, r) = (p.0.to_radians(), p.1.to_radians(), bearing.to_radians(), d / EARTH_R);
    let to = (lat.sin() * r.cos() + lat.cos() * r.sin() * b.cos()).asin();
    let east = (b.sin() * r.sin() * lat.cos()).atan2(r.cos() - lat.sin() * to.sin());
    (to.to_degrees(), (lon + east).to_degrees())
}

/// The place a share `f` of the way from a to b, moved `side` m to the right.
fn beside(a: Pos, b: Pos, f: f64, side: f64) -> Pos {
    let p = along(a, b, f);
    if side == 0.0 { return p; }
    let ahead = if f < 0.5 { course(p, b) } else { course(p, a) + 180.0 };
    toward(p, ahead + 90.0, side)
}
/// Degrees from one course to another, to the right positive.
fn bend(from: f64, to: f64) -> f64 { (to - from + 540.0).rem_euclid(360.0) - 180.0 }

/// Distance from land (m) at which the rough search takes full speed to be allowed.
/// The real flight, which follows the booms, then decides.
const OPEN: f64 = 100_000.0;

struct Node { open: bool, col: Column, sound: f64, wind: (f64, f64) }

/// Speeds at places on the search grid, worked out when needed.
struct Field<'a> {
    planner: &'a Planner, set: &'a Settings, depart: f64,
    known: HashMap<(usize, i32, usize), Option<Node>>,
}

impl Field<'_> {
    /// The weather at a grid place, or None where it cannot be flown.
    fn node(&mut self, key: (usize, i32), pos: Pos, t: f64) -> Res<(usize, i32, usize)> {
        let hour = (self.depart + t / 3600.0).round() as usize;
        let k = (key.0, key.1, hour);
        if !self.known.contains_key(&k) {
            let n = match self.planner.weather(hour, pos) {
                Ok((prof, ground)) => self.look(&prof, ground, pos),
                Err(e) if e.contains(MISSING) => return Err(e),
                Err(_) => None,
            };
            self.known.insert(k, n);
        }
        Ok(k)
    }
    fn look(&self, prof: &Profile, ground: f64, pos: Pos) -> Option<Node> {
        let cruise = prof.cruise_height(self.set.altitude).ok()?;
        let l = prof.at(cruise);
        let col = Column::with_step(prof, ground.max(prof.base()), cruise, self.set.step).ok()?;
        Some(Node { open: self.set.open.is_some_and(|k| self.planner.clear(pos)[k] >= OPEN), col, sound: sound_speed(l.t), wind: (l.east, l.north) })
    }
    /// Seconds from one place to the next, and whether that is above Mach 1.
    fn time(&self, a: (usize, i32, usize), b: (usize, i32, usize), track: f64, d: f64) -> Option<(f64, bool)> {
        let ends = [self.known[&a].as_ref()?, self.known[&b].as_ref()?];
        let mut mach = self.set.top;
        for (n, hour) in ends.iter().zip([a.2, b.2]) {
            let (mut heading, mut m) = (track, 0.0);
            for _ in 0..2 {
                m = if n.open { self.set.top } else { planned(&n.col.limit(heading, self.set.buffer), self.set.care(hour)).unwrap_or(0.0).min(self.set.top) };
                heading = wind_triangle(track, m.max(self.set.subsonic) * n.sound, n.wind)?.0;
            }
            mach = mach.min(m);
        }
        let fast = mach > 1.0;
        let flown = if fast { mach } else { self.set.subsonic };
        let gs = ends.iter().map(|n| wind_triangle(track, flown * n.sound, n.wind).map(|w| w.1)).sum::<Option<f64>>()? / 2.0;
        (gs > 30.0).then(|| (d / gs, fast))
    }
}

/// The quickest way across the grid for one leg: metres to the right of the
/// shortest path at each stage, and the time it takes.
fn search(f: &mut Field, leg: usize, a: Pos, b: Pos, start: f64) -> Res<Option<(Vec<f64>, f64)>> {
    let d = distance(a, b);
    let n = (d / STAGE).round().max(2.0) as usize;
    let wide = ((d * SHARE).min(WIDEST) / ACROSS) as i32;
    // For each place and either side of Mach 1: arrival time, and where it came from.
    type Way = HashMap<(i32, bool), (f64, (i32, bool))>;
    let mut ways: Vec<Way> = vec![HashMap::from([((0, false), (start, (0, false)))])];
    for k in 1..=n {
        let mut next = Way::new();
        // In a fixed order, so equal times always give the same path.
        let mut from: Vec<_> = ways[k - 1].iter().map(|(s, w)| (*s, w.0)).collect();
        from.sort_by(|x, y| x.0.cmp(&y.0));
        for ((j, was), t) in from {
            let here = beside(a, b, (k - 1) as f64 / n as f64, j as f64 * ACROSS);
            for step in -2..=2 {
                let to = j + step;
                if to.abs() > wide.min(2 * (n - k) as i32) { continue; }
                let there = beside(a, b, k as f64 / n as f64, to as f64 * ACROSS);
                let x = f.node((leg * 1000 + k - 1, j), here, t)?;
                let y = f.node((leg * 1000 + k, to), there, t + STAGE / 300.0)?;
                let Some((dt, fast)) = f.time(x, y, course(here, there), distance(here, there)) else { continue };
                let arrive = t + dt + if fast != was { CHANGE } else { 0.0 };
                let w = next.entry((to, fast)).or_insert((f64::INFINITY, (0, false)));
                if arrive < w.0 { *w = (arrive, (j, was)); }
            }
        }
        if next.is_empty() { return Ok(None); }
        ways.push(next);
    }
    let Some(mut at) = [(0, false), (0, true)].into_iter().filter(|s| ways[n].contains_key(s))
        .min_by(|x, y| ways[n][x].0.total_cmp(&ways[n][y].0)) else { return Ok(None) };
    let end = ways[n][&at].0;
    let mut sides = vec![0.0; n + 1];
    for k in (1..=n).rev() {
        sides[k] = at.0 as f64 * ACROSS;
        at = ways[k][&at].1;
    }
    Ok(Some((sides, end)))
}

/// Turning points for a leg, evenly spaced, from metres to the right of the shortest path.
fn places(a: Pos, b: Pos, sides: &[f64]) -> Vec<Pos> {
    // A leg flown straight needs no turning points.
    if sides.iter().all(|s| *s == 0.0) { return Vec::new(); }
    let n = sides.len() + 1;
    sides.iter().enumerate().map(|(k, s)| beside(a, b, (k + 1) as f64 / n as f64, *s)).collect()
}

fn sharpest(stops: &[Pos], sides: &[Vec<f64>]) -> f64 {
    stops.windows(2).zip(sides).map(|(w, s)| {
        let mut all = vec![w[0]];
        all.extend(places(w[0], w[1], s));
        all.push(w[1]);
        all.windows(3).map(|p| bend(course(p[1], p[0]) + 180.0, course(p[1], p[2])).abs()).fold(0.0, f64::max)
    }).fold(0.0, f64::max)
}

impl Planner {
    /// A faster path between the chosen places, if one is found.
    pub(crate) fn bend(&self, q: &Value) -> Res<Value> {
        let stops = self.stops();
        if stops.len() < 2 { return Err("no route chosen yet".into()); }
        let craft = Craft::read(&q["craft"])?;
        let mut set = settings(q)?;
        (set.top, set.subsonic) = (craft.top, craft.subsonic);
        let depart = num(q, "hour")?.max(0.0);
        // The shortest path has to be flyable, so its error is the answer when it is not.
        let direct = self.build(stops, &[], 0..usize::MAX)?.score(q)?;
        // A better path takes no longer, so these are all the forecast hours it can need.
        let hours = depart as usize..(depart + direct.0 / 60.0) as usize + 3;

        // The real flight along a path: minutes, and whether the engines and fuel allow it.
        let fly = |sides: &[Vec<f64>]| -> Res<Option<(f64, bool)>> {
            if sharpest(stops, sides) > TURN { return Ok(None); }
            let bends: Vec<Vec<Pos>> = stops.windows(2).zip(sides).map(|(w, s)| places(w[0], w[1], s)).collect();
            match self.build(stops, &bends, hours.clone()).and_then(|s| s.score(q)) {
                Ok(v) => Ok(Some(v)),
                Err(e) if e.contains(MISSING) => Err(e),
                Err(_) => Ok(None),
            }
        };
        let counts: Vec<usize> = stops.windows(2)
            .map(|w| { let d = distance(w[0], w[1]); if d < 400_000.0 { 0 } else { ((d / EACH).round() as usize).clamp(1, MOST) } }).collect();
        let straight: Vec<Vec<f64>> = counts.iter().map(|n| vec![0.0; *n]).collect();
        // A path the aircraft can fly beats one it cannot, then the faster one.
        let better = |x: (f64, bool), y: (f64, bool)| if x.1 != y.1 { x.1 } else { x.0 < y.0 - 1e-6 };

        let mut field = Field { planner: self, set: &set, depart, known: HashMap::new() };
        let (mut rough, mut t) = (straight.clone(), 0.0);
        for (leg, w) in stops.windows(2).enumerate() {
            let Some((all, end)) = search(&mut field, leg, w[0], w[1], t)? else { continue };
            t = end;
            let n = counts[leg];
            // Each turning point takes the average of the stages around it.
            for k in 0..n {
                let mid = (k + 1) as f64 / (n + 1) as f64 * (all.len() - 1) as f64;
                let near: Vec<f64> = (0..all.len()).filter(|i| (*i as f64 - mid).abs() <= 1.5).map(|i| all[i]).collect();
                rough[leg][k] = near.iter().sum::<f64>() / near.len() as f64;
            }
        }
        let mut best = (straight.clone(), direct);
        for share in [1.0, 0.5] {
            let try_it: Vec<Vec<f64>> = rough.iter().map(|l| l.iter().map(|s| s * share).collect()).collect();
            if let Some(v) = fly(&try_it)? { if better(v, best.1) { best = (try_it, v); } }
        }
        for size in [80_000.0, 40_000.0, 20_000.0] {
            for _ in 0..2 {
                let before = best.1;
                for leg in 0..counts.len() {
                    for k in 0..counts[leg] {
                        for way in [size, -size] {
                            let mut next = best.0.clone();
                            next[leg][k] += way;
                            if next[leg][k].abs() > WIDEST.min(SHARE * distance(stops[leg], stops[leg + 1])) { continue; }
                            if let Some(v) = fly(&next)? { if better(v, best.1) { best = (next, v); break; } }
                        }
                    }
                }
                if !better(best.1, before) { break; }
            }
        }
        let (sides, (minutes, ok)) = best;
        if direct.1 == ok && direct.0 - minutes < GAIN {
            return Ok(json!({ "bends": null, "minutes": direct.0, "minutes_direct": direct.0, "flyable": direct.1 }));
        }
        // Rounded as the page will send them back.
        let round = |v: f64| (v * 1e3).round() / 1e3;
        let bends: Vec<Vec<Pos>> = stops.windows(2).zip(&sides)
            .map(|(w, s)| places(w[0], w[1], s).into_iter().map(|p| (round(p.0), round(p.1))).collect()).collect();
        let made = self.build(stops, &bends, hours)?;
        let minutes = made.score(q)?.0;
        Ok(json!({
            "bends": bends.iter().map(|l| l.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "minutes": minutes, "minutes_direct": direct.0, "flyable": ok, "flyable_direct": direct.1,
            "km": made.length() / 1000.0,
            "sharpest_turn": sharpest(stops, &sides),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_sit_beside_the_shortest_path() {
        let (a, b) = ((40.64, -73.78), (33.94, -118.4));
        for f in [0.1, 0.3, 0.5, 0.7, 0.9] {
            let p = along(a, b, f);
            for side in [-200_000.0, 150_000.0] {
                let q = beside(a, b, f, side);
                assert!((distance(p, q) - f64::abs(side)).abs() < 1.0);
                // At right angles to the path, on the side asked for.
                let ahead = course(along(a, b, f - 1e-4), along(a, b, f + 1e-4));
                assert!((bend(ahead, course(p, q)) - 90.0 * side.signum()).abs() < 0.2, "{f} {side}");
            }
        }
    }
    #[test]
    fn a_straight_leg_has_no_turning_points() {
        assert!(places((40.0, -100.0), (41.0, -90.0), &[0.0, 0.0]).is_empty());
    }
}
