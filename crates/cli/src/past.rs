//! NOAA's own old forecasts, 2022 on, against balloons and against the weather
//! that followed. This adds what `studies::forecast` lacks: winters a day and
//! more ahead, and whole routes. `boom-ingest past` downloads the files.
use crate::studies::{coords, date, day_number, limit, margin, miss, quantile, save, Case, ALTS, STATIONS};
use crate::{read, Res};
use boom_core::route::{along, course, distance};
use boom_core::{atmosphere::standard, Buffer, Column, Profile, FT};
use boom_data::{grid::Hour, igra};
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const DAY: i64 = 86_400;
/// Metres between the places checked along a route. A boom can land between
/// the planner's points, 80 km apart, so the study looks closer.
const SPACING: f64 = 20_000.0;
const WORKERS: usize = 10;

/// Real city pairs across the country, short and long, in every direction.
const ROUTES: [(&str, (f64, f64), (f64, f64)); 12] = [
    ("New York to Los Angeles", (40.64, -73.78), (33.94, -118.41)),
    ("Boston to San Francisco", (42.36, -71.01), (37.62, -122.38)),
    ("Seattle to Miami", (47.45, -122.31), (25.79, -80.29)),
    ("Denver to New York", (39.86, -104.67), (40.64, -73.78)),
    ("Chicago to Los Angeles", (41.98, -87.90), (33.94, -118.41)),
    ("Atlanta to Seattle", (33.64, -84.43), (47.45, -122.31)),
    ("Dallas to Washington", (32.90, -97.04), (38.94, -77.46)),
    ("Miami to Chicago", (25.79, -80.29), (41.98, -87.90)),
    ("Houston to Denver", (29.98, -95.34), (39.86, -104.67)),
    ("Minneapolis to Phoenix", (44.88, -93.22), (33.43, -112.01)),
    ("Dallas to Los Angeles", (32.90, -97.04), (33.94, -118.41)),
    ("Chicago to Dallas", (41.98, -87.90), (32.90, -97.04)),
];

fn open(path: &str) -> Res<Hour> {
    let f = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let mut b = Vec::new();
    GzDecoder::new(f).read_to_end(&mut b).map_err(|e| format!("{path}: {e}"))?;
    Hour::decode(&b)
}

/// Runs `f` on every job, a few at a time.
fn spread<J: Sync, T: Send>(jobs: &[J], f: impl Fn(&J) -> Res<Vec<T>> + Sync) -> Res<Vec<T>> {
    let (next, out) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            s.spawn(|| while let Some(j) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                let r = f(j);
                out.lock().unwrap().push(r);
            });
        }
    });
    let mut all = Vec::new();
    for r in out.into_inner().unwrap() { all.extend(r?); }
    Ok(all)
}

fn quarter(day: i64) -> usize {
    (date(day)[5..7].parse::<usize>().unwrap_or(1) - 1) / 3
}

