//! Longer studies on balloon soundings. Each writes one JSON file.
use crate::{fetch, read, Res};
use boom_core::{atmosphere::standard, Buffer, Column, Profile, FT};
use boom_data::{igra, openmeteo};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SIGNAL: f64 = 91.4;
const CRUISE: f64 = 45_000.0 * FT;
const LEVELS: [f64; 3] = [1.05, 1.10, 1.15];

/// Station, place, latitude, longitude, on the Denver to New York corridor.
pub(crate) const STATIONS: [(&str, &str, f64, f64, bool); 12] = [
    ("72562", "North Platte, NE", 41.13, -100.70, true),
    ("74560", "Lincoln, IL", 40.15, -89.34, false),
    ("74455", "Davenport, IA", 41.61, -90.58, true),
    ("72426", "Wilmington, OH", 39.42, -83.82, true),
    ("72520", "Pittsburgh, PA", 40.53, -80.22, true),
    ("72501", "Upton, NY", 40.87, -72.86, true),
    ("72451", "Dodge City, KS", 37.76, -99.97, false),
    ("72456", "Topeka, KS", 39.07, -95.63, false),
    ("72476", "Grand Junction, CO", 39.12, -108.52, false),
    ("72376", "Flagstaff, AZ", 35.23, -111.82, false),
    ("72388", "Las Vegas, NV", 36.05, -115.18, false),
    ("72293", "San Diego, CA", 32.83, -117.12, false),
];

pub(crate) fn save(path: &str, v: &Value) -> Res<()> {
    std::fs::write(path, format!("{v}\n")).map_err(|e| format!("{path}: {e}"))?;
    println!("wrote {path}");
    Ok(())
}

pub(crate) fn quantile(s: &[f64], q: f64) -> f64 {
    let x = q * (s.len() - 1) as f64;
    let i = (x as usize).min(s.len().saturating_sub(2));
    s[i] + (s[(i + 1).min(s.len() - 1)] - s[i]) * (x - i as f64)
}

