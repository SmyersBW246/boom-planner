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
/// Kilometres between the places checked along a route, as in the planner.
const SPACING: f64 = 80_000.0;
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
    let t = std::time::Instant::now();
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
    eprintln!("balloons {:?}", t.elapsed());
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

/// Points of a route, 80 km apart, with the course at each.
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
        if lead != 24 && lead != 48 { continue }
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
fn mix(points: &[(f64, f64)], reach: f64) -> Vec<Vec<f64>> {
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
    l
}

/// Share of the normal curve below z (Zelen and Severo, error under 1e-5).
fn below(z: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.33267 * z.abs());
    let p = (-z * z / 2.0).exp() / std::f64::consts::TAU.sqrt() * t * (0.4361836 + t * (-0.1201676 + t * 0.9372980));
    if z > 0.0 { 1.0 - p } else { p }
}

/// Chance that every place holds. `room` is how much each place's own miss may
/// be before it fails, `local` the sorted misses to draw from.
fn all_hold(room: &[f64], l: &[Vec<f64>], local: &[f64], draws: usize, dice: &mut Dice) -> f64 {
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
        ok += l.iter().zip(&gate).all(|(row, &g)| g > 8.9 || row.iter().zip(&z).map(|(a, b)| a * b).sum::<f64>() <= g) as usize;
    }
    ok as f64 / draws as f64
}

const SIGNAL: f64 = 91.4;