/// Every balloon that matches a downloaded forecast.
fn cases(dir: &str, files: &[String]) -> Res<Vec<Case>> {
    let places: Vec<usize> = (0..STATIONS.len()).collect();
    // Only balloons at the hours downloaded are read, by the date in their header.
    let mut hours: Vec<String> = Vec::new();
    for f in files {
        let name = f.rsplit(['/', '\\']).next().unwrap_or("");
        let (run, lead) = (name.get(..10).ok_or("bad file name")?, name.get(12..15).and_then(|l| l.parse::<i64>().ok()).ok_or("bad file name")?);
        let n = |a: usize, b: usize| run[a..b].parse::<u32>().map_err(|e| e.to_string());
        let t = day_number(n(0, 4)? as i32, n(4, 6)?, n(6, 8)?) * 24 + n(8, 10)? as i64 + lead;
        hours.push(format!("{} {:02}", date(t.div_euclid(24)).replace('-', " "), t.rem_euclid(24)));
    }
    let hours: HashSet<String> = hours.into_iter().collect();
    let balloons = spread(&places, |&station| {
        let id = STATIONS[station].0;
        let text = read(&format!("{dir}/USM000{id}-data.txt"))?;
        let pos = coords(&text)?;
        let text: String = text[text.find(&format!("#USM000{id} 2022")).ok_or("no 2022 balloons")?..]
            .split_inclusive("\n").scan(false, |keep, line| {
                if line.starts_with('#') { *keep = line.get(13..26).is_some_and(|h| hours.contains(h)); }
                Some(if *keep { line } else { "" })
            }).collect();
        let by_alt: Vec<BTreeMap<i64, _>> = ALTS.iter().map(|&alt| igra::parse(&text, standard(alt * FT).p).into_iter()
            .filter_map(|s| Some((day_number(s.year, s.month, s.day) * DAY + s.hour as i64 * 3600, s.profile.ok()?))).collect()).collect();
        Ok(vec![(station, pos, by_alt)])
    })?;
    spread(files, |path| {
        let h = open(path)?;
        let mut out = Vec::new();
        for (station, pos, by_alt) in &balloons {
            let Ok(f) = h.profile(pos.0, pos.1) else { continue };
            for (alt_ft, seen) in ALTS.into_iter().zip(by_alt) {
                let Some(b) = seen.get(&h.valid) else { continue };
                let ground = b.base().max(f.base());
                for heading in [0.0, 90.0, 180.0, 270.0] {
                    let (Some(x), Some(y)) = (limit(&f, ground, alt_ft * FT, heading), limit(b, ground, alt_ft * FT, heading)) else { continue };
                    out.push(Case {
                        lead: Some(((h.valid - h.run) / 3600) as usize), station: *station, heading,
                        day: h.valid.div_euclid(DAY), hour: (h.valid.rem_euclid(DAY) / 3600) as u32, alt_ft,
                        forecast: x.mach_buffered.unwrap_or(0.0), balloon: y.mach_buffered.unwrap_or(0.0), edge: y.mach_offtrack,
                    });
                }
            }
        }
        Ok(out)
    })
}

/// Forecast limits along one flight against the weather that followed.
struct Leg {
    route: usize,
    lead: usize,
    alt_ft: f64,
    run: i64,
    forecast: Vec<f64>,
    /// Forecast limit minus the later limit, 1 where no quiet speed was left.
    miss: Vec<f64>,
}

/// Points of a route, 20 km apart, with the course at each.
fn line(k: usize) -> Vec<((f64, f64), f64)> {
    let (_, a, b) = ROUTES[k];
    let n = (distance(a, b) / SPACING).ceil() as usize;
    (0..=n).map(|i| {
        let p = along(a, b, i as f64 / n as f64);
        (p, if i < n { course(p, b) } else { (course(p, a) + 180.0) % 360.0 })
    }).collect()
}

fn legs(dir: &str, files: &[String]) -> Res<Vec<Leg>> {
    // Pairs of files for the same hour: a forecast and the starting weather
    // of the run made at that hour.
    let have: HashSet<&str> = files.iter().filter_map(|f| f.rsplit(['/', '\\']).next()).collect();
    let mut pairs = Vec::new();
    for f in &have {
        let lead: i64 = f[12..15].parse().map_err(|_| "bad file name")?;
        if ![24, 48, 72].contains(&lead) { continue }
        let n = |a: usize, b: usize| f[a..b].parse::<u32>().unwrap_or(1);
        let day = day_number(n(0, 4) as i32, n(4, 6), n(6, 8)) + lead / 24;
        let later = format!("{}00-f000.bpg", date(day).replace('-', ""));
        if have.contains(later.as_str()) { pairs.push((format!("{dir}/noaa/{f}"), format!("{dir}/noaa/{later}"))); }
    }
    let lines: Vec<_> = (0..ROUTES.len()).map(line).collect();
    spread(&pairs, |(f, a)| {
        let (f, a) = (open(f)?, open(a)?);
        let mut out = Vec::new();
        for (route, points) in lines.iter().enumerate() {
            let air: Vec<(Profile, Profile)> = points.iter().map(|(p, _)| Ok((f.profile(p.0, p.1)?, a.profile(p.0, p.1)?))).collect::<Res<_>>()?;
            for alt_ft in ALTS {
                let col = |p: &Profile, ground| Column::with_step(p, ground, p.cruise_height(alt_ft * FT).map_err(|e| e.to_string())?, 100.0).map_err(|e| e.to_string());
                let cols: Vec<(Column, Column)> = air.iter().map(|(x, y)| { let g = x.base().max(y.base()); Ok((col(x, g)?, col(y, g)?)) }).collect::<Res<_>>()?;
                for turn in [0.0, 180.0] {
                    let (mut forecast, mut miss) = (Vec::new(), Vec::new());
                    for ((x, y), (_, c)) in cols.iter().zip(points) {
                        let of = |c: &Column, h: f64| c.limit(h, Buffer::Signal(SIGNAL)).mach_buffered.unwrap_or(0.0);
                        let (x, y) = (of(x, (c + turn) % 360.0), of(y, (c + turn) % 360.0));
                        forecast.push(x);
                        miss.push(if y > 0.0 { x - y } else { 1.0 });
                    }
                    out.push(Leg { route, lead: ((f.valid - f.run) / 3600) as usize, alt_ft, run: f.run, forecast, miss });
                }
            }
        }
        Ok(out)
    })
}

