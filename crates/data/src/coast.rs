//! Where a flight may make booms: far enough out that every boom lands clear of
//! the coast.
//!
//! The planner follows the booms themselves. At places along the route it works
//! out where the boom would land for this height, weather and direction, at each
//! speed the aircraft passes through, and asks for a margin of water between that
//! and the nearest land. Speeding up and slowing down count, because a boom made
//! just above the speed of sound can land farther away than one made at cruise.
use boom_core::boom::Path;
use boom_core::route::{along, wind_triangle};
use boom_core::sound_speed;
use std::collections::HashMap;

use crate::bend::toward;
use crate::flight::{Craft, Limits, BRAKE, G, HEARD};
use crate::grid::Away;
use crate::session::{Res, Session, CRAFT, PSF};

/// Water kept between a boom and the nearest land, m. The map of land has
/// points 28 km apart, so land can be up to about 20 km closer than it says. A
/// day-old forecast put the nearest boom within 17 km of where a fresh one did
/// 95 times in 100, and within 30 km 98 times (results/margin-check.json).
pub(crate) const MARGIN: f64 = 30_000.0;
/// Beyond this distance from land (m) no boom needs checking: the farthest in
/// results/reach-check.json landed 350 km from the aircraft.
pub(crate) const FAR: f64 = 400_000.0 + MARGIN;
/// Spacing of the places checked along the route, m.
const CELL: f64 = 5_000.0;
/// Mach numbers checked on the way up to the aircraft's top speed.
const LADDER: [f64; 10] = [1.02, 1.05, 1.1, 1.15, 1.2, 1.3, 1.5, 1.8, 2.2, 2.6];

/// The booms made at one place, as places on the ground: the least distance from
/// any of them to land, m. None when no boom reaches the ground.
pub(crate) fn room(away: &Away, pos: (f64, f64), track: f64, lands: &[(f64, f64)]) -> Option<f64> {
    lands.iter().map(|&(ahead, side)| {
        let p = toward(pos, track + side.atan2(ahead).to_degrees(), ahead.hypot(side));
        away.from(p.0, p.1)
    }).min_by(f64::total_cmp)
}

/// Where the booms land that are made at a route point: at the end (`last`) or
/// the start of the leg `i`, flying along that leg.
type Known = HashMap<(usize, bool, usize, usize), Vec<(f64, f64)>>;

impl Session {
    pub(crate) fn lands(&self, leg: usize, last: bool, hour: usize, h: f64, mach: f64) -> Res<Vec<(f64, f64)>> {
        let p = &self.points[leg + last as usize];
        let track = if last { p.course[1] + 180.0 } else { p.course[0] };
        let prof = p.hours.get(hour).ok_or("the forecast does not reach this time")?.as_ref().map_err(Clone::clone)?;
        let z = prof.cruise_height(h).map_err(|e| e.to_string())?;
        let l = prof.at(z);
        let heading = wind_triangle(track, mach * sound_speed(l.t), (l.east, l.north)).ok_or("the wind is too strong to hold this course")?.0;
        Ok(Path::with_step(prof, p.ground.max(prof.base()), z, 100.0).footprint(heading, mach, CRAFT, HEARD * PSF, 5.0))
    }

    /// The parts of the route, m from its start, where booms are allowed. Each is
    /// flown by speeding up from its start and being slow again by its end.
    /// `when` gives the time (s) the aircraft is expected at a place.
    pub(crate) fn stretches(&self, c: &Craft, h: f64, lim: &mut Limits, when: &dyn Fn(f64) -> f64) -> Res<Vec<(f64, f64)>> {
        let Some(away) = lim.set.open.and_then(|k| self.away[k].clone()) else { return Ok(Vec::new()) };
        if c.top <= 1.0 { return Ok(Vec::new()); }
        let mut ladder: Vec<f64> = LADDER.into_iter().filter(|m| *m < c.top - 0.02).collect();
        ladder.push(c.top);
        let n = (self.length() / CELL) as usize + 1;
        let last = self.times.len() - 1;
        let mut known = Known::new();
        // At each place: the lowest step of the ladder from which every faster one is
        // clear, if top speed is; and the speed of sound and ground speed per airspeed.
        let mut need = Vec::with_capacity(n);
        let mut air = Vec::with_capacity(n);
        for j in 0..n {
            let x = j as f64 * CELL;
            let i = self.points.partition_point(|p| p.along <= x).clamp(1, self.points.len() - 1) - 1;
            let (p, q) = (&self.points[i], &self.points[i + 1]);
            let pos = along(p.pos, q.pos, ((x - p.along) / (q.along - p.along)).clamp(0.0, 1.0));
            let land = away.from(pos.0, pos.1);
            if land < MARGIN { need.push(None); air.push((1.0, 1.0)); continue; }
            let hour = lim.hour(when(x)).min(last);
            let a = self.air(x, h, hour)?;
            let v = c.subsonic * a.a;
            air.push((a.a, wind_triangle(a.track, v, a.wind).ok_or("the wind is too strong to hold this course")?.1 / v));
            if land > FAR { need.push(Some(0)); continue; }
            let mut low = None;
            'down: for k in (0..ladder.len()).rev() {
                for end in [false, true] {
                    let key = (i, end, hour, k);
                    if !known.contains_key(&key) { known.insert(key, self.lands(i, end, hour, h, ladder[k])?); }
                    if room(&away, pos, a.track, &known[&key]).is_some_and(|r| r < MARGIN) { break 'down; }
                }
                low = Some(k);
            }
            need.push(low);
        }
        // Whether passing a place at this Mach number or any faster one is clear. Where
        // the aircraft may arrive at a quiet speed above Mach 1, every speed has to be.
        let fits = |j: usize, mach: f64, lim: &mut Limits| -> Res<bool> {
            let Some(k) = need[j] else { return Ok(false) };
            if k == 0 || mach >= ladder[k] { return Ok(true); }
            if mach > 1.0 { return Ok(false); }
            if lim.set.slow { return Ok(true); }
            let x = j as f64 * CELL;
            let i = self.points.partition_point(|p| p.along <= x).clamp(1, self.points.len() - 1) - 1;
            Ok(lim.quiet(i, when(x))? <= 1.0 && lim.quiet(i + 1, when(x))? <= 1.0)
        };
        let power = c.power(h) * G;
        let mut out = Vec::new();
        let mut j = 0;
        while j < n {
            if need[j].is_none() { j += 1; continue; }
            let stop = (j..n).find(|&k| need[k].is_none()).unwrap_or(n) - 1;
            let (mut s, mut e) = (j, stop);
            // Later starts and earlier ends only lower the speed at a place, so a place
            // that fails while speeding up moves the start, and one that fails while
            // slowing down moves the end.
            while s < e {
                let mut bad = None;
                for x in s..=e {
                    let (sound, r) = air[x];
                    let v0 = c.subsonic * sound;
                    let up = (v0.powi(3) + 3.0 * power * (x - s) as f64 * CELL / r).cbrt() / sound;
                    let off = (v0 * v0 + 2.0 * BRAKE * (e - x) as f64 * CELL / r).sqrt() / sound;
                    if !fits(x, up.min(off).min(c.top), lim)? { bad = Some((x, up < off)); break; }
                }
                match bad {
                    None => break,
                    Some((_, true)) => s += 1,
                    Some((x, false)) => e = x.max(1) - 1,
                }
            }
            if s < e { out.push((s as f64 * CELL, e as f64 * CELL)); j = e + 1; } else { j = s.max(j) + 1; }
        }
        Ok(out)
    }
}
