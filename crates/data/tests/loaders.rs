use boom_core::{Buffer, Column, FT};
use boom_data::{igra, openmeteo, session::App};
use serde_json::{json, Value};

const SAMPLE: &str = include_str!("../../../data/sample/open-meteo-3-cities.json");
const UPTON: &str = include_str!("../../../data/sample/igra-upton-2.txt");

#[test]
fn denver_levels_below_ground_are_dropped() {
    let raw: Value = serde_json::from_str(SAMPLE).unwrap();
    // The trap is really in the sample: the service reports 850 hPa underground.
    let elev = raw[0]["elevation"].as_f64().unwrap();
    assert!(raw[0]["hourly"]["geopotential_height_850hPa"][0].as_f64().unwrap() < elev);
    let p = openmeteo::parse(SAMPLE).unwrap();
    let prof = p[0].hours[0].as_ref().unwrap();
    assert_eq!(prof.base(), elev);
    assert!(prof.levels().windows(2).all(|w| w[1].z > w[0].z && w[1].p < w[0].p));
    // Surface values are used as reported.
    let t = raw[0]["hourly"]["temperature_2m"][0].as_f64().unwrap();
    assert!((prof.levels()[0].t - t - 273.15).abs() < 1e-9);
}

#[test]
fn forecast_wind_direction_is_where_it_comes_from() {
    let raw: Value = serde_json::from_str(SAMPLE).unwrap();
    let h = &raw[2]["hourly"];
    let (s, d) = (h["wind_speed_250hPa"][0].as_f64().unwrap(), h["wind_direction_250hPa"][0].as_f64().unwrap());
    let z = h["geopotential_height_250hPa"][0].as_f64().unwrap();
    let places = openmeteo::parse(SAMPLE).unwrap();
    let l = places[2].hours[0].as_ref().unwrap().at(z);
    assert!((l.east + s * d.to_radians().sin()).abs() < 1e-6);
    assert!((l.north + s * d.to_radians().cos()).abs() < 1e-6);
}

#[test]
fn bad_forecasts_are_refused() {
    let edit = |f: &dyn Fn(&mut Value)| {
        let mut v: Value = serde_json::from_str(SAMPLE).unwrap();
        f(&mut v[0]);
        openmeteo::parse(&v.to_string())
    };
    assert!(edit(&|v| v["hourly_units"]["wind_speed_10m"] = json!("km/h")).is_err());
    assert!(edit(&|v| v["elevation"] = json!(null)).is_err());
    let no_surface = edit(&|v| v["hourly"]["temperature_2m"][0] = json!(null)).unwrap();
    assert!(no_surface[0].hours[0].is_err() && no_surface[0].hours[1].is_ok());
    let holes = edit(&|v| {
        for p in [500, 450, 400] {
            v["hourly"][format!("temperature_{p}hPa")][0] = json!(null);
        }
    });
    assert!(holes.unwrap()[0].hours[0].is_err());
    assert!(openmeteo::parse(r#"{"error":true,"reason":"Daily limit"}"#).err().unwrap().contains("Daily limit"));
    assert!(openmeteo::parse("<html>").is_err());
}

#[test]
fn balloon_file_is_read_correctly() {
    let s = igra::parse(UPTON, 14_000.0);
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].year, s[0].month, s[0].day, s[0].hour), (2026, 1, 1, 0));
    let p = s[0].profile.as_ref().unwrap();
    // First line of the file: 1006.36 hPa, 20 m, -2.5 C, wind from 360 at 0.
    let l = p.levels()[0];
    assert_eq!((l.z, l.p.round()), (20.0, 100636.0));
    assert!((l.t - 270.65).abs() < 1e-9 && l.east.hypot(l.north) < 1e-9);
    // 850 hPa line: 1336 m, -11.7 C, wind from 285 at 11.2 m/s.
    let l = p.at(1336.0);
    assert!((l.t - 261.45).abs() < 1e-9 && (l.p - 85000.0).abs() < 1.0);
    assert!((l.east.hypot(l.north) - 11.2).abs() < 1e-6 && l.east > 0.0 && l.north < 0.0);
}

