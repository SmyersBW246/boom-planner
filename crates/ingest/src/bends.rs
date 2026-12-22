//! What bending the path has been worth on old forecasts, and whether a bent
//! path is any more likely to meet a limit that the forecast put too high.
use crate::Res;
use boom_data::grid::{stamp, Hour};
use boom_data::planner::Planner;
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

type Place = (f64, f64);
const ROUTES: [(&str, Place, Place); 6] = [
    ("Los Angeles and New York", (33.94, -118.41), (40.64, -73.78)),
    ("Boston and San Francisco", (42.36, -71.01), (37.62, -122.38)),
    ("Seattle and Miami", (47.45, -122.31), (25.79, -80.29)),
    ("Denver and New York", (39.86, -104.67), (40.64, -73.78)),
    ("Chicago and Los Angeles", (41.98, -87.90), (33.94, -118.41)),
    ("Dallas and Washington", (32.90, -97.04), (38.94, -77.46)),
];
const HOURS: i64 = 12;
const WORKERS: usize = 14;

/// One weather file standing still for the whole flight.
fn still(path: &Path, terrain: &[u8]) -> Res<Planner> {
    let packed = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut b = Vec::new();
    GzDecoder::new(&packed[..]).read_to_end(&mut b).map_err(|e| e.to_string())?;
    let mut h = Hour::decode(&b)?;
    let first = h.valid;
    let mut p = Planner::new();
    p.add_terrain(terrain)?;
    p.call(&json!({ "op": "forecast", "first": first, "count": HOURS }).to_string());
    for k in 0..HOURS {
        h.valid = first + 3600 * k;
        p.add_hour(&h.encode()?)?;
    }
    Ok(p)
}

fn ask(p: &mut Planner, q: Value) -> Res<Value> {
    let r: Value = serde_json::from_str(&p.call(&q.to_string())).map_err(|e| e.to_string())?;
    match r["error"].as_str() { Some(e) => Err(e.into()), None => Ok(r) }
}

/// A supersonic point. A place where the later weather allows no supersonic
/// speed has no miss and counts as over.
struct Spot { miss: Option<f64>, over_quiet: bool, lands: bool, km: f64 }
type Points = Vec<Spot>;

struct Flight { month: usize, route: usize, back: bool, care: f64, direct: f64, best: f64, short: Points, bent: Points }

fn points(plan: &Value, after: &Value) -> Points {
    let (a, b) = (plan["points"].as_array().unwrap(), after["points"].as_array().unwrap());
    let mut last = 0.0;
    a.iter().zip(b).filter_map(|(x, y)| {
        let (km, flown) = (x["km"].as_f64()?, x["flown"].as_f64()?);
        let step = km - std::mem::replace(&mut last, km);
        if flown <= 1.0 { return None; }
        let real = |k: &str| y["limit"][k].as_f64().filter(|m| *m > 1.0);
        Some(Spot { miss: real("buffered").and_then(|r| Some(x["limit"]["buffered"].as_f64()? - r)),
            over_quiet: real("buffered").is_none_or(|r| flown > r), lands: real("offtrack").is_none_or(|r| flown > r), km: step })
    }).collect()
}

fn sums(all: &[&Points]) -> Value {
    let p: Vec<_> = all.iter().flat_map(|v| v.iter()).collect();
    let km: f64 = p.iter().map(|x| x.km).sum();
    let mut miss: Vec<f64> = p.iter().map(|x| x.miss.unwrap_or(1.0)).collect();
    miss.sort_by(f64::total_cmp);
    let known: Vec<f64> = p.iter().filter_map(|x| x.miss).collect();
    let r = |x: f64, d: f64| (x * d).round() / d + 0.0;
    let share = |t: fn(&Spot) -> bool| json!({ "km": r(p.iter().filter(|x| t(x)).map(|x| x.km).sum::<f64>() / km, 1e5),
        "flights": r(all.iter().filter(|v| v.iter().any(t)).count() as f64 / all.len() as f64, 1e3) });
    json!({ "flights": all.len(), "supersonic_km": r(km / all.len() as f64, 1.0), "over_quiet_limit": share(|x| x.over_quiet), "boom_lands": share(|x| x.lands),
        "mean_miss": r(known.iter().sum::<f64>() / known.len() as f64, 1e4), "miss_95": r(miss[(miss.len() * 95 / 100).min(miss.len() - 1)], 1e4) })
}