/// Days since 1 January 1970 (proleptic Gregorian).
pub(crate) fn day_number(y: i32, m: u32, d: u32) -> i64 {
    let (y, m, d) = (y as i64 - (m <= 2) as i64, m as i64, d as i64);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// One balloon time: year, month, day, hour (0 or 12 UTC).
type When = (i32, u32, u32, u32);

pub(crate) fn limit(p: &Profile, ground: f64, altitude: f64, heading: f64) -> Option<boom_core::Limit> {
    let z = p.cruise_height(altitude).ok()?;
    Some(Column::new(p, ground, z).ok()?.limit(heading, Buffer::Signal(SIGNAL)))
}

/// One quiet limit (0 = no quiet speed): year, month, Mach.
type Seen = (i32, u32, f64);

/// Share of the time at `mach` or faster, giving each calendar month equal
/// weight so a season with few balloons does not tilt the answer.
fn share(rows: &[Seen], mach: f64, keep: impl Fn(i32) -> bool) -> f64 {
    let mut months = [(0.0, 0.0); 12];
    for &(y, m, v) in rows {
        if keep(y) {
            let c = &mut months[m as usize - 1];
            c.0 += (v >= mach) as u32 as f64;
            c.1 += 1.0;
        }
    }
    let with: Vec<f64> = months.iter().filter(|c| c.1 > 0.0).map(|c| c.0 / c.1).collect();
    with.iter().sum::<f64>() / with.len() as f64
}

/// Student's t, 97.5%, for 1 to 15 degrees of freedom.
const T975: [f64; 15] = [12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160, 2.145, 2.131];

/// Long-run share with a 95% range. The range comes from leaving out one whole
/// year at a time, because balloons a day apart see much the same weather.
fn long_run(rows: &[Seen], mach: f64) -> [f64; 3] {
    let years: BTreeSet<i32> = rows.iter().map(|r| r.0).collect();
    let n = years.len() as f64;
    let all = share(rows, mach, |_| true);
    let without: Vec<f64> = years.iter().map(|&out| share(rows, mach, |y| y != out)).collect();
    let mean = without.iter().sum::<f64>() / n;
    let se = ((n - 1.0) / n * without.iter().map(|x| (x - mean).powi(2)).sum::<f64>()).sqrt();
    let half = T975[years.len() - 2] * se;
    [all, (all - half).max(0.0), (all + half).min(1.0)]
}

/// A year counts as complete when every month has at least this many times.
const FULL: usize = 15;

fn direction(rows: &[Seen]) -> Value {
    let years: BTreeSet<i32> = rows.iter().map(|r| r.0).collect();
    let by_year: Vec<Value> = years.iter().map(|&y| {
        let mut n = [0; 12];
        rows.iter().filter(|r| r.0 == y).for_each(|r| n[r.1 as usize - 1] += 1);
        json!({"year": y, "n": n.iter().sum::<usize>(), "full": n.iter().all(|&k| k >= FULL), "share": share(rows, 1.10, |x| x == y)})
    }).collect();
    let months: Vec<Value> = (1..=12).map(|m| {
        let mut v: Vec<f64> = rows.iter().filter(|r| r.1 == m).map(|r| r.2).collect();
        v.sort_by(f64::total_cmp);
        if v.is_empty() { return Value::Null; }
        json!({"n": v.len(), "low": quantile(&v, 0.1), "median": quantile(&v, 0.5), "high": quantile(&v, 0.9),
            "usable": v.iter().filter(|x| **x >= 1.10).count() as f64 / v.len() as f64})
    }).collect();
    let shares: Vec<Value> = LEVELS.iter().map(|&l| {
        let [share, low, high] = long_run(rows, l);
        json!({"mach": l, "share": share, "low": low, "high": high})
    }).collect();
    json!({"n": rows.len(), "shares": shares, "years": by_year, "months": months})
}

/// How often each speed was quiet, from every usable 00 and 12 UTC balloon.
pub fn years(dir: &str, out: &str) -> Res<()> {
    let p_top = standard(CRUISE).p;
    let on = STATIONS.iter().filter(|s| s.4).count();
    let done: Vec<Res<_>> = std::thread::scope(|sc| {
        let jobs: Vec<_> = STATIONS.iter().map(|&(id, ..)| sc.spawn(move || -> Res<_> {
            let text = read(&format!("{dir}/USM000{id}-data.txt"))?;
            let mut got: BTreeMap<When, [f64; 2]> = BTreeMap::new();
            let (mut flown, mut rejected) = (0, BTreeMap::<String, usize>::new());
            for s in igra::parse(&text, p_top) {
                if s.hour % 12 != 0 { continue; }
                flown += 1;
                let p = match s.profile {
                    Ok(p) => p,
                    Err(e) => { *rejected.entry(format!("{e:?}")).or_default() += 1; continue }
                };
                let mut v = [0.0; 2];
                for (k, h) in [90.0, 270.0].into_iter().enumerate() {
                    v[k] = limit(&p, p.base(), CRUISE, h).ok_or("profile too short")?.mach_buffered.unwrap_or(0.0);
                }
                got.insert((s.year, s.month, s.day, s.hour), v);
            }
            Ok((got, flown, rejected))
        })).collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    let place = |rows: &BTreeMap<When, [f64; 2]>| {
        let side = |k: usize| direction(&rows.iter().map(|(w, v)| (w.0, w.1, v[k])).collect::<Vec<_>>());
        json!({"east": side(0), "west": side(1)})
    };
    let mut all: BTreeMap<When, Vec<[f64; 2]>> = BTreeMap::new();
    let mut stations = Vec::new();
    for (r, st) in done.into_iter().zip(STATIONS) {
        let (got, flown, rejected) = r?;
        let mut v = place(&got);
        v["id"] = json!(st.0);
        v["name"] = json!(st.1);
        v["corridor"] = json!(st.4);
        v["flown"] = json!(flown);
        v["rejected"] = json!(rejected);
        stations.push(v);
        if st.4 {
            for (w, x) in got { all.entry(w).or_default().push(x); }
        }
    }
    let worst: BTreeMap<When, [f64; 2]> = all.into_iter().filter(|x| x.1.len() == on)
        .map(|(w, v)| (w, v.iter().fold([f64::MAX; 2], |a, b| [a[0].min(b[0]), a[1].min(b[1])]))).collect();
    let (first, last) = (worst.keys().next().ok_or("no shared times")?.0, worst.keys().last().unwrap().0);
    let corridor = place(&worst);
    for d in ["east", "west"] {
        println!("{d}: {} times, {}", corridor[d]["n"], corridor[d]["shares"]);
        for y in corridor[d]["years"].as_array().unwrap() { println!("  {y}"); }
    }
    save(out, &json!({"altitude_ft": 45_000, "first": first, "last": last, "corridor": corridor, "stations": stations}))
}

/// FaINT Table 1 and Table 3: flight, November day, Mach, pressure altitude
/// (ft), heading, and threshold Mach minus flown Mach.
const FAINT: [(u32, u32, f64, f64, f64, f64); 31] = [
    (1, 5, 1.171, 38760., 262., 0.004507), (1, 5, 1.162, 39190., 259., 0.013432),
    (1, 5, 1.160, 39160., 260., 0.024532), (1, 5, 1.168, 39250., 261., 0.025725),
    (1, 5, 1.167, 39260., 261., 0.011748), (1, 5, 1.174, 38930., 261., -0.000925),
    (2, 5, 1.154, 39080., 259., 0.026728), (2, 5, 1.172, 39210., 262., 0.001245),
    (2, 5, 1.165, 39030., 262., 0.018382), (2, 5, 1.154, 39090., 259., 0.025560),
    (2, 5, 1.157, 39080., 260., 0.021766), (2, 5, 1.160, 39140., 260., 0.017678),
    (3, 6, 1.152, 36060., 259., 0.016286), (3, 6, 1.156, 36080., 260., 0.017097),
    (3, 6, 1.164, 36390., 259., 0.001667), (3, 6, 1.154, 36230., 260., 0.017698),
    (3, 6, 1.159, 36250., 257., 0.010034), (3, 6, 1.159, 36190., 257., 0.008703),
    (4, 6, 1.128, 34410., 257., 0.047163), (4, 6, 1.148, 35630., 258., 0.022249),
    (4, 6, 1.132, 36450., 259., 0.027549), (4, 6, 1.135, 37060., 258., 0.033654),
    (4, 6, 1.160, 36290., 258., 0.004017), (4, 6, 1.165, 35990., 259., -0.000123),
    (4, 6, 1.133, 35350., 259., 0.033931), (5, 7, 1.135, 35970., 256., 0.025571),
    (5, 7, 1.141, 36150., 258., 0.020024), (5, 7, 1.137, 35860., 259., 0.026920),
    (5, 7, 1.142, 36000., 260., 0.022048), (5, 7, 1.168, 36370., 258., -0.000059),
    (5, 7, 1.164, 35490., 261., -0.002044),
];

pub fn faint(file: &str, out: &str) -> Res<()> {
    let text = read(file)?;
    // Only the test week: the file holds decades.
    let start = text.find("#USM00072381 2012 11 05").ok_or("no 2012 soundings in this file")?;
    let end = text[start..].find("#USM00072381 2012 11 08").map_or(text.len(), |e| start + e);
    let soundings = igra::parse(&text[start..end], standard(39_300.0 * FT).p);
    for s in &soundings {
        println!("Nov {} {:02} UTC: {}", s.day, s.hour, s.profile.as_ref().map_or_else(|e| format!("{e:?}"), |p| format!("{} levels", p.levels().len())));
    }
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for (flight, day, mach, hp, heading, margin) in FAINT {
        let published = mach + margin;
        let each: Vec<Value> = soundings
            .iter()
            .filter(|s| s.day == day)
            .filter_map(|s| {
                let p = s.profile.as_ref().ok()?;
                Some(json!([s.hour, limit(p, p.base(), hp * FT, heading)?.mach_cutoff]))
            })
            .collect();
        let m: Vec<f64> = each.iter().map(|e| e[1].as_f64().unwrap()).collect();
        if m.is_empty() {
            continue;
        }
        let ours = m.iter().sum::<f64>() / m.len() as f64;
        errors.push(ours - published);
        println!("flight {flight} published {published:.4} ours {ours:.4} difference {:+.4}  {}", ours - published, json!(each));
        rows.push(json!({"flight": flight, "day": day, "hp_ft": hp, "heading": heading, "flown": mach,
            "published": published, "ours": ours, "by_sounding": each}));
    }
    let n = errors.len() as f64;
    let mean = errors.iter().sum::<f64>() / n;
    let rms = (errors.iter().map(|e| e * e).sum::<f64>() / n).sqrt();
    let worst = errors.iter().fold(0.0_f64, |m, e| m.max(e.abs()));
    println!("{n} passes: mean {mean:+.4}, rms {rms:.4}, largest {worst:.4}");
    save(out, &json!({"passes": rows, "mean": mean, "rms": rms, "largest": worst}))
}

/// Latitude and longitude from a station's newest sounding.
pub(crate) fn coords(text: &str) -> Res<(f64, f64)> {
    let head = &text[text.rfind("\n#").ok_or("no soundings")? + 1..];
    let get = |a: usize| head.get(a..).and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse::<f64>().ok());
    Ok((get(55).ok_or("no latitude")? / 1e4, get(63).ok_or("no longitude")? / 1e4))
}

/// Forecast runs kept with a known start time: every eighth day at 00 UTC from
/// the first one Open-Meteo still serves.
fn runs() -> Vec<String> {
    let first = day_number(2026, 4, 5);
    (0..32).map(|k| date(first + 8 * k)).collect()
}

pub(crate) fn date(day: i64) -> String {
    // Civil date from day number (inverse of `day_number`).
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{:02}", yoe + era * 400 + (m <= 2) as i64, doy - (153 * mp + 2) / 5 + 1)
}

/// Downloads the forecasts the error study needs, skipping files already here.
/// The free service counts each place and block of ten variables, so this
/// waits between requests to stay well under its hourly limit.
pub fn download(dir: &str) -> Res<()> {
    let cache = format!("{dir}/forecast");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let mut places = Vec::new();
    for (id, ..) in STATIONS {
        places.push(coords(&read(&format!("{dir}/USM000{id}-data.txt"))?)?);
    }
    let list = |f: &dyn Fn(&(f64, f64)) -> f64| places.iter().map(|p| f(p).to_string()).collect::<Vec<_>>().join(",");
    let common = format!("latitude={}&longitude={}&models=gfs_global&wind_speed_unit=ms", list(&|p| p.0), list(&|p| p.1));
    let (full, archived) = (openmeteo::variables(), openmeteo::variables_archived());
    let mut jobs: Vec<(String, String)> = runs()
        .into_iter()
        .map(|d| (format!("run-{d}.json"), format!("https://single-runs-api.open-meteo.com/v1/forecast?{common}&hourly={archived}&run={d}T00:00&forecast_days=3")))
        .collect();
    for y in 2021..=2026 {
        // Pressure levels are missing from the archive before spring 2021.
        for m in [1, 4, 7, 10].into_iter().filter(|m| (y, *m) > (2021, 1)) {
            jobs.push((format!("past-{y}-{m:02}.json"), format!("https://historical-forecast-api.open-meteo.com/v1/forecast?{common}&hourly={full}&start_date={y}-{m:02}-05&end_date={y}-{m:02}-18")));
        }
    }
    for (name, url) in jobs {
        let path = format!("{cache}/{name}");
        if std::path::Path::new(&path).exists() {
            continue;
        }
        let body = fetch(&url)?;
        let run = name.starts_with("run");
        let got = if run { openmeteo::parse_archived(&body)? } else { openmeteo::parse(&body)? };
        if got.len() != STATIONS.len() {
            return Err(format!("{name}: {} places", got.len()));
        }
        std::fs::write(&path, &body).map_err(|e| e.to_string())?;
        println!("{name}: {} of {} hours usable", got.iter().flat_map(|p| &p.hours).filter(|h| h.is_ok()).count(), got.iter().map(|p| p.hours.len()).sum::<usize>());
        std::thread::sleep(std::time::Duration::from_secs(if run { 60 } else { 100 }));
    }
    Ok(())
}

/// How much the limit moves when a forecast has only the archived levels.
pub fn thin(files: &[String]) -> Res<()> {
    for alt in [35_000.0, 45_000.0, 55_000.0] {
        let (mut d, mut lost) = (Vec::new(), 0);
        for f in files {
            let text = read(f)?;
            for (a, b) in openmeteo::parse(&text)?.iter().zip(openmeteo::parse_archived(&text)?) {
                for (x, y) in a.hours.iter().zip(&b.hours).step_by(6) {
                    let (Ok(x), Ok(y)) = (x, y) else { continue };
                    for h in [0.0, 90.0, 180.0, 270.0] {
                        let (Some(x), Some(y)) = (limit(x, x.base(), alt * FT, h), limit(y, y.base(), alt * FT, h)) else { continue };
                        match (x.mach_buffered, y.mach_buffered) {
                            (Some(x), Some(y)) => d.push(y - x),
                            (None, None) => {}
                            _ => lost += 1,
                        }
                    }
                }
            }
        }
        d.sort_by(f64::total_cmp);
        let n = d.len() as f64;
        println!("{alt} ft: n {n}, mean {:+.4}, rms {:.4}, 2.5% {:+.4}, 97.5% {:+.4}, only one has a limit {lost}",
            d.iter().sum::<f64>() / n, (d.iter().map(|x| x * x).sum::<f64>() / n).sqrt(), quantile(&d, 0.025), quantile(&d, 0.975));
    }
    Ok(())
}

/// One forecast limit and what a balloon then found. 0 means no quiet speed.
pub(crate) struct Case {
    /// Hours from the start of the forecast run; `None` for the archive that
    /// joins the first hours of each run.
    pub(crate) lead: Option<usize>,
    pub(crate) station: usize,
    pub(crate) heading: f64,
    pub(crate) day: i64,
    pub(crate) hour: u32,
    pub(crate) alt_ft: f64,
    pub(crate) forecast: f64,
    pub(crate) balloon: f64,
    /// The balloon's edge with no margin: above it the boom lands.
    pub(crate) edge: f64,
}

pub(crate) const ALTS: [f64; 3] = [35_000.0, 45_000.0, 55_000.0];

/// Every balloon that matches a downloaded forecast hour.
fn cases(dir: &str) -> Res<Vec<Case>> {
    let mut files: Vec<(bool, Vec<openmeteo::Place>)> = Vec::new();
    for e in std::fs::read_dir(format!("{dir}/forecast")).map_err(|e| e.to_string())? {
        let path = e.map_err(|e| e.to_string())?.path();
        let run = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("run"));
        let text = read(&path.to_string_lossy())?;
        files.push((run, if run { openmeteo::parse_archived(&text)? } else { openmeteo::parse(&text)? }));
    }
    let files = &files;
    let done: Vec<Res<Vec<Case>>> = std::thread::scope(|sc| {
        let jobs: Vec<_> = STATIONS.iter().enumerate().map(|(station, (id, ..))| sc.spawn(move || {
            let text = read(&format!("{dir}/USM000{id}-data.txt"))?;
            let text = &text[text.find(&format!("#USM000{id} 2021")).ok_or("no 2021 balloons")?..];
            let mut out = Vec::new();
            for alt_ft in ALTS {
                let balloons: BTreeMap<String, _> = igra::parse(text, standard(alt_ft * FT).p).into_iter()
                    .map(|s| (format!("{}-{:02}-{:02}T{:02}:00", s.year, s.month, s.day, s.hour), s)).collect();
                for (run, places) in files {
                    let place = &places[station];
                    for (k, t) in place.times.iter().enumerate() {
                        let (Some(s), Ok(f)) = (balloons.get(t), &place.hours[k]) else { continue };
                        let Ok(b) = &s.profile else { continue };
                        let ground = b.base().max(f.base());
                        for heading in [0.0, 90.0, 180.0, 270.0] {
                            let (Some(x), Some(y)) = (limit(f, ground, alt_ft * FT, heading), limit(b, ground, alt_ft * FT, heading)) else { continue };
                            out.push(Case {
                                lead: run.then_some(k), station, heading, day: day_number(s.year, s.month, s.day), hour: s.hour, alt_ft,
                                forecast: x.mach_buffered.unwrap_or(0.0), balloon: y.mach_buffered.unwrap_or(0.0), edge: y.mach_offtrack,
                            });
                        }
                    }
                }
            }
            Ok(out)
        })).collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    let mut all = Vec::new();
    for d in done { all.extend(d?); }
    Ok(all)
}

/// How far the forecast was too fast. A balloon with no quiet speed at all
/// counts as a miss of a full Mach number, so it always exceeds the margin.
pub(crate) fn miss(c: &Case) -> f64 {
    if c.balloon > 0.0 { c.forecast - c.balloon } else { 1.0 }
}

/// Margin `base + per_hour * lead` that 95% of misses stay under, by the
/// usual quantile-regression loss.
pub(crate) fn margin(rows: &[(f64, f64)]) -> (f64, f64) {
    let loss = |a: f64, b: f64| rows.iter().map(|&(l, m)| { let r = m - a - b * l; if r > 0.0 { 0.95 * r } else { -0.05 * r } }).sum::<f64>();
    (0..=60).map(|k| {
        let b = k as f64 * 1e-5;
        let mut r: Vec<f64> = rows.iter().map(|(l, m)| m - b * l).collect();
        r.sort_by(f64::total_cmp);
        (quantile(&r, 0.95), b)
    }).min_by(|x, y| loss(x.0, x.1).total_cmp(&loss(y.0, y.1))).unwrap_or((0.0, 0.0))
}

/// Forecast limits against balloon limits, by hours ahead. Only cases where
/// the forecast offered a quiet speed above Mach 1 count.
pub fn forecast(dir: &str, out: &str) -> Res<()> {
    let all = cases(dir)?;
    let offered: Vec<&Case> = all.iter().filter(|c| c.forecast > 1.0).collect();
    let runs: Vec<&Case> = offered.iter().copied().filter(|c| c.lead.is_some()).collect();
    let past: Vec<&Case> = offered.iter().copied().filter(|c| c.lead.is_none()).collect();
    // Runs start 8 days apart and last 3, so the start day is unique per run.
    let start = |c: &Case| (c.day * 24 + c.hour as i64 - c.lead.unwrap_or(0) as i64).div_euclid(24);
    let mut starts: Vec<i64> = runs.iter().map(|c| start(c)).collect();
    starts.sort();
    starts.dedup();
    if starts.len() < 4 {
        return Err("too few forecasts downloaded".into());
    }
    let rows = |keep: &dyn Fn(&Case) -> bool| -> Vec<(f64, f64)> { runs.iter().filter(|c| keep(c)).map(|c| (c.lead.unwrap_or(0) as f64, miss(c))).collect() };
    let under = |r: &[(f64, f64)], (a, b): (f64, f64)| r.iter().filter(|(l, m)| *m <= a + b * l).count() as f64 / r.len() as f64;
    let fit = margin(&rows(&|_| true));
    // Margin set without a run, or without a station, then tried on it.
    let held = |groups: usize, group: &dyn Fn(&Case) -> usize| {
        let mut each: Vec<f64> = Vec::new();
        let (mut hit, mut n) = (0.0, 0.0);
        for g in 0..groups {
            let test = rows(&|c| group(c) == g);
            if test.is_empty() { continue }
            let share = under(&test, margin(&rows(&|c| group(c) != g)));
            hit += share * test.len() as f64;
            n += test.len() as f64;
            each.push(share);
        }
        each.sort_by(f64::total_cmp);
        json!({"under": hit / n, "worst": each[0], "groups": each.len()})
    };
    let summary = |g: &[&Case]| {
        let mut m: Vec<f64> = g.iter().map(|c| miss(c)).collect();
        m.sort_by(f64::total_cmp);
        let n = m.len() as f64;
        json!({"n": m.len(), "p5": quantile(&m, 0.05), "p50": quantile(&m, 0.5), "p95": quantile(&m, 0.95),
            "over": g.iter().filter(|c| miss(c) > 0.0).count() as f64 / n,
            "lands": g.iter().filter(|c| c.forecast > c.edge).count() as f64 / n,
            "lands_with_margin": g.iter().filter(|c| c.forecast - fit.0 - fit.1 * c.lead.unwrap_or(6) as f64 > c.edge).count() as f64 / n})
    };
    let pick = |f: &dyn Fn(&Case) -> bool| -> Vec<&Case> { runs.iter().copied().filter(|c| f(c)).collect() };
    let leads: Vec<Value> = (0..6).map(|k| { let mut v = summary(&pick(&|c| c.lead.unwrap_or(0) / 12 == k)); v["from_h"] = json!(k * 12); v }).collect();
    let alts: Vec<Value> = ALTS.iter().map(|&a| { let mut v = summary(&pick(&|c| c.alt_ft == a)); v["alt_ft"] = json!(a); v }).collect();
    // How often the allowance held in part of the archive, which joins the
    // first hours of each run.
    let archive = |keep: &dyn Fn(&str) -> bool| -> Option<Value> {
        let g: Vec<&Case> = past.iter().copied().filter(|c| keep(&date(c.day))).collect();
        (!g.is_empty()).then(|| {
            let ok = g.iter().filter(|c| miss(c) <= fit.0 + fit.1 * 6.0).count() as f64 / g.len() as f64;
            let mut v = summary(&g);
            v["under"] = json!(ok);
            v
        })
    };
    let years: BTreeMap<String, Value> = (2021..=2026).filter_map(|y| Some((y.to_string(), archive(&|d| d.starts_with(&y.to_string()))?))).collect();
    // The 32 runs hold no January to March, so the archive is the only test there.
    let quarters: BTreeMap<String, Value> = (0..4).filter_map(|q| Some((format!("months {} to {}", 3 * q + 1, 3 * q + 3), archive(&|d| (d[5..7].parse::<usize>().unwrap_or(1) - 1) / 3 == q)?))).collect();
    let mut flights: Vec<(usize, i64, u32)> = all.iter().map(|c| (c.station, c.day, c.hour)).collect();
    flights.sort();
    flights.dedup();
    save(out, &json!({
        "balloons": flights.len(), "runs": starts.len(), "limits": all.len(),
        "not_offered": 1.0 - offered.len() as f64 / all.len() as f64,
        "margin": {"base": fit.0, "per_hour": fit.1, "share": 0.95},
        "held_out": {"runs": held(starts.len(), &|c| starts.binary_search(&start(c)).unwrap_or(0)), "stations": held(STATIONS.len(), &|c| c.station)},
        "leads": leads, "altitudes": alts, "years": years, "quarters": quarters,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_go_both_ways() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(day_number(2026, 4, 5), 20_548);
        assert_eq!(date(day_number(2024, 2, 28) + 1), "2024-02-29");
        for d in 16_000..21_000 {
            let s = date(d);
            let n = |a: usize, b: usize| s[a..b].parse::<u32>().unwrap();
            assert_eq!(day_number(n(0, 4) as i32, n(5, 7), n(8, 10)), d, "{s}");
        }
    }

    #[test]
    fn margin_grows_with_the_hours_ahead() {
        // Misses spread evenly from 0 to 0.02 + 0.0003 per hour: 95% lie
        // under 0.95 of that line.
        let rows: Vec<(f64, f64)> = (0..72).flat_map(|l| (0..200).map(move |k| (l as f64, (k as f64 + 0.5) / 200.0 * (0.02 + 0.0003 * l as f64)))).collect();
        let (a, b) = margin(&rows);
        assert!((a - 0.019).abs() < 3e-4 && (b - 2.85e-4).abs() < 1.1e-5, "{a} {b}");
    }

    #[test]
    fn a_balloon_with_no_quiet_speed_is_always_a_miss() {
        let c = Case { lead: Some(0), station: 0, heading: 0.0, day: 0, hour: 0, alt_ft: 45_000.0, forecast: 1.1, balloon: 0.0, edge: 1.05 };
        assert_eq!(miss(&c), 1.0);
        assert!((miss(&Case { balloon: 1.08, ..c }) - 0.02).abs() < 1e-12);
    }

    #[test]
    fn months_count_equally() {
        // January always fast (one time), July never (three times).
        let rows = [(2020, 1, 1.2), (2020, 7, 1.0), (2020, 7, 0.0), (2020, 7, 1.0)];
        assert_eq!(share(&rows, 1.10, |_| true), 0.5);
    }

    #[test]
    fn range_matches_the_usual_mean_formula() {
        // One month, equal counts: leaving out years gives the textbook
        // standard error of a mean. Yearly shares here are 0, 0.5 and 1.
        let rows: Vec<Seen> = [(2020, [1.0, 1.0]), (2021, [1.0, 1.2]), (2022, [1.2, 1.2])].iter().flat_map(|&(y, v)| v.map(|m| (y, 1, m))).collect();
        let [mid, low, high] = long_run(&rows, 1.10);
        assert_eq!((mid, low, high), (0.5, 0.0, 1.0)); // 0.5 +- 4.303 * 0.2887, cut to 0..1
        let narrow: Vec<Seen> = (2016..2026).flat_map(|y| (0..100).map(move |k| (y, 1, if k < 50 + (y % 2) * 2 { 1.2 } else { 1.0 }))).collect();
        let [mid, low, high] = long_run(&narrow, 1.10);
        let se = 0.01 * (10.0_f64 / 9.0).sqrt() / 10.0_f64.sqrt();
        assert!((mid - 0.51).abs() < 1e-12 && (high - mid - 2.262 * se).abs() < 1e-9 && (mid - low - 2.262 * se).abs() < 1e-9);
    }
}