#[test]
fn rebuilt_heights_match_reported_ones() {
    // Blank out every other height and check the rebuilt profile agrees.
    let holed: String = UPTON
        .lines()
        .enumerate()
        .map(|(i, l)| if l.starts_with('#') || i % 2 == 0 || &l[1..2] == "1" { format!("{l}\n") } else { format!("{}-9999{}\n", &l[..16], &l[21..]) })
        .collect();
    let (a, b) = (igra::parse(UPTON, 14_000.0), igra::parse(&holed, 14_000.0));
    let (a, b) = (a[0].profile.as_ref().unwrap(), b[0].profile.as_ref().unwrap());
    for p in [70_000.0, 40_000.0, 20_000.0, 14_800.0] {
        let d = a.height_of_pressure(p).unwrap() - b.height_of_pressure(p).unwrap();
        assert!(d.abs() < 15.0, "{p}: {d}");
    }
}

#[test]
fn missing_ground_height_comes_from_other_flights() {
    // Remove the surface height from the first flight only (type 21 line).
    let mut done = false;
    let gap: String = UPTON
        .lines()
        .map(|l| if !done && &l[..2] == "21" { done = true; format!("{}-9999{}\n", &l[..16], &l[21..]) } else { format!("{l}\n") })
        .collect();
    assert!(done);
    let (a, b) = (igra::parse(UPTON, 14_000.0), igra::parse(&gap, 14_000.0));
    let (a, b) = (a[0].profile.as_ref().unwrap(), b[0].profile.as_ref().unwrap());
    assert_eq!((a.base(), b.base()), (20.0, 20.0));
    // With no other flight to learn from, it is still refused.
    let one = &gap[..gap.rfind("\n#").unwrap() + 1];
    assert_eq!(igra::parse(one, 14_000.0).remove(0).profile.err(), Some(igra::Reject::NoSurface));
}

#[test]
fn bad_soundings_are_counted_not_used() {
    let cut = |keep: &dyn Fn(&str) -> bool| -> String {
        UPTON.lines().filter(|l| l.starts_with('#') || keep(l)).map(|l| format!("{l}\n")).collect()
    };
    let first = |t: &str| igra::parse(t, 14_000.0).remove(0).profile.err();
    assert_eq!(first(&cut(&|l| &l[1..2] != "1")), Some(igra::Reject::NoSurface));
    let p = |l: &str| l[9..15].trim().parse::<f64>().unwrap_or(0.0);
    assert_eq!(first(&cut(&|l| p(l) > 30_000.0)), Some(igra::Reject::TopTooLow));
    assert_eq!(first(&cut(&|l| !(30_000.0..60_000.0).contains(&p(l)))), Some(igra::Reject::TemperatureGap));
    // -8888 (removed by quality control) must count as missing.
    let removed: String = UPTON
        .lines()
        .map(|l| if l.starts_with('#') || !(30_000.0..60_000.0).contains(&p(l)) { format!("{l}\n") } else { format!("{}-8888{}\n", &l[..22], &l[27..]) })
        .collect();
    assert_eq!(first(&removed), Some(igra::Reject::TemperatureGap));
}

fn loaded() -> App {
    // Denver, Chicago and New York are not on one great circle, so build a
    // three-point route from the Denver column.
    let mut v: Value = serde_json::from_str(SAMPLE).unwrap();
    let mut app = App::new();
    let (from, to) = (json!([39.86, -104.67]), json!([40.7, -98.0]));
    let s: Value = serde_json::from_str(&app.call(&json!({"op":"sample","from":from,"to":to}).to_string())).unwrap();
    let pts = s["points"].as_array().unwrap().clone();
    let one = v[0].take();
    let all: Vec<Value> = pts
        .iter()
        .map(|p| {
            let mut o = one.clone();
            o["latitude"] = p[0].clone();
            o["longitude"] = p[1].clone();
            o
        })
        .collect();
    let r = app.call(&json!({"op":"load","from":from,"to":to,"terrain":[],"weather":Value::from(all).to_string()}).to_string());
    assert!(!r.contains("error"), "{r}");
    app
}

