//! Fuel and engine thrust for a finished flight.
//!
//! A simple energy method. Drag comes from the published lift-to-drag ratio,
//! corrected for flying away from the best height. Thrust comes from one
//! published point at sea level and one at cruise. Fuel burned is thrust times
//! published specific fuel consumption. Still a planning estimate: it does not
//! know about temperature, engine wear, trim or air traffic.
use boom_core::atmosphere::{standard, standard_height};
use boom_core::{sound_speed, FT};
use serde_json::{json, Value};

use crate::session::{num, Res};

const G: f64 = 9.806_65;
const LBF: f64 = 4.448_222;
/// Pounds of fuel an hour per pound of thrust, as kg/s per newton.
const TSFC: f64 = 1.0 / (3600.0 * G);
/// Fuel flow at idle as a share of full dry power at sea level, from Concorde (1.1 of 10.5 t/h).
const IDLE: f64 = 0.105;
/// Taxi out and in, s, at idle. Gives Concorde's usual 1.4 to 1.5 t.
const TAXI: f64 = 20.0 * 60.0;
/// Fuel left at landing, as time and distance at Mach 0.95: 45 minutes, after flying on to
/// another airport (14 CFR 121.639). The 200 nautical miles to that airport are assumed.
const RESERVE: (f64, f64) = (45.0 * 60.0, 200.0 * 1852.0);
/// Between these Mach numbers the lift-to-drag ratio falls from its subsonic to its supersonic value.
/// Steep, because Concorde could not pass Mach 1 at 39,000 ft without reheat.
const RISE: (f64, f64) = (0.95, 1.05);

/// What the model needs to know about an aircraft.
pub struct Plane {
    empty: f64,
    payload: f64,
    tank: f64,
    heaviest: f64,
    /// Best lift-to-drag ratio below and above the speed of sound.
    ratio: (f64, f64),
    /// Weight over pressure and Mach squared where that ratio is reached, as (Mach, value).
    best: [(f64, f64); 2],
    /// Dry thrust of all engines at rest at sea level, N.
    thrust: f64,
    /// How thrust grows with the pressure of the oncoming air.
    ram: f64,
    /// Thrust with reheat over thrust without, and fuel for each extra unit of it.
    reheat: (f64, f64),
    /// (Mach, lb of fuel an hour per lb of thrust), rising in Mach.
    sfc: Vec<(f64, f64)>,
}

/// One moment of a flight: time, s, pressure altitude, m, and Mach number.
#[derive(Clone, Copy)]
pub struct Moment { pub t: f64, pub h: f64, pub mach: f64 }

/// What the engines do at one moment.
#[derive(Clone, Copy)]
pub struct Work { pub drag: f64, pub need: f64, pub dry: f64, pub most: f64, pub flow: f64 }

fn line(pts: &[(f64, f64)], x: f64) -> f64 {
    let k = pts.partition_point(|p| p.0 <= x);
    if k == 0 { return pts[0].1; }
    if k == pts.len() { return pts[k - 1].1; }
    let (a, b) = (pts[k - 1], pts[k]);
    a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
}

fn load(kg: f64, mach: f64, h: f64) -> f64 { kg / (standard(h).p * mach * mach) }

/// Total over static pressure.
fn ram(mach: f64) -> f64 { (1.0 + 0.2 * mach * mach).powf(3.5) }

impl Plane {
    pub fn read(q: &Value) -> Res<Self> {
        let get = |k: &str| -> Res<f64> {
            let v = num(q, k)?;
            if v > 0.0 && v.is_finite() { Ok(v) } else { Err(format!("{k} must be above zero")) }
        };
        let pair = |v: &Value| Some((v[0].as_f64()?, v[1].as_f64()?));
        let best = q["best_ft"].as_array().filter(|a| a.len() == 2).ok_or("best_ft needs two heights")?;
        let mid = get("best_at_kg")?;
        let at = |v: &Value| -> Res<(f64, f64)> {
            let (m, ft) = pair(v).filter(|p| p.0 > 0.0).ok_or("best_ft needs a Mach number and a height")?;
            Ok((m, load(mid, m, ft * FT)))
        };
        let sfc: Vec<_> = q["sfc"].as_array().map(|a| a.iter().filter_map(pair).collect()).unwrap_or_default();
        if sfc.is_empty() || sfc.windows(2).any(|w| w[0].0 >= w[1].0) { return Err("sfc must rise in Mach".into()); }
        let c = &q["cruise_thrust"];
        let (m, ft, lbf) = (num(c, "mach")?, num(c, "ft")?, num(c, "lbf")?);
        let one = get("thrust_lbf")?;
        Ok(Self {
            empty: get("empty_kg")?, payload: get("payload_kg")?, tank: get("tank_kg")?, heaviest: get("takeoff_kg")?,
            ratio: (get("ld_subsonic")?, get("ld_supersonic")?),
            best: [at(&best[0])?, at(&best[1])?],
            thrust: one * get("engines")? * LBF,
            ram: (lbf / one * standard(0.0).p / standard(ft * FT).p).ln() / ram(m).ln(),
            reheat: (q["reheat"].as_f64().unwrap_or(1.0).max(1.0), q["reheat_sfc"].as_f64().unwrap_or(0.0)),
            sfc,
        })
    }

