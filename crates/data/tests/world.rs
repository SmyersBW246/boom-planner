//! The whole globe: the world forecast's grid, the dateline, and booms over open sea.
use boom_core::atmosphere::{standard, standard_height};
use boom_data::grid::{Away, Grid, Hour, FIELDS, LEVELS, US, WORLD};
use boom_data::planner::Planner;
use serde_json::{json, Value};

const T0: i64 = 1_782_864_000; // 2026-07-01 00:00 UTC

/// Standard air with a west wind that grows with height and changes smoothly over the globe.
fn hour(k: i64, grid: &'static Grid) -> Hour {
    let cells = grid.cells();
    let mut data = vec![0.0f32; FIELDS * cells];
    for r in 0..grid.rows {
        for c in 0..grid.cols {
            let (lat, lon) = grid.place(r, c);
            let jet = 0.0015 * lat.to_radians().cos() * (1.0 + 0.3 * lon.to_radians().cos());
            let mut set = |f: usize, v: f64| data[f * cells + r * grid.cols + c] = v as f32;
            set(1, 101_325.0);
            set(2, 288.15);
            for (n, &p) in LEVELS.iter().enumerate() {
                let z = standard_height(p as f64 * 100.0);
                let at = boom_data::grid::field(n, 0);
                set(at, z);
                set(at + 1, standard(z).t);
                set(at + 2, jet * z);
            }
        }
    }
    Hour { valid: T0 + 3600 * k, run: T0, grid, data }
}

/// A distance file from a rule: latitude and longitude in, km out.
fn away(km: impl Fn(f64, f64) -> f64) -> Vec<u8> {
    let mut b = Vec::with_capacity(Away::ROWS * Away::COLS);
    for r in 0..Away::ROWS {
        for c in 0..Away::COLS {
            b.push((km(90.0 - r as f64 / 4.0, c as f64 / 4.0 - 180.0) / 2.0).clamp(0.0, 255.0) as u8);
        }
    }
    b
}

fn planner(grid: &'static Grid) -> Planner {
    let mut p = Planner::new();
    let world = std::ptr::eq(grid, &WORLD);
    p.add_terrain(&vec![0u8; if world { 1800 * 3600 } else { 290 * 600 }]).unwrap();
    let every = if world { 3 } else { 1 };
    p.call(&json!({ "op": "forecast", "first": T0, "count": 13, "every": every }).to_string());
    for k in (0..=12).step_by(every) {
        p.add_hour(&hour(k as i64, grid).encode().unwrap()).unwrap();
    }
    p
}

fn ask(p: &mut Planner, q: Value) -> Value { serde_json::from_str(&p.call(&q.to_string())).unwrap() }
fn v(x: &Value) -> f64 { x.as_f64().unwrap_or_else(|| panic!("not a number: {x}")) }

fn fly(p: &mut Planner, stops: Value, open: Value) -> Value {
    let line = ask(p, json!({ "op": "path", "stops": stops }));
    assert!(line["error"].is_null(), "{}", line["error"]);
    let craft = json!({ "top_mach": 1.7, "subsonic": 0.95, "ceiling_ft": 60000, "takeoff_kt": 200, "landing_kt": 160, "climb_fpm": 4000 });
    let f = ask(p, json!({ "op": "flight", "hour": 0, "alt_ft": 50e3, "signal_m": 100, "craft": craft, "fields_ft": [10, 10], "open": open }));
    assert!(f["error"].is_null(), "{}", f["error"]);
    f
}

/// The same air on either grid gives nearly the same limit.
#[test]
fn both_grids_agree() {
    let stops = json!([[39.8617, -104.6732], [40.6394, -73.7793]]);
    let (a, b) = (fly(&mut planner(&US), stops.clone(), Value::Null), fly(&mut planner(&WORLD), stops, Value::Null));
    let (a, b) = (a["points"].as_array().unwrap(), b["points"].as_array().unwrap());
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b) {
        assert!((v(&a["planned"]) - v(&b["planned"])).abs() < 1e-3, "{} and {}", a["planned"], b["planned"]);
    }
}

/// Weather, ground and distances carry on across the dateline and at the poles.
#[test]
fn the_dateline_is_not_an_edge() {
    let h = hour(0, &WORLD);
    let wind = |lon: f64| h.profile(50.0, lon).unwrap();
    for (a, b) in [(179.999_99, -179.999_99), (180.0, -180.0), (179.5, -180.5)] {
        let (a, b) = (wind(a), wind(b));
        assert_eq!(format!("{:.3?}", a), format!("{:.3?}", b));
    }
    assert!(h.profile(90.0, 0.0).is_ok() && h.profile(-90.0, 77.0).is_ok());

    let d = Away::decode(&away(|_, lon| (180.0 - lon.abs()) * 10.0)).unwrap();
    assert!((d.from(10.0, 179.875) - d.from(10.0, -179.875)).abs() < 1.0);
    assert!(d.from(10.0, 180.0) < 1.0 && d.from(10.0, 179.0) > 9_000.0);
    assert!(d.from(90.0, 5.0).is_finite() && d.from(-90.0, 179.99).is_finite());
}

/// Tokyo to San Francisco crosses the dateline and keeps its speed there.
#[test]
fn a_flight_crosses_the_dateline() {
    let mut p = planner(&WORLD);
    p.add_away(&away(|_, _| 510.0), false).unwrap();
    let f = fly(&mut p, json!([[35.55, 139.78], [37.62, -122.38]]), json!("sea"));
    assert!(v(&f["km"]) > 8_200.0 && v(&f["km"]) < 8_350.0, "{}", f["km"]);
    assert!(v(&f["supersonic_share"]) > 0.85 && (v(&f["top_mach"]) - 1.7).abs() < 1e-6);
    let lons: Vec<f64> = f["points"].as_array().unwrap().iter().map(|r| v(&r["lon"])).collect();
    assert!(lons.iter().any(|&l| l > 170.0) && lons.iter().any(|&l| l < -170.0), "{lons:?}");
}

