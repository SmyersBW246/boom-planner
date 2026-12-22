//! A whole flight from takeoff to landing: climb below the speed of sound,
//! speed up at the cruise altitude where a quiet limit exists, slow down
//! before the descent, and land.
//!
//! The climb is an energy balance. One number, the climb rate at sea level,
//! sets the spare power, which shrinks with height. That power either lifts
//! the aircraft or speeds it up. It is an estimate, not a performance model.
use boom_core::atmosphere::{standard, standard_height};
use boom_core::route::{along, wind_triangle};
use boom_core::{sound_speed, Limit, FT, KT};
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::coast::{room, FAR, MARGIN};
use crate::fuel::{Moment, Plane};
use crate::session::{limit_json, num, planned, settings, Res, Session, Settings};

/// Seconds between steps.
const DT: f64 = 5.0;
pub(crate) const G: f64 = 9.806_65;
/// Highest airspeed below 10,000 ft (14 CFR 91.117), and the airspeed assumed above it.
const LOW: f64 = 250.0 * KT;
const HIGH: f64 = 300.0 * KT;
const TEN: f64 = 10_000.0 * FT;
/// Descent of 1,000 ft for every 3 nautical miles, as a slope.
const SLOPE: f64 = 1000.0 * FT / (3.0 * 1852.0);
/// Slowing down, m/s², about one knot a second.
pub(crate) const BRAKE: f64 = 0.5;
/// Climb rate left at the ceiling, m/s (500 ft/min).
const SPARE: f64 = 500.0 * FT / 60.0;
/// The aircraft only goes supersonic when it can stay so for this far, m.
const WORTH: f64 = 200_000.0;

/// The weakest boom worth keeping off the coast, lb/ft²: the limit the FAA
/// proposed in 2026. How far apart a flight's booms are checked, m.
pub(crate) const HEARD: f64 = 0.11;
const LOOK: f64 = 40_000.0;

/// Phases flown level at a held speed: subsonic and supersonic cruise.
const STEADY: [usize; 2] = [2, 4];
pub(crate) const PHASES: [&str; 8] =
    ["takeoff", "climb", "subsonic", "accelerate", "supersonic", "slow", "descent", "landing"];

#[derive(Clone, Copy)]
pub(crate) struct Craft {
    /// Fastest Mach number, and the one flown where no quiet supersonic speed exists.
    pub(crate) top: f64,
    pub(crate) subsonic: f64,
    ceiling: f64,
    takeoff: f64,
    landing: f64,
    /// Climb rate at sea level, m/s.
    climb: f64,
}

/// The ordinary airliner every flight is compared with, at 37,000 ft.
const AIRLINER: Craft = Craft {
    top: 0.85, subsonic: 0.85, ceiling: 43_000.0 * FT,
    takeoff: 155.0 * KT, landing: 140.0 * KT, climb: 3_000.0 * FT / 60.0,
};
const AIRLINER_CRUISE: f64 = 37_000.0 * FT;

impl Craft {
    pub(crate) fn read(q: &Value) -> Res<Self> {
        let get = |k: &str, lo: f64, hi: f64| -> Res<f64> {
            let v = num(q, k)?;
            if (lo..=hi).contains(&v) { Ok(v) } else { Err(format!("{k} must be between {lo} and {hi}")) }
        };
        let top = get("top_mach", 0.5, 3.0)?;
        Ok(Self {
            top,
            subsonic: get("subsonic", 0.5, 0.98)?.min(top),
            ceiling: get("ceiling_ft", 25_000.0, 70_000.0)? * FT,
            takeoff: get("takeoff_kt", 80.0, 250.0)? * KT,
            landing: get("landing_kt", 80.0, 250.0)? * KT,
            climb: get("climb_fpm", 1_000.0, 30_000.0)? * FT / 60.0,
        })
    }
    /// Spare climb rate at a pressure altitude, m/s.
    pub(crate) fn power(&self, h: f64) -> f64 {
        let f = (h / self.ceiling).clamp(0.0, 1.0);
        self.climb.max(SPARE) * (1.0 - f) + SPARE * f
    }
}

/// Mach number for a calibrated airspeed (m/s) at a pressure altitude (m).
pub fn mach_of(cas: f64, h: f64) -> f64 {
    let sea = standard(0.0);
    let q = (1.0 + 0.2 * (cas / sound_speed(sea.t)).powi(2)).powf(3.5) - 1.0;
    (5.0 * ((q * sea.p / standard(h).p + 1.0).powf(2.0 / 7.0) - 1.0)).sqrt()
}