    /// Most fuel it can leave with, limited by the tanks or by the takeoff weight.
    fn room(&self) -> f64 { self.tank.min(self.heaviest - self.empty - self.payload) }

    fn drag(&self, kg: f64, mach: f64, h: f64) -> f64 {
        let r = load(kg, mach, h) / line(&self.best, mach);
        let top = line(&[(RISE.0, self.ratio.0), (RISE.1, self.ratio.1)], mach);
        kg * G * (r + 1.0 / r) / (2.0 * top)
    }

    fn dry(&self, mach: f64, h: f64) -> f64 {
        self.thrust * standard(h).p / standard(0.0).p * ram(mach).powf(self.ram)
    }

    fn idle(&self) -> f64 { IDLE * self.thrust * self.sfc[0].1 * TSFC }

    /// Thrust and fuel flow at a weight, climbing at `up` m/s and gaining `gain` m/s².
    pub fn work(&self, kg: f64, mach: f64, h: f64, up: f64, gain: f64) -> Work {
        let v = mach * sound_speed(standard(h).t);
        let drag = self.drag(kg, mach, h);
        let need = (drag + kg * (gain + G * up / v)).max(0.0);
        let dry = self.dry(mach, h);
        let most = dry * self.reheat.0;
        let extra = (need.min(most) - dry).max(0.0);
        let flow = (need.min(dry) * line(&self.sfc, mach) + extra * self.reheat.1) * TSFC;
        Work { drag, need, dry, most, flow: flow.max(self.idle()) }
    }

    /// Fuel used up to each moment, kg, and the engines' work after it, leaving the gate with `fuel` kg.
    pub fn burn(&self, path: &[Moment], fuel: f64) -> (Vec<f64>, Vec<Work>) {
        let start = self.empty + self.payload + fuel;
        let mut used = 0.75 * TAXI * self.idle();
        let (mut sums, mut works) = (vec![used], Vec::new());
        for w in path.windows(2) {
            let (a, b) = (w[0], w[1]);
            let dt = (b.t - a.t).max(1e-6);
            let speed = |m: Moment| m.mach * sound_speed(standard(m.h).t);
            let (mach, h) = ((a.mach + b.mach) / 2.0, (a.h + b.h) / 2.0);
            // A flight that needs more fuel than fits is still worked out, to say how much it is short.
            let kg = (start - used).max(self.empty);
            let work = self.work(kg, mach, h, (b.h - a.h) / dt, (speed(b) - speed(a)) / dt);
            used += work.flow * dt;
            sums.push(used);
            works.push(work);
        }
        (sums, works)
    }

    /// Fuel to keep in hand at landing, kg.
    fn reserve(&self) -> f64 {
        let kg = self.empty + self.payload;
        // Flown at the best height for this weight.
        let time = RESERVE.0 + RESERVE.1 / (RISE.0 * sound_speed(standard(11_000.0).t));
        kg * G / self.ratio.0 * line(&self.sfc, RISE.0) * TSFC * time
    }

    /// Best height below the speed of sound with half the fuel left, m.
    pub fn slow_height(&self, mach: f64) -> f64 {
        let p = (self.empty + self.payload + 0.5 * self.room()) / (line(&self.best, mach) * mach * mach);
        standard_height(p.min(standard(0.0).p))
    }