/// Small repeatable random numbers (xorshift64*), as normal deviates.
struct Dice(u64);
impl Dice {
    fn flat(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        (-2.0 * self.flat().ln()).sqrt() * (std::f64::consts::TAU * self.flat()).cos()
    }
}

/// Lower triangle that turns independent normals into ones whose correlation
/// falls with distance as exp(-d / reach). A reach of 0 leaves them independent.
/// Each row keeps only the entries that matter, which along a route are two.
fn mix(points: &[(f64, f64)], reach: f64) -> Vec<Vec<(usize, f64)>> {
    let mut l: Vec<Vec<f64>> = Vec::new();
    for i in 0..points.len() {
        let mut row = Vec::new();
        for j in 0..=i {
            let c = if i == j { 1.0 } else { (-distance(points[i], points[j]) / reach.max(1.0)).exp() };
            let done: f64 = (0..j).map(|k| row[k] * if j == i { row[k] } else { l[j][k] }).sum();
            row.push(if i == j { (c - done).max(0.0).sqrt() } else { (c - done) / l[j][j] });
        }
        l.push(row);
    }
    l.into_iter().map(|r| r.into_iter().enumerate().filter(|x| x.1.abs() > 1e-6).collect()).collect()
}

/// Share of the normal curve below z (Zelen and Severo, error under 1e-5).
fn below(z: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.33267 * z.abs());
    let p = (-z * z / 2.0).exp() / std::f64::consts::TAU.sqrt() * t * (0.4361836 + t * (-0.1201676 + t * 0.9372980));
    if z > 0.0 { 1.0 - p } else { p }
}

/// Chance that every place holds. `room` is how much each place's own miss may
/// be before it fails, `local` the sorted misses to draw from.
fn all_hold(room: &[f64], l: &[Vec<(usize, f64)>], local: &[f64], draws: usize, dice: &mut Dice) -> f64 {
    // As a normal deviate, each room is one number, found once.
    let n = local.len() as f64;
    let gate: Vec<f64> = room.iter().map(|&r| {
        let p = local.partition_point(|&m| m <= r) as f64 / n;
        let (mut a, mut b) = (-9.0, 9.0);
        for _ in 0..40 { let m = 0.5 * (a + b); if below(m) < p { a = m } else { b = m } }
        a
    }).collect();
    let mut ok = 0;
    for _ in 0..draws {
        let z: Vec<f64> = l.iter().map(|_| dice.normal()).collect();
        ok += l.iter().zip(&gate).all(|(row, &g)| g > 8.9 || row.iter().map(|&(j, a)| a * z[j]).sum::<f64>() <= g) as usize;
    }
    ok as f64 / draws as f64
}

const SIGNAL: f64 = 91.4;
/// Distance over which misses stop being alike, m. Two balloons 193 km apart
/// have a correlation near 0.2 in the first hours, and exp(-193 / 125) is 0.21.
const REACH: f64 = 125e3;

fn round(x: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (x * k).round() / k
}