/// `boom-ingest bends DIR OUT.json`, with DIR from `boom-ingest past`.
pub fn bends(dir: &str, out: &str) -> Res<()> {
    let read = |p: &str| std::fs::read(p).map_err(|e| format!("{p}: {e}"));
    let terrain = read("web/data/terrain.bin")?;
    let planes: Value = serde_json::from_slice(&read("web/data/aircraft.json")?).map_err(|e| e.to_string())?;
    let craft = planes.as_array().and_then(|a| a.iter().find(|p| p["id"] == "concorde")).ok_or("no Concorde")?;
    let margin: Value = serde_json::from_slice::<Value>(&read("results/forecast.json")?).map_err(|e| e.to_string())?["margin"].clone();
    let mut names: Vec<String> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with("-f024.bpg")).collect();
    names.sort();
    let (next, done, bad) = (AtomicUsize::new(0), Mutex::new(Vec::new()), AtomicUsize::new(0));
    let one = |n: usize| -> Res<Vec<Flight>> {
        let mut plan = still(&Path::new(dir).join(&names[n]), &terrain)?;
        let day = plan_day(&names[n])?;
        let mut after = still(&Path::new(dir).join(format!("{}00-f000.bpg", stamp(day)[..10].replace('-', ""))), &terrain)?;
        let mut flights = Vec::new();
        for (route, (_, a, b)) in ROUTES.iter().enumerate() {
            let back = (n + route) % 2 == 1;
            let stops = if back { json!([b, a]) } else { json!([a, b]) };
            for care in [0.015, 0.0] {
                let q = |op: &str| json!({ "op": op, "hour": 0, "alt_ft": 40e3, "signal_m": 91.4, "step_m": 100, "craft": craft, "fields_ft": [null, null],
                    "allowance": { "base": margin["base"].as_f64().unwrap_or(0.0) + care, "per_hour": margin["per_hour"], "age_h": 24 } });
                let fly = |plan: &mut Planner, after: &mut Planner, bends: &Value| -> Res<Points> {
                    let mut path = json!({ "op": "path", "stops": stops });
                    if bends.is_array() { path["bends"] = bends.clone(); }
                    ask(plan, path.clone())?;
                    ask(after, path)?;
                    Ok(points(&ask(plan, q("flight"))?, &ask(after, q("flight"))?))
                };
                let short = fly(&mut plan, &mut after, &Value::Null)?;
                let r = ask(&mut plan, q("bend"))?;
                let (direct, best) = (r["minutes_direct"].as_f64().ok_or("no time")?, r["minutes"].as_f64().ok_or("no time")?);
                let bent = if r["bends"].is_array() { fly(&mut plan, &mut after, &r["bends"])? } else { Vec::new() };
                flights.push(Flight { month: stamp(day)[5..7].parse().unwrap_or(0), route, back, care, direct, best: if r["bends"].is_array() { best } else { direct }, short, bent });
            }
        }
        Ok(flights)
    };
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                if n >= names.len() { break; }
                match one(n) {
                    Ok(f) => done.lock().unwrap().extend(f),
                    Err(e) => { bad.fetch_add(1, Ordering::Relaxed); eprintln!("{}: {e}", names[n]); }
                }
            });
        }
    });
    let all = done.into_inner().map_err(|e| e.to_string())?;
    let r = |x: f64| (x * 100.0).round() / 100.0;
    let gains = |f: &[&Flight]| {
        let mut g: Vec<f64> = f.iter().map(|f| f.direct - f.best).filter(|g| *g > 0.0).collect();
        g.sort_by(f64::total_cmp);
        json!({ "flights": f.len(), "bent": r(g.len() as f64 / f.len().max(1) as f64), "typical_gain_min": g.get(g.len() / 2).map(|x| r(*x)), "gain_95_min": g.get(g.len() * 95 / 100).map(|x| r(*x)), "most_min": g.last().map(|x| r(*x)) })
    };
    let mut rows = Vec::new();
    for care in [0.015, 0.0] {
        let f: Vec<&Flight> = all.iter().filter(|f| f.care == care).collect();
        let pick = |t: &dyn Fn(&Flight) -> bool| gains(&f.iter().copied().filter(|f| t(f)).collect::<Vec<_>>());
        let bent: Vec<&Flight> = f.iter().copied().filter(|f| !f.bent.is_empty() && !f.short.is_empty()).collect();
        rows.push(json!({ "extra": care, "all": pick(&|_| true),
            "seasons": (0..4).map(|k| pick(&|f| (f.month - 1) / 3 == k)).collect::<Vec<_>>(),
            "routes": ROUTES.iter().enumerate().flat_map(|(k, x)| [false, true].map(|b| (k, x.0, b))).map(|(k, name, b)| json!({ "route": name, "reversed": b, "gain": pick(&|f| f.route == k && f.back == b) })).collect::<Vec<_>>(),
            "same_flights_shortest": sums(&bent.iter().map(|f| &f.short).collect::<Vec<_>>()), "same_flights_bent": sums(&bent.iter().map(|f| &f.bent).collect::<Vec<_>>()) }));
    }
    let result = json!({ "about": "Concorde at 40,000 ft planned on forecasts 24 hours ahead, with the weather held still, then checked against the start of the run made at that hour", "days": names.len() - bad.load(Ordering::Relaxed), "margins": rows });
    std::fs::write(out, result.to_string()).map_err(|e| format!("{out}: {e}"))?;
    println!("{}", serde_json::to_string_pretty(&result).unwrap_or_default());
    Ok(())
}

/// Start of the day after the run in a file name such as 2022010100-f024.bpg.
fn plan_day(name: &str) -> Res<i64> {
    let day = |t: i64| stamp(t)[..10].replace('-', "");
    (18_000..22_000).map(|d| d * 86_400).find(|&t| day(t) == name[..8]).map(|t| t + 86_400).ok_or_else(|| "bad file name".into())
}