/// Calibrated airspeed (m/s) for a Mach number at a pressure altitude, below Mach 1.
fn cas_of(mach: f64, h: f64) -> f64 {
    let sea = standard(0.0);
    let q = ((1.0 + 0.2 * mach * mach).powf(3.5) - 1.0) * standard(h).p / sea.p;
    sound_speed(sea.t) * (5.0 * ((q + 1.0).powf(2.0 / 7.0) - 1.0)).sqrt()
}

pub(crate) struct Air { pub(crate) a: f64, pub(crate) wind: (f64, f64), pub(crate) track: f64 }

/// The limit at the cruise altitude over each route point, worked out when needed,
/// and the stretches of the route (m) where booms are allowed.
pub(crate) struct Limits<'a> {
    s: &'a Session,
    pub(crate) set: &'a Settings,
    depart: f64,
    known: HashMap<(usize, usize), (Limit, f64)>,
    runs: Vec<(f64, f64)>,
}

impl<'a> Limits<'a> {
    fn new(s: &'a Session, set: &'a Settings, depart: f64) -> Self {
        Self { s, set, depart, known: HashMap::new(), runs: Vec::new() }
    }
    fn open(&self, i: usize) -> bool {
        let x = self.s.points[i].along;
        self.runs.iter().any(|r| r.0 <= x && x <= r.1)
    }
    /// The first place from x on where booms are not allowed.
    fn shut(&self, x: f64) -> f64 { self.runs.iter().find(|r| r.0 <= x && x < r.1).map_or(x, |r| r.1) }
    pub(crate) fn hour(&self, t: f64) -> usize { (self.depart + t / 3600.0).round() as usize }
    fn at(&mut self, i: usize, t: f64) -> Res<(Limit, f64)> {
        let key = (i, self.hour(t));
        if let Some(l) = self.known.get(&key) { return Ok(*l); }
        let (prof, c) = self.s.column(i, key.1, self.set.altitude, self.set.step)?;
        let l = self.s.pass(&c, prof, i, false, self.set, self.set.care(key.1), None)?.0;
        self.known.insert(key, (l, c.ground));
        Ok((l, c.ground))
    }
    /// The fastest quiet speed at a route point, 0 where there is none.
    pub(crate) fn quiet(&mut self, i: usize, t: f64) -> Res<f64> {
        Ok(planned(&self.at(i, t)?.0, self.set.care(self.hour(t))).unwrap_or(0.0))
    }
}

fn plan(plane: &Plane, steps: &[Step]) -> Value {
    let path: Vec<_> = steps.iter().map(|s| Moment { t: s.t, h: s.h, mach: s.mach }).collect();
    plane.plan(&path, &steps.iter().map(|s| s.phase).collect::<Vec<_>>(), &PHASES, &STEADY)
}

struct Step { t: f64, x: f64, h: f64, mach: f64, cas: f64, gs: f64, phase: usize }

/// The value at x in a list of (x, value) in order.
fn read(list: &[(f64, f64)], x: f64) -> f64 {
    let i = list.partition_point(|p| p.0 <= x).clamp(1, list.len() - 1);
    let (a, b) = (list[i - 1], list[i]);
    a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0).max(1e-9)).clamp(0.0, 1.0)
}

impl Session {
    /// Speed of sound, wind and course at a place between two route points.
    pub(crate) fn air(&self, x: f64, h: f64, hour: usize) -> Res<Air> {
        let n = self.points.len();
        let i = self.points.partition_point(|p| p.along <= x).clamp(1, n - 1) - 1;
        let (p, q) = (&self.points[i], &self.points[i + 1]);
        let f = ((x - p.along) / (q.along - p.along)).clamp(0.0, 1.0);
        let one = |p: &crate::session::Point| -> Res<(f64, f64, f64)> {
            let prof = p.hours.get(hour).ok_or("the forecast does not reach this time")?.as_ref().map_err(Clone::clone)?;
            // Near the ground the pressure altitude can fall just below the lowest level.
            let l = prof.at(prof.cruise_height(h).unwrap_or(prof.base()));
            Ok((l.t, l.east, l.north))
        };
        let (a, b) = (one(p)?, one(q)?);
        let mix = |a: f64, b: f64| a + (b - a) * f;
        let turn = (q.course[0] - p.course[0] + 540.0).rem_euclid(360.0) - 180.0;
        // A bend in the route belongs to the point it happens at.
        let track = if turn.abs() < 5.0 { p.course[0] + f * turn } else { p.course[0] };
        Ok(Air { a: sound_speed(mix(a.0, b.0)), wind: (mix(a.1, b.1), mix(a.2, b.2)), track })
    }