    /// Fuel for the flight. `steady` lists the phases flown level at a held speed.
    pub fn plan(&self, path: &[Moment], phases: &[usize], names: &[&str], steady: &[usize]) -> Value {
        let reserve = self.reserve();
        let after = 0.25 * TAXI * self.idle();
        let (room, mut fuel) = (self.room(), 0.5 * self.room());
        let mut run = self.burn(path, fuel);
        for _ in 0..40 {
            let want = run.0.last().unwrap() + after + reserve;
            let next = want.min(room);
            let done = (next - fuel).abs() < 1.0;
            fuel = next;
            run = self.burn(path, fuel);
            if done { break; }
        }
        let used = run.0.last().unwrap() + after;
        let need = used + reserve;
        let mut kg = vec![0.0; names.len()];
        let mut reheat = vec![0.0; names.len()];
        let mut short = vec![0.0; names.len()];
        // Minutes at a held speed in all, on reheat, and beyond what the engines can give.
        let mut held = [0.0; 3];
        for (k, w) in run.1.iter().enumerate() {
            let (dt, p) = ((path[k + 1].t - path[k].t) / 60.0, phases[k]);
            kg[p] += run.0[k + 1] - run.0[k];
            if w.need > w.dry * 1.001 && w.most > w.dry { reheat[p] += dt; }
            if w.need > w.most * 1.001 { short[p] += dt; }
            if steady.contains(&p) {
                held[0] += dt;
                if w.drag > w.dry && w.most > w.dry { held[1] += dt; }
                if w.drag > w.most { held[2] += dt; }
            }
        }
        let rows: Vec<Value> = (0..names.len()).filter(|&p| kg[p] > 0.0)
            .map(|p| json!({ "phase": names[p], "kg": kg[p], "reheat_min": reheat[p], "short_min": short[p] })).collect();
        json!({
            "used_kg": used, "reserve_kg": reserve, "needed_kg": need, "room_kg": room, "enough": need <= room + 1.0,
            "takeoff_kg": self.empty + self.payload + fuel, "reheat": self.reheat.0 > 1.0,
            "steady_min": held[0], "steady_reheat_min": held[1], "steady_short_min": held[2],
            // A few minutes over, while still heavy, would mean flying slightly slower.
            "holds": held[2] <= 0.05 * held[0], "phases": rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(id: &str) -> Plane {
        let all: Value = serde_json::from_str(include_str!("../../../web/data/aircraft.json")).unwrap();
        let p = all.as_array().unwrap().iter().find(|p| p["id"] == id).unwrap();
        Plane::read(&p["fuel"]).unwrap()
    }

    /// Still-air distance with all the fuel that fits, nautical miles, and the fuel used on the way.
    /// Climbs as the engines allow, then cruises at the best height for its weight.
    fn range(p: &Plane, top: f64, lowest: f64, highest: f64) -> (f64, f64, f64) {
        let full = p.room();
        let taxi = TAXI * p.idle();
        let (mut used, mut x, mut h, mut m, mut t) = (0.75 * taxi, 0.0, 0.0, 0.35, 0.0);
        let dt = 5.0;
        let climb = |m: f64| if m < 0.95 { 28_000.0 * FT * ((m - 0.35) / 0.6).clamp(0.0, 1.0) } else {
            (28_000.0 + (lowest - 28_000.0) * ((m - 0.95) / (top - 0.95)).clamp(0.0, 1.0)) * FT
        };
        // The descent covers 200 nmi in 22 minutes for 3.5 t in Concorde. Scale the fuel with idle flow.
        let down = 3_500.0 * p.idle() / (4.0 * 1_100.0 / 3600.0);
        while used + down + 0.25 * taxi + p.reserve() < full {
            let kg = p.empty + p.payload + full - used;
            let a = sound_speed(standard(h).t);
            let v = m * a;
            if m < top {
                let w = p.work(kg, m, h, 0.0, 0.0);
                let spare = (w.most - w.need) * v / (kg * G);
                assert!(spare > 0.0, "cannot climb at Mach {m:.2}, {:.0} ft, {kg:.0} kg", h / FT);
                let next = (m + 0.002).min(top);
                let rise = climb(next) - h + (next * next - m * m) * a * a / (2.0 * G);
                let dt = (rise / spare).max(0.1);
                used += p.work(kg, m, h, (climb(next) - h) / dt, (next - m) * a / dt).flow * dt;
                x += v * dt; t += dt;
                m = next; h = climb(m);
            } else {
                let mut best = h;
                while best < highest * FT && load(kg, m, best) < line(&p.best, m) && p.work(kg, m, best + 30.0, 0.0, 0.0).need < p.dry(m, best + 30.0) { best += 30.0; }
                h = best;
                used += p.work(kg, m, h, 0.0, 0.0).flow * dt;
                x += v * dt; t += dt;
            }
        }
        (x / 1852.0 + 200.0, used + down + 0.25 * taxi, t / 60.0 + 22.0)
    }

    fn near(got: f64, want: f64, part: f64, what: &str) {
        println!("{what}: {got:.0} against {want:.0}, {:+.1}%", 100.0 * (got / want - 1.0));
        assert!((got / want - 1.0).abs() < part, "{what}: {got} against {want}");
    }

    #[test]
    fn reaches_the_published_ranges() {
        // Neither range was used to set the model for these two.
        near(range(&plane("concorde"), 2.04, 50e3, 60e3).0, 3_550.0, 0.08, "Concorde range, nmi");
        let (far, burnt, time) = range(&plane("trijet"), 1.4, 44e3, 51e3);
        near(far, 4_243.0, 0.08, "study jet range, nmi");
        near(burnt, 27_669.0, 0.08, "study jet block fuel, kg");
        near(time, 354.0, 0.08, "study jet block time, min");
        // The Overture's weights and drag are assumed so that it does reach its target.
        near(range(&plane("overture"), 1.7, 50e3, 60e3).0, 4_250.0, 0.03, "Overture range, nmi");
    }

    #[test]
    fn matches_concorde_at_mach_2() {
        // The cruise control manual, as quoted by a Concorde pilot: 17,232 kg/h at 110 t, 60,000 ft,
        // in air 15 C colder than standard. At one Mach number the flow goes with the square root of temperature.
        let w = plane("concorde").work(110e3, 2.0, 60_000.0 * FT, 0.0, 0.0);
        near(w.flow * 3600.0, 17_232.0 * (216.65_f64 / 201.65).sqrt(), 0.03, "Concorde fuel at Mach 2, kg/h");
        assert!(w.need <= w.dry);
    }

    #[test]
    fn concorde_needs_reheat_to_pass_mach_1() {
        // Mair and Birdsall, in Starr: at 39,000 ft dry thrust only begins to exceed drag above Mach 1.2.
        let c = plane("concorde");
        let at = |kg: f64, m: f64| c.work(kg, m, 39_000.0 * FT, 0.0, 0.0);
        let slow = at(140e3, 1.05);
        assert!(slow.need > slow.dry && slow.need < slow.most, "{} {} {}", slow.need, slow.dry, slow.most);
        let even = (105..200).map(|k| k as f64 / 100.0).find(|&m| at(140e3, m).need < at(140e3, m).dry).unwrap();
        println!("dry thrust is enough from Mach {even}");
        assert!((1.1..1.35).contains(&even), "{even}");
        // Reheat at the same thrust costs far more than flying on dry thrust.
        assert!(slow.flow > 1.2 * at(140e3, 0.95).flow);
    }

    #[test]
    fn plans_enough_or_says_no() {
        let c = plane("concorde");
        let level = |hours: f64| (0..=(hours * 60.0) as usize).map(|k| Moment { t: 60.0 * k as f64, h: 28_000.0 * FT, mach: 0.95 }).collect::<Vec<_>>();
        let plan = |hours: f64| { let p = level(hours); c.plan(&p, &vec![0; p.len()], &["subsonic"], &[0]) };
        let (short, long) = (plan(2.0), plan(9.0));
        assert_eq!((&short["enough"], &long["enough"]), (&json!(true), &json!(false)));
        let sum = short["used_kg"].as_f64().unwrap() + short["reserve_kg"].as_f64().unwrap();
        assert!((short["takeoff_kg"].as_f64().unwrap() - 88_700.0 - sum).abs() < 5.0);
        // More hours aloft burn more than their share, because the fuel itself has to be carried.
        assert!(plan(4.0)["used_kg"].as_f64().unwrap() > 1.95 * short["used_kg"].as_f64().unwrap());
        assert!(long["needed_kg"].as_f64().unwrap() > long["room_kg"].as_f64().unwrap());
    }

    #[test]
    fn refuses_bad_figures() {
        let all: Value = serde_json::from_str(include_str!("../../../web/data/aircraft.json")).unwrap();
        let good = &all[0]["fuel"];
        for (k, v) in [("empty_kg", json!(0)), ("sfc", json!([[1, 1.0], [0, 1.0]])), ("best_ft", json!([1])), ("tank_kg", Value::Null)] {
            let mut q = good.clone();
            q[k] = v;
            assert!(Plane::read(&q).is_err(), "{k}");
        }
    }
}