/// Full speed only where booms are allowed, and slow enough again before the coast.
#[test]
fn booms_stay_off_the_coast() {
    let mut p = planner(&WORLD);
    let stops = json!([[40.64, -73.78], [51.47, -0.46]]);

    ask(&mut p, json!({ "op": "path", "stops": stops }));
    let km = |lon: f64, edge: f64| (lon - edge) * 111.0 * 47f64.to_radians().cos();
    p.add_away(&away(|_, lon| km(lon, -62.0).min(km(-10.0, lon)).max(0.0)), false).unwrap();
    let (quiet, sea) = (fly(&mut p, stops.clone(), Value::Null), fly(&mut p, stops, json!("sea")));
    assert!(quiet["coast"].is_null() && v(&sea["minutes"]) < v(&quiet["minutes"]) - 20.0);
    for r in sea["points"].as_array().unwrap() {
        let open = r["open"] == true;
        assert!(if open { v(&r["land_km"]) >= 30.0 } else { v(&r["land_km"]) < 200.0 }, "{r}");
        if !open && v(&r["flown"]) > 1.0 { assert!(v(&r["flown"]) <= v(&r["planned"]) + 1e-3, "{r}"); }
    }
    assert!(v(&sea["coast"]["boom_km"]) > 20.0 && v(&sea["coast"]["room_km"]) >= 29.0 && v(&sea["coast"]["from_km"]) < 150.0 && v(&sea["coast"]["over_km"]) == 0.0, "{}", sea["coast"]);
}

/// The two choices use their own distances.
#[test]
fn empty_land_is_a_separate_choice() {
    let mut p = planner(&WORLD);
    p.add_away(&away(|_, _| 0.0), false).unwrap();
    p.add_away(&away(|_, _| 510.0), true).unwrap();
    let stops = json!([[-31.94, 115.97], [-33.95, 151.18]]);
    let open = |f: Value| f["points"].as_array().unwrap().iter().filter(|r| r["open"] == true).count();
    assert_eq!(open(fly(&mut p, stops.clone(), json!("sea"))), 0);
    assert!(open(fly(&mut p, stops, json!("empty"))) > 10);
}

/// Staying below Mach 1 over land still allows full speed over open sea, and the map shows only what is asked for.
#[test]
fn slow_over_land() {
    let mut p = planner(&WORLD);
    let km = |lon: f64, edge: f64| (lon - edge) * 111.0 * 47f64.to_radians().cos();
    p.add_away(&away(|_, lon| km(lon, -62.0).min(km(-10.0, lon)).max(0.0)), false).unwrap();
    ask(&mut p, json!({ "op": "path", "stops": [[40.64, -73.78], [51.47, -0.46]] }));
    let craft = json!({ "top_mach": 1.7, "subsonic": 0.95, "ceiling_ft": 60000, "takeoff_kt": 200, "landing_kt": 160, "climb_fpm": 4000 });
    let mut q = json!({ "op": "flight", "hour": 0, "alt_ft": 50e3, "signal_m": 100, "craft": craft, "fields_ft": [10, 10], "open": "sea", "land": "slow" });
    let slow = ask(&mut p, q.clone());
    q["land"] = json!("quiet");
    let quiet = ask(&mut p, q.clone());
    assert!(v(&slow["minutes"]) > v(&quiet["minutes"]) && (v(&slow["top_mach"]) - 1.7).abs() < 1e-6);
    for r in slow["points"].as_array().unwrap() {
        if r["open"] == false { assert!(r["planned"].is_null() && v(&r["flown"]) <= 1.0 + 1e-6, "{r}"); }
    }
    // Mach 2 needs about 300 km to slow down in.
    q["land"] = json!("slow");
    q["craft"]["top_mach"] = json!(2.04);
    let fast = ask(&mut p, q.clone());
    assert!((v(&fast["top_mach"]) - 2.04).abs() < 1e-3, "{}", fast["top_mach"]);
    for r in fast["points"].as_array().unwrap() {
        if r["open"] == false { assert!(v(&r["flown"]) <= 1.0 + 1e-6, "{r}"); }
    }
    // All of it counts as slowing down, none as cruise.
    let km = fast["phases"].as_array().unwrap().iter().find(|p| p["phase"] == "slow").map_or(0.0, |p| v(&p["km"]));
    assert!(km > 200.0, "{km}");
    q["land"] = json!("loud");
    assert!(ask(&mut p, q)["error"].is_string());

    let map = |p: &mut Planner, near: Value, land: &str| ask(p, json!({ "op": "field", "hour": 3, "heading": 90, "alt_ft": 50e3, "signal_m": 100, "step_m": 200, "open": "sea", "land": land, "near": near }))["mach"].as_array().unwrap().clone();
    let (all, some) = (map(&mut p, Value::Null, "quiet"), map(&mut p, json!([45.0, -70.0, 1500.0]), "quiet"));
    let kept = some.iter().filter(|x| !x.is_null()).count();
    assert!(kept > 300 && kept < all.len() / 20, "{kept}");
    assert!(all.iter().zip(&some).all(|(a, b)| b.is_null() || a == b));
    assert!(map(&mut p, Value::Null, "slow").iter().all(|x| x.is_null() || v(x) == -1.0));
}