    /// Pressure altitude of the airport at a route point.
    fn field_height(&self, i: usize, hour: usize, known: Option<f64>) -> Res<f64> {
        let prof = self.points[i].hours.get(hour).ok_or("the forecast does not reach this time")?.as_ref().map_err(Clone::clone)?;
        Ok(standard_height(prof.at(prof.base()).p) + known.map_or(0.0, |k| k - prof.base()))
    }

    /// `march`, having first found where booms are allowed. That depends on the weather
    /// at the time, so it is worked out again once the times are known.
    fn go(&self, c: &Craft, cruise: f64, fields: [Option<f64>; 2], lim: &mut Limits) -> Res<Vec<Step>> {
        lim.runs.clear();
        if c.top <= 1.0 || lim.set.open.is_none() { return self.march(c, cruise, fields, lim); }
        let mut guess = vec![(0.0, 0.0)];
        for w in self.points.windows(2) {
            let fast = lim.set.open.is_some_and(|k| w[0].clear[k].min(w[1].clear[k]) > 100_000.0);
            let v = 295.0 * if fast { c.top } else { c.subsonic };
            guess.push((w[1].along, guess[guess.len() - 1].1 + (w[1].along - w[0].along) / v));
        }
        lim.runs = self.stretches(c, cruise, lim, &|x| read(&guess, x))?;
        let steps = self.march(c, cruise, fields, lim)?;
        let times: Vec<_> = steps.iter().map(|s| (s.x, s.t)).collect();
        let runs = self.stretches(c, cruise, lim, &|x| read(&times, x))?;
        if runs == lim.runs { return Ok(steps); }
        lim.runs = runs;
        self.march(c, cruise, fields, lim)
    }