#[test]
fn route_and_spot_agree() {
    let mut app = loaded();
    let mut ask = |q: Value| -> Value { serde_json::from_str(&app.call(&q.to_string())).unwrap() };
    let r = ask(json!({"op":"route","hour":0,"alt_ft":45000,"signal_m":91.4}));
    let p = &r["points"][2];
    let s = ask(json!({"op":"spot","i":2,"hour":p["hour"],"alt_ft":45000,"signal_m":91.4,"heading":p["limit"]["heading"]}));
    assert_eq!(s["limit"], p["limit"]);
    let km = r["points"].as_array().unwrap().last().unwrap()["km"].as_f64().unwrap();
    assert!((km - r["km"].as_f64().unwrap()).abs() < 1e-6);
    // Total time lies between the times at the fastest and slowest speed met.
    let gs: Vec<f64> = r["points"].as_array().unwrap().iter().map(|p| p["ground_speed_kt"].as_f64().unwrap() * 1.852).collect();
    let (lo, hi) = (gs.iter().cloned().fold(f64::MAX, f64::min), gs.iter().cloned().fold(0.0, f64::max));
    let v = km / r["minutes"].as_f64().unwrap() * 60.0;
    assert!(lo - 1e-6 <= v && v <= hi + 1e-6);
    // Beyond the forecast is an error, not a guess.
    assert!(ask(json!({"op":"route","hour":9,"alt_ft":45000,"signal_m":91.4}))["error"].is_string());
    assert!(ask(json!({"op":"spot","i":99,"hour":0,"alt_ft":45000,"signal_m":91.4,"heading":90}))["error"].is_string());
}

#[test]
fn limit_matches_ray_tracing_in_real_weather() {
    let mut app = loaded();
    let mut ask = |q: Value| -> Value { serde_json::from_str(&app.call(&q.to_string())).unwrap() };
    for heading in [0, 90, 180, 270] {
        let s = ask(json!({"op":"spot","i":0,"hour":0,"alt_ft":45000,"signal_m":91.4,"heading":heading}));
        let m = s["limit"]["cutoff"].as_f64().unwrap();
        for (d, hits) in [(-0.004, false), (0.004, true)] {
            if m + d > 1.0 {
                let r = ask(json!({"op":"ray","i":0,"hour":0,"alt_ft":45000,"signal_m":91.4,"heading":heading,"mach":m + d}));
                assert_eq!(r["reaches_ground"], hits, "heading {heading} Mach {}", m + d);
            }
        }
    }
}

#[test]
fn boom_lands_only_above_the_edge() {
    let mut app = loaded();
    let mut ask = |q: Value| -> Value { serde_json::from_str(&app.call(&q.to_string())).unwrap() };
    for heading in [0, 90, 180, 270] {
        let s = ask(json!({"op":"spot","i":0,"hour":0,"alt_ft":45000,"signal_m":91.4,"heading":heading}));
        let edge = s["limit"]["offtrack"].as_f64().unwrap().max(1.0);
        let mut at = |mach: f64| ask(json!({"op":"ray","i":0,"hour":0,"alt_ft":45000,"signal_m":91.4,"heading":heading,"mach":mach}))["boom"].clone();
        if edge > 1.004 {
            assert!(at(edge - 0.004).is_null(), "heading {heading}");
        }
        let b = at(edge + 0.2);
        let (l, r) = (b["left_km"].as_f64().unwrap(), b["right_km"].as_f64().unwrap());
        assert!(l < 0.0 && r > 0.0 && r - l < 150.0, "{b}");
        assert!((1.0..3.5).contains(&b["psf"].as_f64().unwrap()), "{b}");
        assert!((0.1..0.5).contains(&b["seconds"].as_f64().unwrap()), "{b}");
    }
}

#[test]
fn buffer_works_on_a_real_sounding() {
    let s = igra::parse(UPTON, 14_000.0);
    let p = s[0].profile.as_ref().unwrap();
    let z = p.cruise_height(45_000.0 * FT).unwrap();
    let l = Column::new(p, p.base(), z).unwrap().limit(270.0, Buffer::Signal(91.4));
    assert!(l.mach_buffered.unwrap() < l.mach_cutoff);
    assert!(l.z_safe.unwrap() > l.z_peak + 200.0);
}
