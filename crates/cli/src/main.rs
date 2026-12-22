//! `boom`: the same numbers as the app, from the command line.
use boom_data::session::App;
use serde_json::{json, Value};
use std::process::{Command, ExitCode};

mod past;
mod studies;

pub type Res<T> = Result<T, String>;

const HELP: &str = "boom route FROM_LAT,FROM_LON TO_LAT,TO_LON [--alt 45000] [--hour 0] [--signal 91.4] [--reverse] [--save FILE]
boom replay FILE [same options]      answer from a saved forecast
boom ask FILE JSON                   one raw question about a saved forecast
boom years DIR OUT.json              how often it works, from years of balloons (NOAA IGRA)
boom download DIR                    past forecasts for the error study (slow)
boom faint FILE OUT.json             compare with NASA's 2012 flights
boom forecast DIR OUT.json           forecast against balloons (downloads)
boom past DIR OUT.json               old NOAA forecasts and whole routes";

/// Downloads with curl, which ships with Windows, macOS and most Linuxes.
pub fn fetch(url: &str) -> Res<String> {
    let o = Command::new("curl")
        .args(["-sS", "--max-time", "240", url])
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    let text = String::from_utf8(o.stdout).map_err(|_| "unreadable reply")?;
    // The weather service explains refusals, such as its hourly limit, in the reply.
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if v["error"] == true => Err(format!("weather service: {}", v["reason"].as_str().unwrap_or("refused"))),
        _ => Ok(text),
    }
}

fn coords(s: &str) -> Res<Value> {
    let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    match v[..] {
        [a, b] if a.abs() <= 90.0 && b.abs() <= 180.0 => Ok(json!([a, b])),
        _ => Err(format!("expected LAT,LON, got {s}")),
    }
}

pub fn ask(app: &mut App, q: &Value) -> Res<Value> {
    let v: Value = serde_json::from_str(&app.call(&q.to_string())).map_err(|e| e.to_string())?;
    match v["error"].as_str() {
        Some(e) => Err(e.into()),
        None => Ok(v),
    }
}

/// Downloads everything one route needs, as a question for `App`.
fn download(from: Value, to: Value) -> Res<Value> {
    let s = ask(&mut App::new(), &json!({"op": "sample", "from": from, "to": to}))?;
    let list = |v: &Value, k: usize| -> String {
        v.as_array().unwrap().iter().map(|p| format!("{:.4}", p[k].as_f64().unwrap())).collect::<Vec<_>>().join(",")
    };
    let weather = fetch(&format!(
        "https://api.open-meteo.com/v1/gfs?latitude={}&longitude={}&models=gfs_global&wind_speed_unit=ms&forecast_hours=30&hourly={}",
        list(&s["points"], 0), list(&s["points"], 1), s["variables"].as_str().unwrap()
    ))?;
    let flat: Vec<Value> = s["terrain"].as_array().unwrap().iter().flat_map(|t| t.as_array().unwrap().clone()).collect();
    let mut heights = Vec::new();
    for c in flat.chunks(100) {
        let c = Value::from(c.to_vec());
        let r = fetch(&format!("https://api.open-meteo.com/v1/elevation?latitude={}&longitude={}", list(&c, 0), list(&c, 1)))?;
        let v: Value = serde_json::from_str(&r).map_err(|e| e.to_string())?;
        heights.extend(v["elevation"].as_array().ok_or("no terrain heights")?.clone());
    }
    let terrain: Vec<Value> = heights.chunks(9).map(|c| Value::from(c.to_vec())).collect();
    Ok(json!({"op": "load", "from": from, "to": to, "terrain": terrain, "weather": weather}))
}

fn option(a: &[String], k: &str, d: f64) -> Res<f64> {
    match a.iter().position(|x| x == k) {
        None => Ok(d),
        Some(i) => a.get(i + 1).and_then(|v| v.parse().ok()).ok_or(format!("{k} needs a number")),
    }
}

fn show(load: &Value, a: &[String]) -> Res<()> {
    let mut app = App::new();
    ask(&mut app, load)?;
    let q = json!({
        "op": "route", "alt_ft": option(a, "--alt", 45_000.0)?, "hour": option(a, "--hour", 0.0)?,
        "signal_m": option(a, "--signal", 91.4)?, "reverse": a.iter().any(|x| x == "--reverse"),
    });
    let r = ask(&mut app, &q)?;
    println!("  min   lat     lon    ground ft  heading  wind kt*  theory  limit  offtrack  flown  gs kt");
    for p in r["points"].as_array().unwrap() {
        let (n, l) = (|k: &str| p[k].as_f64().unwrap(), |k: &str| p["limit"][k].as_f64());
        println!(
            "{:5.0} {:6.2} {:7.2} {:9.0} {:8.0} {:9.0} {:8.3} {:>6} {:8.3} {:6.3} {:6.0}",
            n("minutes"), n("lat"), n("lon"), n("ground_m") / 0.3048, l("heading").unwrap(),
            -l("headwind_kt").unwrap(), l("cutoff").unwrap(),
            l("buffered").map_or("none".into(), |m| format!("{m:.3}")), l("offtrack").unwrap(),
            n("flown"), n("ground_speed_kt"),
        );
    }
    println!("* positive is a tailwind");
    println!(
        "{:.0} km, {:.0} min at the boom-free limit, {:.0} min at Mach 0.85, supersonic for {:.0}% of the way",
        r["km"].as_f64().unwrap(), r["minutes"].as_f64().unwrap(), r["minutes_at_085"].as_f64().unwrap(),
        100.0 * r["supersonic_share"].as_f64().unwrap()
    );
    Ok(())
}

pub fn read(p: &str) -> Res<String> {
    std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))
}

fn run(a: &[String]) -> Res<()> {
    let arg = |i: usize| a.get(i).map(String::as_str).ok_or(HELP.to_string());
    match arg(0)? {
        "route" => {
            let load = download(coords(arg(1)?)?, coords(arg(2)?)?)?;
            if let Some(i) = a.iter().position(|x| x == "--save") {
                std::fs::write(arg(i + 1)?, load.to_string()).map_err(|e| e.to_string())?;
            }
            show(&load, a)
        }
        "replay" => show(&serde_json::from_str(&read(arg(1)?)?).map_err(|e| e.to_string())?, a),
        "ask" => {
            let mut app = App::new();
            ask(&mut app, &serde_json::from_str(&read(arg(1)?)?).map_err(|e| e.to_string())?)?;
            println!("{}", app.call(arg(2)?));
            Ok(())
        }
        "years" => studies::years(arg(1)?, arg(2)?),
        "faint" => studies::faint(arg(1)?, arg(2)?),
        "download" => studies::download(arg(1)?),
        "thin" => studies::thin(&a[1..]),
        "past" => past::past(arg(1)?, arg(2)?),
        "forecast" => studies::forecast(arg(1)?, arg(2)?),
        _ => Err(HELP.into()),
    }
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match run(&a) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