    fn march(&self, c: &Craft, cruise: f64, fields: [Option<f64>; 2], lim: &mut Limits) -> Res<Vec<Step>> {
        let n = self.points.len();
        let total = self.points[n - 1].along;
        let pace = 0.8 * 340.0; // only to guess the landing hour for the airport's pressure
        let field = self.field_height(n - 1, lim.hour(total / pace).min(self.times.len() - 1), fields[1])?;
        let (mut t, mut x, mut h) = (0.0, 0.0, self.field_height(0, lim.hour(0.0), fields[0])?);
        let mut v = mach_of(c.takeoff, h) * self.air(0.0, h, lim.hour(0.0))?.a;
        let (mut out, mut down, mut fast, mut settled) = (Vec::<Step>::new(), false, false, false);
        let mut level = false;
        while x < total {
            if out.len() > 20_000 { return Err("this flight could not be worked out".into()); }
            let hour = lim.hour(t);
            let air = self.air(x, h, hour)?;
            let gs = wind_triangle(air.track, v, air.wind).ok_or("the wind is too strong to hold this course")?.1;
            if gs < 30.0 { return Err("the wind is too strong to hold this course".into()); }
            let left = total - x;
            let top = left - (h - field).max(0.0) / SLOPE; // distance to the start of the descent
            down |= top <= 0.0;
            let mut phase;
            let (dh, dv);
            if down {
                dh = (field + (left - gs * DT).max(0.0) * SLOPE - h).min(0.0);
                let next = h + dh;
                // Down to 250 knots shortly before 10,000 ft, then to landing speed over the last 3,000 ft.
                let low = ((next - field) / (3_000.0 * FT)).clamp(0.0, 1.0);
                let ramp = ((next - TEN - 1_000.0 * FT) / (3_000.0 * FT)).clamp(0.0, 1.0);
                let cas = (LOW + (HIGH - LOW) * ramp).min(c.landing + (HIGH - c.landing) * low);
                let want = mach_of(cas, next).min(c.subsonic) * air.a;
                dv = (want - v).clamp(-1.5 * BRAKE * DT, BRAKE * DT);
                phase = if h > TEN { 6 } else { 7 };
            } else if h < cruise && !level {
                let plan = |h: f64| mach_of(if h < TEN { LOW } else { HIGH }, h).min(c.subsonic) * air.a;
                let (want, power) = (plan(h), c.power(h));
                if v < want - 0.5 {
                    dv = (0.5 * power * G / v * DT).min(want - v);
                    dh = 0.5 * power * DT;
                } else {
                    // Holding an airspeed while climbing also takes power, since the true speed grows.
                    let grow = if h < TEN && h + 200.0 >= TEN { 0.0 } else { (plan(h + 100.0) - want) / 100.0 };
                    dh = power * DT / (1.0 + v / G * grow).max(0.5);
                    dv = plan(h + if h < TEN { dh.min(TEN - h - 0.01).max(0.0) } else { dh }) - v;
                }
                phase = if h < TEN { 0 } else { 1 };
            } else {
                level = true;
                h = cruise;
                // The air a little ahead, or in a forecast hour about to start, may be colder, which
                // raises the Mach number. Looking half a minute ahead leaves time to slow down for it.
                let mut sound = air.a;
                for ahead in [DT, 15.0, 30.0] {
                    let then = lim.hour(t + ahead).min(self.times.len() - 1);
                    sound = sound.min(self.air((x + gs * ahead).min(total), h, then)?.a);
                }
                let slow = c.subsonic * sound;
                let bleed = |vi: f64, d: f64| (vi * vi + 2.0 * BRAKE * d.max(0.0) * v / gs).sqrt();
                // Between two points the lower limit counts, so a point's limit starts at the point before.
                let mut want = c.top * sound;
                let mut quiet = c.top > 1.0;
                // Slowing down from Mach 2 takes longer than the stretch worth speeding up for.
                let stop = (v * v - slow * slow).max(0.0) / (2.0 * BRAKE) * gs / v + 2.0 * gs * DT;
                let look = if fast { stop.max(WORTH) } else { WORTH };
                let from = self.points.partition_point(|p| p.along <= x).clamp(1, n - 1) - 1;
                for i in from..n {
                    let first = self.points[i.saturating_sub(1).max(from)].along;
                    if !quiet || first - x > look { break; }
                    // Where booms are allowed, the quiet limit does not count.
                    let shut = lim.shut(first.max(x));
                    if shut > self.points[(i + 1).min(n - 1)].along { continue; }
                    let start = if shut > first { shut } else { first } - x;
                    if start > look { continue; }
                    // The forecast hour can change on the way, so the lower limit of a few minutes either side counts.
                    let due = t + (self.points[i].along - x).max(0.0) / gs;
                    let mut m = c.top;
                    for at in [due - 120.0, due + 120.0] {
                        m = m.min(lim.quiet(i, at.max(t))?);
                    }
                    if m > 1.0 { want = want.min(bleed(m * sound, start - gs * DT)); }
                    else if !fast || start <= 0.0 { quiet = false; }
                    else { want = want.min(bleed(slow, start - gs * DT)); }
                }
                if !fast && top < WORTH { quiet = false; }
                want = if quiet { want.min(bleed(slow, top - gs * DT)) } else { slow };
                let supersonic = quiet && want > sound;
                if supersonic && !fast { fast = true; settled = false; }
                let change = (want - v).clamp(-BRAKE * DT, c.power(h) * G / v * DT);
                phase = if supersonic {
                    if (want - v) <= change + 1e-9 { settled = true; }
                    if settled { 4 } else { 3 }
                } else if fast && v > slow + 1.0 { 5 } else { fast = false; 2 };
                if phase == 4 && v < air.a { phase = 3; }
                dv = change;
                dh = 0.0;
            }
            out.push(Step { t, x, h, mach: v / air.a, cas: cas_of(v / air.a, h), gs, phase });
            let end = ((v + 0.5 * dv) / v * gs * DT).max(1.0);
            let part = (left / end).min(1.0);
            x += end;
            t += DT * part;
            if x < total { h = if down { h + dh } else { (h + dh).min(cruise) }; v += dv; }
            else { x = total; }
        }
        let last = out.last().unwrap();
        let end = Step { t, x, h: field, phase: 7, ..*last };
        out.push(end);
        // The way down from the last held speed to below Mach 1 is all slowing down.
        for k in (1..out.len()).rev() {
            let (a, b) = (&out[k - 1], &out[k]);
            if a.phase == 4 && b.phase == 5 && b.mach < a.mach { out[k - 1].phase = 5; }
        }
        Ok(out)
    }

