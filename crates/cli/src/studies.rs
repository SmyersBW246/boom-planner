//! Longer studies on balloon soundings. Each writes one JSON file.
use crate::{fetch, read, Res};
use boom_core::{atmosphere::standard, Buffer, Column, Profile, FT};
use boom_data::{igra, openmeteo};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const SIGNAL: f64 = 91.4;
const CRUISE: f64 = 45_000.0 * FT;
const LEVELS: [f64; 3] = [1.05, 1.10, 1.15];

/// Station, place, latitude, longitude, on the Denver to New York corridor.
const STATIONS: [(&str, &str, f64, f64, bool); 12] = [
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

fn save(path: &str, v: &Value) -> Res<()> {
    std::fs::write(path, format!("{v}\n")).map_err(|e| format!("{path}: {e}"))?;
    println!("wrote {path}");
    Ok(())
}

fn quantile(s: &[f64], q: f64) -> f64 {
    let x = q * (s.len() - 1) as f64;
    let i = (x as usize).min(s.len().saturating_sub(2));
    s[i] + (s[(i + 1).min(s.len() - 1)] - s[i]) * (x - i as f64)
}

/// Small fixed-seed generator, so results repeat exactly.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn day_of_year(m: u32, d: u32) -> usize {
    const DAYS: [usize; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    DAYS[..m as usize - 1].iter().sum::<usize>() + d as usize - 1
}

/// Share of values at or above a Mach number, with a 95% range from
/// resampling whole weeks. Neighbouring days have similar weather, so
/// resampling single soundings would make the range too narrow.
fn share(values: &[(usize, f64)], mach: f64) -> Value {
    let mut weeks: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    for &(slot, v) in values {
        let w = weeks.entry(slot / 14).or_default();
        w.0 += (v >= mach) as u8 as f64;
        w.1 += 1.0;
    }
    let w: Vec<(f64, f64)> = weeks.into_values().collect();
    let ratio = |it: &mut dyn Iterator<Item = (f64, f64)>| {
        let (a, b) = it.fold((0.0, 0.0), |s, x| (s.0 + x.0, s.1 + x.1));
        a / b
    };
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut boot: Vec<f64> =
        (0..2000).map(|_| ratio(&mut (0..w.len()).map(|_| w[rng.below(w.len())]))).collect();
    boot.sort_by(f64::total_cmp);
    json!({"mach": mach, "share": ratio(&mut w.iter().copied()),
           "low": quantile(&boot, 0.025), "high": quantile(&boot, 0.975)})
}

/// `values` holds (slot, limit), slot = 2 x day + (0 for 00 UTC, 1 for 12).
/// Soundings with no safe altitude carry the value 0: not usable.
fn summary(values: &[(usize, f64)]) -> Value {
    let mut s: Vec<f64> = values.iter().map(|v| v.1).collect();
    s.sort_by(f64::total_cmp);
    let mut months = vec![Vec::new(); 12];
    for &(slot, v) in values {
        let m = (1..=12).rev().find(|&m| day_of_year(m, 1) <= slot / 2).unwrap();
        months[m as usize - 1].push(v);
    }
    let months: Vec<Value> = months
        .into_iter()
        .map(|mut m| {
            m.sort_by(f64::total_cmp);
            if m.is_empty() {
                return Value::Null;
            }
            json!({"n": m.len(), "median": quantile(&m, 0.5),
                   "usable": m.iter().filter(|&&v| v >= 1.10).count() as f64 / m.len() as f64})
        })
        .collect();
    let mut series = vec![0; 730];
    for &(slot, v) in values {
        // 1 marks "measured, but no safe speed"; 0 marks "no sounding".
        series[slot] = ((v * 1000.0).round() as i64).max(1);
    }
    json!({
        "n": s.len(), "quantiles": ([0.05, 0.25, 0.5, 0.75, 0.95].map(|q| quantile(&s, q))),
        "shares": LEVELS.map(|m| share(values, m)), "months": months, "series": series,
    })
}

fn limit(p: &Profile, ground: f64, altitude: f64, heading: f64) -> Option<boom_core::Limit> {
    let z = p.cruise_height(altitude).ok()?;
    Some(Column::new(p, ground, z).ok()?.limit(heading, Buffer::Signal(SIGNAL)))
}

pub fn year(dir: &str, out: &str) -> Res<()> {
    let p_top = standard(CRUISE).p;
    let mut stations = Vec::new();
    let mut corridor: [BTreeMap<usize, Vec<f64>>; 2] = Default::default();
    let on = STATIONS.iter().filter(|s| s.4).count();
    for (id, name, lat, lon, along) in STATIONS {
        let text = read(&format!("{dir}/USM000{id}-data.txt"))?;
        let mut rejects: BTreeMap<String, usize> = BTreeMap::new();
        let mut got: [BTreeMap<usize, f64>; 2] = Default::default();
        let (mut all, mut other) = (0, 0);
        let mut last = 0;
        for s in igra::parse(&text, p_top) {
            if s.hour % 12 != 0 {
                other += 1;
                continue;
            }
            all += 1;
            let slot = 2 * day_of_year(s.month, s.day) + (s.hour / 12) as usize;
            last = last.max(slot / 2);
            match s.profile {
                Err(r) => *rejects.entry(format!("{r:?}")).or_default() += 1,
                Ok(p) => {
                    for (k, h) in [90.0, 270.0].into_iter().enumerate() {
                        let l = limit(&p, p.base(), CRUISE, h).ok_or("profile too short")?;
                        got[k].insert(slot, l.mach_buffered.unwrap_or(0.0));
                    }
                }
            }
        }
        let used = got[0].len();
        println!("{name}: {used} of {all} soundings used, rejected {rejects:?}, {other} at other hours");
        if along {
            for k in 0..2 {
                for (&slot, &v) in &got[k] {
                    corridor[k].entry(slot).or_default().push(v);
                }
            }
        }
        let v = got.map(|g| g.into_iter().collect::<Vec<_>>());
        stations.push(json!({"id": id, "name": name, "lat": lat, "lon": lon, "corridor": along,
            "soundings": all, "used": used, "rejected": rejects, "last_day": last,
            "east": summary(&v[0]), "west": summary(&v[1])}));
    }
    // The corridor counts only times when every corridor station reported.
    let worst = corridor.map(|c| {
        c.into_iter()
            .filter(|(_, v)| v.len() == on)
            .map(|(s, v)| (s, v.into_iter().fold(f64::MAX, f64::min)))
            .collect::<Vec<_>>()
    });
    for (d, w) in ["east", "west"].iter().zip(&worst) {
        println!("corridor {d}: {} times, {}", w.len(), json!(LEVELS.map(|m| share(w, m))));
    }
    save(out, &json!({"year": 2026, "altitude_ft": 45000, "signal_m": SIGNAL, "stations": stations,
        "corridor": {"stations": on, "east": summary(&worst[0]), "west": summary(&worst[1])}}))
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

pub fn forecast(dir: &str, out: &str) -> Res<()> {
    let cache = format!("{dir}/forecast");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let p_top = standard(CRUISE).p;
    let (mut diff, mut theory) = (Vec::new(), Vec::new());
    let mut pairs = Vec::new();
    let mut by: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut soundings = 0;
    for (id, name, ..) in STATIONS {
        let text = read(&format!("{dir}/USM000{id}-data.txt"))?;
        let head = text.lines().next().unwrap_or("");
        let coord = |a: usize| head.get(a..).and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse::<f64>().ok());
        let (lat, lon) = (coord(55).ok_or("no latitude")? / 1e4, coord(63).ok_or("no longitude")? / 1e4);
        let balloons = igra::parse(&text, p_top);
        for month in [1, 4, 7, 10] {
            let path = format!("{cache}/{id}-{month:02}.json");
            let body = match std::fs::read_to_string(&path) {
                Ok(b) => b,
                Err(_) => {
                    let b = fetch(&format!("https://historical-forecast-api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&models=gfs_global&wind_speed_unit=ms&start_date=2026-{month:02}-05&end_date=2026-{month:02}-18&hourly={}", openmeteo::variables()))?;
                    openmeteo::parse(&b)?; // refuse to save an error reply
                    std::fs::write(&path, &b).map_err(|e| e.to_string())?;
                    b
                }
            };
            let place = openmeteo::parse(&body)?.remove(0);
            for s in balloons.iter().filter(|s| s.month == month && s.hour % 12 == 0) {
                let Ok(b) = &s.profile else { continue };
                let t = format!("2026-{:02}-{:02}T{:02}:00", s.month, s.day, s.hour);
                let Some(k) = place.times.iter().position(|x| *x == t) else { continue };
                let Ok(f) = &place.hours[k] else { continue };
                let ground = b.base().max(f.base());
                soundings += 1;
                for h in [0.0, 90.0, 180.0, 270.0] {
                    let (Some(x), Some(y)) = (limit(f, ground, CRUISE, h), limit(b, ground, CRUISE, h)) else { continue };
                    theory.push(x.mach_cutoff - y.mach_cutoff);
                    if let (Some(x), Some(y)) = (x.mach_buffered, y.mach_buffered) {
                        diff.push(x - y);
                        by.entry(name.into()).or_default().push(x - y);
                        by.entry(format!("month {month:02}")).or_default().push(x - y);
                        pairs.push(json!([(x * 1000.).round() / 1000., (y * 1000.).round() / 1000.]));
                    }
                }
            }
        }
    }
    let stats = |d: &mut Vec<f64>| {
        d.sort_by(f64::total_cmp);
        let mut a: Vec<f64> = d.iter().map(|x| x.abs()).collect();
        a.sort_by(f64::total_cmp);
        json!({"n": d.len(), "mean": d.iter().sum::<f64>() / d.len() as f64,
            "p2_5": quantile(d, 0.025), "p97_5": quantile(d, 0.975),
            "abs_median": quantile(&a, 0.5), "abs_p90": quantile(&a, 0.9), "abs_p95": quantile(&a, 0.95)})
    };
    let groups: BTreeMap<String, Value> = by.iter_mut().map(|(k, v)| (k.clone(), stats(v))).collect();
    let r = json!({"soundings": soundings, "limit": stats(&mut diff), "theory": stats(&mut theory), "groups": groups, "pairs": pairs});
    println!("{}\n{}", r["limit"], r["theory"]);
    for (k, v) in &groups {
        println!("{k}: mean {:+.4}, 95% within {:.4}", v["mean"].as_f64().unwrap(), v["abs_p95"].as_f64().unwrap());
    }
    save(out, &r)
}