/// `boom past DIR OUT.json`
pub fn past(dir: &str, out: &str) -> Res<()> {
    let mut files: Vec<String> = std::fs::read_dir(format!("{dir}/noaa")).map_err(|e| e.to_string())?
        .filter_map(|e| Some(e.ok()?.path().to_string_lossy().into_owned())).filter(|p| p.ends_with(".bpg")).collect();
    files.sort();
    let t = std::time::Instant::now();
    let all = cases(dir, &files)?;
    eprintln!("cases {:?}", t.elapsed());
    let old: Value = serde_json::from_str(&read("results/forecast.json")?).map_err(|e| e.to_string())?;
    let was = (old["margin"]["base"].as_f64().ok_or("no margin")?, old["margin"]["per_hour"].as_f64().ok_or("no margin")?);
    let offered: Vec<&Case> = all.iter().filter(|c| c.forecast > 1.0).collect();
    let lead = |c: &Case| c.lead.unwrap_or(0);
    let table = |keep: &dyn Fn(&Case) -> bool, m: (f64, f64)| -> Value {
        let g: Vec<&&Case> = offered.iter().filter(|c| keep(c)).collect();
        if g.is_empty() { return Value::Null }
        let mut d: Vec<f64> = g.iter().map(|c| miss(c)).collect();
        d.sort_by(f64::total_cmp);
        let of = |f: &dyn Fn(&Case) -> bool| g.iter().filter(|c| f(c)).count() as f64 / g.len() as f64;
        let hold = |c: &Case| c.forecast - m.0 - m.1 * lead(c) as f64;
        json!({"n": g.len(), "p50": quantile(&d, 0.5), "p95": quantile(&d, 0.95), "p99": quantile(&d, 0.99),
            "under": of(&|c| hold(c) <= c.balloon), "lands": of(&|c| c.forecast > c.edge), "lands_with_margin": of(&|c| hold(c) > c.edge)})
    };
    let new = margin(&offered.iter().filter(|c| lead(c) > 0).map(|c| (lead(c) as f64, miss(c))).collect::<Vec<_>>());
    println!("old {was:?} new {new:?} cases {}", offered.len());
    for q in 0..4 {
        for l in [0, 12, 24, 36, 48, 72] {
            println!("q{} +{l:2} h {}", q + 1, table(&|c| quarter(c.day) == q && lead(c) == l, was));
        }
    }

    // Local misses: the starting weather of a run against the balloon.
    let start: Vec<&&Case> = offered.iter().filter(|c| lead(c) == 0).collect();
    let sorted = |f: &dyn Fn(&Case) -> f64| { let mut v: Vec<f64> = start.iter().map(|c| f(c)).collect(); v.sort_by(f64::total_cmp); v };
    let (quiet, lands) = (sorted(&|c| miss(c)), sorted(&|c| c.forecast - c.edge));
    let mut pos = Vec::new();
    for (id, ..) in STATIONS { pos.push(coords(&read(&format!("{dir}/USM000{id}-data.txt"))?)?); }

    // How alike misses are at two stations at the same time, by distance apart.
    type Key = (i64, u32, i64, i64, usize);
    let key = |c: &Case| -> Key { (c.day, c.hour, c.alt_ft as i64, c.heading as i64, lead(c)) };
    let mut groups: HashMap<Key, Vec<&Case>> = HashMap::new();
    for c in &offered { groups.entry(key(c)).or_default().push(c); }
    let alike = |l: usize| -> Vec<Value> {
        let edges = [0.0, 300.0, 500.0, 800.0, 1200.0, 2000.0, 4000.0];
        // Ranks, so that a few huge misses do not decide the answer.
        let mut v: Vec<f64> = offered.iter().filter(|c| lead(c) == l).map(|c| miss(c)).collect();
        v.sort_by(f64::total_cmp);
        let rank = |c: &Case| v.partition_point(|&m| m <= miss(c)) as f64 / v.len() as f64 - 0.5;
        let mut sums = [[0.0; 4]; 6];
        for (k, g) in &groups {
            if k.4 != l { continue }
            for (i, a) in g.iter().enumerate() {
                for b in &g[..i] {
                    let d = distance(pos[a.station], pos[b.station]) / 1000.0;
                    let Some(e) = edges.windows(2).position(|w| d >= w[0] && d < w[1]) else { continue };
                    let (x, y) = (rank(a), rank(b));
                    for (s, v) in sums[e].iter_mut().zip([1.0, d, x * y, 0.5 * (x * x + y * y)]) { *s += v; }
                }
            }
        }
        sums.iter().filter(|s| s[0] > 0.0).map(|s| json!({"km": s[1] / s[0], "pairs": s[0], "alike": s[2] / s[3]})).collect()
    };
    for l in [0, 24, 48, 72] { println!("alike +{l} {}", json!(alike(l))); }

    // Every station at once, seen and predicted.
    let first: HashMap<(Key, usize), &Case> = offered.iter().filter(|c| lead(c) == 0).map(|c| ((key(c), c.station), *c)).collect();
    let mut dice = Dice(20_261_221);
    for reach in [0.0, 200e3, 400e3, 800e3] {
        for l in [24, 48] {
            for (name, local, land) in [("quiet", &quiet, false), ("lands", &lands, true)] {
                let (mut n, mut seen, mut said, mut size) = (0.0, 0.0, 0.0, 0.0);
                for (k, g) in &groups {
                    if k.4 != l { continue }
                    let g: Vec<(&&Case, &Case)> = g.iter().filter_map(|c| Some((c, *first.get(&((k.0, k.1, k.2, k.3, 0), c.station))?))).collect();
                    if g.len() < 5 { continue }
                    let a = was.0 + was.1 * l as f64;
                    let room: Vec<f64> = g.iter().map(|(c, s)| if c.forecast - a <= 1.0 { 9.0 } else { a - (c.forecast - s.forecast) }).collect();
                    let spots: Vec<_> = g.iter().map(|(c, _)| pos[c.station]).collect();
                    n += 1.0;
                    size += g.len() as f64;
                    seen += g.iter().all(|(c, _)| c.forecast - a <= 1.0 || c.forecast - a <= if land { c.edge } else { c.balloon }) as usize as f64;
                    said += all_hold(&room, &mix(&spots, reach), local, 100, &mut dice);
                }
                println!("reach {:.0} km +{l} {name}: {n} groups of {:.1}, all held {:.3}, predicted {:.3}", reach / 1000.0, size / n, seen / n, said / n);
            }
        }
    }
    let t = std::time::Instant::now();
    let legs = legs(dir, &files)?;
    println!("{} flights in {:?}", legs.len(), t.elapsed());
    for l in [24, 48] {
        let a = was.0 + was.1 * l as f64;
        let g: Vec<&Leg> = legs.iter().filter(|x| x.lead == l && x.forecast.iter().any(|f| f - a > 1.0)).collect();
        let worst = |x: &Leg| x.forecast.iter().zip(&x.miss).filter(|(f, _)| **f - a > 1.0).map(|(_, m)| *m).fold(-1.0, f64::max);
        let mut w: Vec<f64> = g.iter().map(|x| worst(x)).collect();
        w.sort_by(f64::total_cmp);
        println!("+{l}: {} flights, all within the allowance of later weather {:.3}, worst miss p50 {:.4} p80 {:.4} p95 {:.4}", g.len(),
            w.iter().filter(|w| **w <= a).count() as f64 / w.len() as f64, quantile(&w, 0.5), quantile(&w, 0.8), quantile(&w, 0.95));
        for reach in [0.0, 200e3, 400e3, 800e3] {
            let mixes: Vec<_> = (0..ROUTES.len()).map(|k| mix(&line(k).iter().map(|p| p.0).collect::<Vec<_>>(), reach)).collect();
            for (name, local) in [("quiet", &quiet), ("lands", &lands)] {
                let p = spread(&g, |x| {
                    let room: Vec<f64> = x.forecast.iter().zip(&x.miss).map(|(f, m)| if f - a <= 1.0 { 9.0 } else { a - m }).collect();
                    let mut dice = Dice((x.run as u64) * 31 + x.route as u64 * 7 + x.alt_ft as u64 + 1);
                    Ok(vec![all_hold(&room, &mixes[x.route], local, 60, &mut dice)])
                })?;
                println!("  reach {:.0} km {name}: whole flight holds {:.3}", reach / 1000.0, p.iter().sum::<f64>() / p.len() as f64);
            }
        }
    }
    let _ = (out, save as fn(&str, &Value) -> Res<()>);
    Ok(())
}