    /// Minutes from takeoff to landing, and whether the engines and the fuel allow the
    /// flight, true when that is not known. The search for a faster path asks this often.
    pub(crate) fn score(&self, q: &Value) -> Res<(f64, bool)> {
        let craft = Craft::read(&q["craft"])?;
        let mut set = settings(q)?;
        (set.top, set.subsonic) = (craft.top, craft.subsonic);
        if set.altitude > craft.ceiling + 1.0 { return Err("this aircraft cannot fly that high".into()); }
        let fields = [0, 1].map(|k| q["fields_ft"][k].as_f64().map(|f| f * FT));
        let mut lim = Limits::new(self, &set, num(q, "hour")?.max(0.0));
        let steps = self.go(&craft, set.altitude, fields, &mut lim)?;
        let ok = match &q["craft"]["fuel"] {
            Value::Null => true,
            f => { let p = plan(&Plane::read(f)?, &steps); p["holds"] == true && p["enough"] == true }
        };
        Ok((steps[steps.len() - 1].t / 60.0, ok))
    }

    /// Follows the booms made on the way to the ground: how far from the aircraft they
    /// go, how close to land they come, how much of the flight sends one onto land, and
    /// how close to land the aircraft is when it makes one, km.
    fn coast(&self, steps: &[Step], lim: &Limits, kind: usize) -> Res<Value> {
        let Some(away) = &self.away[kind] else { return Ok(Value::Null) };
        let (mut least, mut nearest) = (f64::INFINITY, f64::INFINITY);
        let (mut over, mut farthest, mut next) = (0.0, 0.0_f64, f64::NEG_INFINITY);
        for s in steps.iter().filter(|s| s.mach > 1.0) {
            if s.x < next { continue; }
            let i = self.points.partition_point(|p| p.along <= s.x).clamp(1, self.points.len() - 1) - 1;
            let (p, q) = (&self.points[i], &self.points[i + 1]);
            let f = ((s.x - p.along) / (q.along - p.along)).clamp(0.0, 1.0);
            let pos = along(p.pos, q.pos, f);
            let land = away.from(pos.0, pos.1);
            let gap = if land > FAR { LOOK } else { LOOK / 8.0 };
            next = s.x + gap;
            let hour = lim.hour(s.t);
            let lands = self.lands(i, f > 0.5, hour, s.h, s.mach)?;
            let Some(clear) = room(away, pos, self.air(s.x, s.h, hour)?.track, &lands) else { continue };
            farthest = lands.iter().map(|l| l.0.hypot(l.1)).fold(farthest, f64::max);
            least = least.min(clear);
            nearest = nearest.min(land);
            if clear <= 0.0 { over += gap; }
        }
        let km = |v: f64| v.is_finite().then_some(v / 1000.0);
        Ok(json!({ "boom_km": farthest / 1000.0, "room_km": km(least), "from_km": km(nearest), "over_km": over / 1000.0,
            "margin_km": MARGIN / 1000.0 }))
    }