/// The start and the rate per 1,000 km that best turn supersonic distance into
/// the chance that a whole flight holds, exp(-start - rate * km / 1000). It is
/// fitted to groups of flights, so short flights count as much as long ones.
fn rule(groups: &[(f64, f64)]) -> (f64, f64) {
    let off = |s: f64, r: f64| groups.iter().map(|(km, p)| (p - (-s - r * km / 1000.0).exp()).powi(2)).sum::<f64>();
    let least = |f: &dyn Fn(f64) -> f64| {
        let (mut a, mut b) = (0.0, 2.0);
        for _ in 0..60 {
            let (x, y) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if f(x) < f(y) { b = y } else { a = x }
        }
        0.5 * (a + b)
    };
    let best = |s: f64| least(&|r| off(s, r));
    let s = least(&|s| off(s, best(s)));
    (s, best(s))
}

/// `boom past DIR OUT.json`
pub fn past(dir: &str, out: &str) -> Res<()> {
    let mut files: Vec<String> = std::fs::read_dir(format!("{dir}/noaa")).map_err(|e| e.to_string())?
        .filter_map(|e| Some(e.ok()?.path().to_string_lossy().into_owned())).filter(|p| p.ends_with(".bpg")).collect();
    files.sort();
    let lead = |c: &Case| c.lead.unwrap_or(0);
    let mut all = cases(dir, &files)?;
    all.sort_by_key(|c| (c.day, c.hour, lead(c), c.alt_ft as i64, c.heading as i64, c.station));
    let old: Value = serde_json::from_str(&read("results/forecast.json")?).map_err(|e| e.to_string())?;
    let was = (old["margin"]["base"].as_f64().ok_or("no margin")?, old["margin"]["per_hour"].as_f64().ok_or("no margin")?);
    let care = |l: usize| was.0 + was.1 * l as f64;
    let offered: Vec<&Case> = all.iter().filter(|c| c.forecast > 1.0).collect();
    let table = |keep: &dyn Fn(&Case) -> bool| -> Value {
        let g: Vec<&&Case> = offered.iter().filter(|c| keep(c)).collect();
        if g.is_empty() { return Value::Null }
        let mut d: Vec<f64> = g.iter().map(|c| miss(c)).collect();
        d.sort_by(f64::total_cmp);
        let of = |f: &dyn Fn(&Case) -> bool| round(g.iter().filter(|c| f(c)).count() as f64 / g.len() as f64, 4);
        let hold = |c: &Case| c.forecast - care(lead(c));
        json!({"limits": g.len(), "p50": round(quantile(&d, 0.5), 4), "p95": round(quantile(&d, 0.95), 4), "p99": round(quantile(&d, 0.99), 4),
            "allowance_held": of(&|c| hold(c) <= c.balloon), "lands": of(&|c| c.forecast > c.edge), "lands_with_allowance": of(&|c| hold(c) > c.edge)})
    };
    const LEADS: [usize; 6] = [0, 12, 24, 36, 48, 72];
    let mut seasons = Vec::new();
    for (q, name) in ["January to March", "April to June", "July to September", "October to December"].iter().enumerate() {
        let hours: Vec<Value> = LEADS.iter().map(|&l| json!({"hours_ahead": l, "result": table(&|c| quarter(c.day) == q && lead(c) == l)})).collect();
        seasons.push(json!({"months": name, "all": table(&|c| quarter(c.day) == q && lead(c) > 0), "by_lead": hours,
            "allowance": round_pair(margin(&offered.iter().filter(|c| quarter(c.day) == q && lead(c) > 0).map(|c| (lead(c) as f64, miss(c))).collect::<Vec<_>>()))}));
    }
    let years: Vec<Value> = (2022..=2026).map(|y: i32| json!({"year": y, "winter": table(&|c| date(c.day)[..4] == y.to_string() && quarter(c.day) == 0 && lead(c) > 0),
        "rest": table(&|c| date(c.day)[..4] == y.to_string() && quarter(c.day) > 0 && lead(c) > 0)})).collect();
    let clock: Vec<Value> = [0, 12].map(|h| json!({"hour_utc": h, "result": table(&|c| c.hour == h && lead(c) > 0)})).into();

    // Local misses: the starting weather of a run against the balloon.
    let sorted = |f: &dyn Fn(&Case) -> f64| { let mut v: Vec<f64> = offered.iter().filter(|c| lead(c) == 0).map(|c| f(c)).collect(); v.sort_by(f64::total_cmp); v };
    let (quiet, lands) = (sorted(&|c| miss(c)), sorted(&|c| c.forecast - c.edge));
    let mut pos = Vec::new();
    for (id, ..) in STATIONS { pos.push(coords(&read(&format!("{dir}/USM000{id}-data.txt"))?)?); }

    // How alike misses are at two stations at the same time, by distance apart.
    type Key = (i64, u32, i64, i64, usize);
    let key = |c: &Case| -> Key { (c.day, c.hour, c.alt_ft as i64, c.heading as i64, lead(c)) };
    let mut groups: BTreeMap<Key, Vec<&Case>> = BTreeMap::new();
    for c in &offered { groups.entry(key(c)).or_default().push(c); }
    let alike = |l: usize| -> Vec<Value> {
        let edges = [0.0, 300.0, 500.0, 800.0, 1200.0, 2000.0, 4000.0];
        // Ranks, so that a few huge misses do not decide the answer.
        let mut v: Vec<f64> = offered.iter().filter(|c| lead(c) == l).map(|c| miss(c)).collect();
        v.sort_by(f64::total_cmp);
        let rank = |c: &Case| v.partition_point(|&m| m <= miss(c)) as f64 / v.len() as f64 - 0.5;
        let mut sums = [[0.0; 4]; 6];
        for g in groups.iter().filter(|(k, _)| k.4 == l).map(|(_, g)| g) {
            for (i, a) in g.iter().enumerate() {
                for b in &g[..i] {
                    let d = distance(pos[a.station], pos[b.station]) / 1000.0;
                    let Some(e) = edges.windows(2).position(|w| d >= w[0] && d < w[1]) else { continue };
                    let (x, y) = (rank(a), rank(b));
                    for (s, v) in sums[e].iter_mut().zip([1.0, d, x * y, 0.5 * (x * x + y * y)]) { *s += v; }
                }
            }
        }
        sums.iter().filter(|s| s[0] > 0.0).map(|s| json!({"km": round(s[1] / s[0], 0), "pairs": s[0], "correlation": round(s[2] / s[3], 3)})).collect()
    };
    let alike: Vec<Value> = [0, 24, 48, 72].iter().map(|&l| json!({"hours_ahead": l, "by_distance": alike(l)})).collect();

    // Every station at once, seen and predicted.
    let first: HashMap<(Key, usize), &Case> = offered.iter().filter(|c| lead(c) == 0).map(|c| ((key(c), c.station), *c)).collect();
    let mut dice = Dice(20_261_221);
    let mut at_once = Vec::new();
    for reach in [0.0, REACH, 200e3, 400e3] {
        for l in [24, 48] {
            for (name, local, land) in [("inside the quiet limit", &quiet, false), ("no boom", &lands, true)] {
                let (mut n, mut seen, mut said, mut size) = (0.0, 0.0, 0.0, 0.0);
                for (k, g) in groups.iter().filter(|(k, _)| k.4 == l) {
                    let g: Vec<(&&Case, &Case)> = g.iter().filter_map(|c| Some((c, *first.get(&((k.0, k.1, k.2, k.3, 0), c.station))?))).collect();
                    if g.len() < 5 { continue }
                    let a = care(l);
                    let room: Vec<f64> = g.iter().map(|(c, s)| if c.forecast - a <= 1.0 { 9.0 } else { a - (c.forecast - s.forecast) }).collect();
                    let spots: Vec<_> = g.iter().map(|(c, _)| pos[c.station]).collect();
                    n += 1.0;
                    size += g.len() as f64;
                    seen += g.iter().all(|(c, _)| c.forecast - a <= 1.0 || c.forecast - a <= if land { c.edge } else { c.balloon }) as usize as f64;
                    said += all_hold(&room, &mix(&spots, reach), local, 100, &mut dice);
                }
                at_once.push(json!({"reach_km": reach / 1000.0, "hours_ahead": l, "test": name, "groups": n,
                    "stations": round(size / n, 1), "seen": round(seen / n, 3), "predicted": round(said / n, 3)}));
            }
        }
    }

    // How alike misses are at two places on a route, forecast against the
    // later weather. This shows the short distances the stations cannot.
    let mut legs = legs(dir, &files)?;
    legs.sort_by_key(|x| (x.run, x.lead, x.route, x.alt_ft as i64));
    let near: Vec<Value> = [24, 48, 72].iter().map(|&l| {
        let g: Vec<&Leg> = legs.iter().filter(|x| x.lead == l).collect();
        let fine = |x: &Leg, i: usize| x.forecast[i] > 1.0 && x.miss[i] < 1.0;
        let mut v: Vec<f64> = g.iter().flat_map(|x| (0..x.miss.len()).filter(|&i| fine(x, i)).map(|i| x.miss[i])).collect();
        v.sort_by(f64::total_cmp);
        let rank = |m: f64| v.partition_point(|&a| a <= m) as f64 / v.len() as f64 - 0.5;
        let ranks: Vec<Vec<f64>> = g.iter().map(|x| x.miss.iter().map(|&m| rank(m)).collect()).collect();
        let by: Vec<Value> = [1, 2, 3, 4, 5, 7, 10, 15, 20, 30, 40].iter().map(|&k| {
            let (mut a, mut b) = (0.0, 0.0);
            for (x, r) in g.iter().zip(&ranks) { for i in k..r.len() { if fine(x, i) && fine(x, i - k) {
                a += r[i] * r[i - k];
                b += 0.5 * (r[i] * r[i] + r[i - k] * r[i - k]);
            } } }
            json!({"km": k * 20, "correlation": round(a / b, 3)})
        }).collect();
        json!({"hours_ahead": l, "by_distance": by})
    }).collect();

    // Whole flights. Hour 0 uses the same routes with only the local miss.
    let spots = |k: usize, n: usize| -> Vec<(f64, f64)> { (0..=n).map(|i| along(ROUTES[k].1, ROUTES[k].2, i as f64 / n as f64)).collect() };
    let far: Vec<f64> = ROUTES.iter().map(|r| distance(r.1, r.2) / 1000.0).collect();
    let mixes: Vec<_> = (0..ROUTES.len()).map(|k| mix(&spots(k, line(k).len() - 1), REACH)).collect();
    // How much each place's own miss may be, and 9 where the flight is subsonic.
    let rooms = |x: &Leg, l: usize, a: f64| -> Vec<f64> {
        x.forecast.iter().zip(&x.miss).map(|(f, m)| if f - a <= 1.0 { 9.0 } else if l == 0 { a } else { a - m }).collect()
    };
    let seed = |x: &Leg| Dice((x.run as u64) * 31 + x.route as u64 * 7 + x.alt_ft as u64 + 1);

    // The same flights checked at closer and wider points, a day ahead.
    let day: Vec<&Leg> = legs.iter().filter(|x| x.lead == 24 && x.forecast.iter().any(|f| f - care(24) > 1.0)).collect();
    let mut by_spacing = Vec::new();
    for km in [80.0, 40.0, 20.0, 10.0, 5.0] {
        for reach in [REACH, 200e3] {
            let size = |k: usize| (far[k] / km).ceil() as usize;
            let l: Vec<_> = (0..ROUTES.len()).map(|k| mix(&spots(k, size(k)), reach)).collect();
            let p = spread(&day, |x| {
                let (r, n) = (rooms(x, 24, care(24)), size(x.route));
                let room: Vec<f64> = (0..=n).map(|i| {
                    let at = i as f64 / n as f64 * (r.len() - 1) as f64;
                    let (j, w) = ((at as usize).min(r.len() - 2), at - (at as usize).min(r.len() - 2) as f64);
                    if r[j] >= 9.0 || r[j + 1] >= 9.0 { if w < 0.5 { r[j] } else { r[j + 1] } } else { r[j] + w * (r[j + 1] - r[j]) }
                }).collect();
                Ok(vec![all_hold(&room, &l[x.route], &lands, 100, &mut seed(x))])
            })?;
            by_spacing.push(json!({"km_between_points": km, "reach_km": reach / 1000.0, "no_boom": round(p.iter().sum::<f64>() / p.len() as f64, 3)}));
        }
    }

    let mut flights = Vec::new();
    for l in [0, 24, 48] {
        for more in [0.0, 0.005, 0.01, 0.015, 0.02] {
            let a = care(l) + more;
            let g: Vec<&Leg> = legs.iter().filter(|x| x.lead == l.max(24) && x.forecast.iter().any(|f| f - a > 1.0)).collect();
            let got = |local: &[f64]| spread(&g, |x| {
                let room = rooms(x, l, a);
                // Distance as the planner adds it up, by the end of each step.
                let fast = room[1..].iter().filter(|r| **r < 9.0).count() as f64 * far[x.route] / (room.len() - 1) as f64;
                Ok(vec![(fast, all_hold(&room, &mixes[x.route], local, 100, &mut seed(x)))])
            });
            let (boom, inside) = (got(&lands)?, got(&quiet)?);
            let mean = |v: &[(f64, f64)]| v.iter().map(|x| x.1).sum::<f64>() / v.len() as f64;
            let groups: Vec<_> = [0.0, 500.0, 1000.0, 1500.0, 2000.0, 2500.0, 3000.0, 5000.0].windows(2).filter_map(|w| {
                let g: Vec<(f64, f64)> = boom.iter().copied().filter(|x| x.0 > w[0] && x.0 <= w[1]).collect();
                (g.len() > 20).then(|| (w[1], g.len(), g.iter().map(|x| x.0).sum::<f64>() / g.len() as f64, mean(&g)))
            }).collect();
            let (s, r) = rule(&groups.iter().map(|g| (g.2, g.3)).collect::<Vec<_>>());
            let by_km: Vec<Value> = groups.iter().map(|&(to, n, km, p)| json!({"km_up_to": to, "flights": n, "km": round(km, 0),
                "no_boom": round(p, 3), "rule": round((-s - r * km / 1000.0).exp(), 3)})).collect();
            flights.push(json!({"hours_ahead": l, "allowance": round(a, 4), "extra": more, "flights": g.len(), "supersonic_km": round(boom.iter().map(|x| x.0).sum::<f64>() / g.len() as f64, 0),
                "no_boom": round(mean(&boom), 3), "inside_quiet_limit": round(mean(&inside), 3), "rule": {"start": round(s, 4), "per_1000_km": round(r, 4)}, "by_supersonic_km": by_km}));
        }
    }
    save(out, &json!({"files": files.len(), "limits": all.len(), "limits_above_mach_1": offered.len(), "allowance_used": {"base": was.0, "per_hour": was.1},
        "seasons": seasons, "years": years, "by_hour_of_day": clock, "alike": alike, "alike_on_routes": near, "km_between_points": SPACING / 1000.0, "by_spacing": by_spacing, "stations_at_once": at_once, "reach_km": REACH / 1000.0,
        "routes": ROUTES.iter().map(|r| r.0).collect::<Vec<_>>(), "flights": flights}))
}