    /// The whole flight, takeoff to landing, and an ordinary airliner's on the shortest path.
    pub(crate) fn flight(&self, q: &Value) -> Res<Value> {
        let craft = Craft::read(&q["craft"])?;
        let mut set = settings(q)?;
        set.subsonic = craft.subsonic;
        set.top = craft.top;
        if set.altitude > craft.ceiling + 1.0 {
            return Err("this aircraft cannot fly that high".into());
        }
        // Airport heights, when known. The forecast's ground is the highest point nearby.
        let fields = [0, 1].map(|k| q["fields_ft"][k].as_f64().map(|f| f * FT));
        let depart = num(q, "hour")?.max(0.0);
        let mut lim = Limits::new(self, &set, depart);
        let steps = self.go(&craft, set.altitude, fields, &mut lim)?;
        // Others fly the shortest path, so a bend cannot make this flight look better than it is.
        let direct = self.direct.as_deref().unwrap_or(self);
        let mut short = Limits::new(direct, &set, depart);
        let fuel = match &q["craft"]["fuel"] {
            Value::Null => Value::Null,
            f => {
                let plane = Plane::read(f)?;
                let mut out = plan(&plane, &steps);
                // The same aircraft on the shortest path, never passing the speed of sound, at the
                // height that suits it best.
                let slow = Craft { top: craft.subsonic, ..craft };
                out["subsonic_only_kg"] = plan(&plane, &direct.march(&slow, plane.slow_height(craft.subsonic).min(craft.ceiling), fields, &mut short)?)["used_kg"].clone();
                out
            }
        };
        // The same flight on the shortest path, to show what the bend is worth.
        let shortest = match self.direct {
            None => Value::Null,
            Some(_) => {
                let steps = direct.go(&craft, set.altitude, fields, &mut short)?;
                let fuel = match &q["craft"]["fuel"] { Value::Null => Value::Null, f => plan(&Plane::read(f)?, &steps) };
                json!({ "km": direct.length() / 1000.0, "minutes": steps[steps.len() - 1].t / 60.0,
                    "holds": fuel["holds"], "enough": fuel["enough"], "used_kg": fuel["used_kg"] })
            }
        };
        let base = direct.march(&AIRLINER, AIRLINER_CRUISE, fields, &mut short)?;
        let total = self.points[self.points.len() - 1].along;
        let end = steps[steps.len() - 1].t;

        let mut sums = [(0.0, 0.0); PHASES.len()];
        let (mut quick, mut times) = (0.0, 0);
        for w in steps.windows(2) {
            sums[w[0].phase].0 += (w[1].t - w[0].t) / 60.0;
            sums[w[0].phase].1 += (w[1].x - w[0].x) / 1000.0;
            if w[0].mach > 1.0 { quick += w[1].x - w[0].x; }
            if w[0].mach <= 1.0 && w[1].mach > 1.0 { times += 1; }
        }
        let phases: Vec<Value> = PHASES.iter().zip(&sums).filter(|(_, s)| s.0 > 0.0)
            .map(|(p, s)| json!({ "phase": p, "minutes": s.0, "km": s.1 })).collect();

        let mut rows = Vec::new();
        let mut k = 0;
        for (i, p) in self.points.iter().enumerate() {
            while k + 2 < steps.len() && steps[k + 1].x < p.along { k += 1; }
            let (a, b) = (&steps[k], &steps[k + 1]);
            let f = ((p.along - a.x) / (b.x - a.x)).clamp(0.0, 1.0);
            let mix = |a: f64, b: f64| a + (b - a) * f;
            let t = mix(a.t, b.t);
            let (l, ground) = lim.at(i, t).map_err(|e| if e.contains("need") { e } else { format!("point {} of {}: {e}", i + 1, self.points.len()) })?;
            rows.push(json!({
                "i": i, "lat": p.pos.0, "lon": p.pos.1, "km": p.along / 1000.0, "minutes": t / 60.0,
                "hour": lim.hour(t), "track": p.course[0], "ground_m": ground, "flown": mix(a.mach, b.mach),
                "ground_speed_kt": mix(a.gs, b.gs) / KT, "altitude_ft": mix(a.h, b.h) / FT,
                "phase": PHASES[a.phase], "limit": limit_json(&l), "open": lim.open(i),
                "planned": if lim.open(i) { Some(set.top) } else { planned(&l, set.care(lim.hour(t))) },
                "land_km": set.open.map(|_| p.clear[0] / 1000.0),
            }));
        }
        // Enough steps to draw: every phase change, and one every half minute.
        let mut trace = Vec::new();
        let mut shown = f64::NEG_INFINITY;
        for (k, s) in steps.iter().enumerate() {
            let edge = k == 0 || k + 1 == steps.len() || steps[k - 1].phase != s.phase;
            if !edge && s.t - shown < 30.0 { continue; }
            shown = s.t;
            let i = self.points.partition_point(|p| p.along <= s.x).clamp(1, self.points.len() - 1) - 1;
            let (a, b) = (&self.points[i], &self.points[i + 1]);
            let pos = along(a.pos, b.pos, ((s.x - a.along) / (b.along - a.along)).clamp(0.0, 1.0));
            trace.push(json!([s.t / 60.0, s.x / 1000.0, s.h / FT, s.mach, s.cas / KT, s.gs / KT, s.phase, pos.0, pos.1]));
        }
        Ok(json!({
            "km": total / 1000.0, "minutes": end / 60.0, "minutes_airliner": base[base.len() - 1].t / 60.0,
            "supersonic_share": quick / total, "times_supersonic": times,
            "top_mach": steps.iter().map(|s| s.mach).fold(0.0, f64::max),
            "depart": self.times.get(depart.round() as usize), "phases": phases, "points": rows, "trace": trace, "fuel": fuel, "shortest": shortest,
            "coast": match set.open { None => Value::Null, Some(k) => self.coast(&steps, &lim, k)? },
        }))
    }
}