fn round_pair(m: (f64, f64)) -> Value {
    json!({"base": round(m.0, 4), "per_hour": round(m.1, 6)})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two places: independent odds multiply, places close together fail together.
    #[test]
    fn joint_chance_lies_between_the_two_simple_answers() {
        let local: Vec<f64> = (0..1000).map(|i| i as f64 / 1000.0).collect();
        let at = |km: f64, reach: f64| {
            let l = mix(&[(40.0, -100.0), (40.0 + km / 111.2, -100.0)], reach);
            all_hold(&[0.9, 0.9], &l, &local, 40_000, &mut Dice(7))
        };
        assert!((at(300.0, 0.0) - 0.81).abs() < 0.01);
        assert!((at(0.1, 1e6) - 0.90).abs() < 0.01);
        let mid = at(200.0, 200e3);
        assert!(mid > 0.82 && mid < 0.89, "{mid}");
    }

    #[test]
    fn the_rule_is_recovered() {
        let f: Vec<(f64, f64)> = (1..9).map(|i| (i as f64 * 500.0, (-0.04 - 0.07 * i as f64 / 2.0).exp())).collect();
        let (s, r) = rule(&f);
        assert!((s - 0.04).abs() < 1e-4 && (r - 0.07).abs() < 1e-4, "{s} {r}");
    }
}
