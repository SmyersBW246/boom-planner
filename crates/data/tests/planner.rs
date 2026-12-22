use boom_core::atmosphere::{standard, standard_height};
use boom_core::{Buffer, Column, Level, Profile, FT};
use boom_data::grid::{field, stamp, Hour, Terrain, Upper, CELLS, COLS, FIELDS, LEVELS, NORTH, ROWS, STEP, WEST, HIGH, US, US_HIGH, HIGH_CELLS, HIGH_FIELDS};
use boom_data::planner::Planner;
use serde_json::{json, Value};

const T0: i64 = 1_782_864_000; // 2026-07-01 00:00 UTC

/// Standard air with a west wind growing with height, `extra` m/s stronger at
/// every row further south, over ground at sea level.
fn hour(k: i64, extra: f64) -> Hour {
    let mut data = vec![0.0f32; FIELDS * CELLS];
    for r in 0..ROWS {
        for c in 0..COLS {
            let mut set = |f: usize, v: f64| data[f * CELLS + r * COLS + c] = v as f32;
            set(1, 101_325.0);
            set(2, 288.15);
            for (n, &p) in LEVELS.iter().enumerate() {
                let z = standard_height(p as f64 * 100.0);
                set(field(n, 0), z);
                set(field(n, 1), standard(z).t);
                set(field(n, 2), 0.002 * z + extra * r as f64);
                set(field(n, 3), 0.0);
            }
        }
    }
    Hour { valid: T0 + 3600 * k, run: T0, grid: &US, data }
}

fn planner(hours: i64) -> Planner {
    let mut p = Planner::new();
    p.add_terrain(&vec![0u8; Terrain::ROWS * Terrain::COLS]).unwrap();
    p.call(&json!({ "op": "forecast", "first": T0, "count": 12 }).to_string());
    for k in 0..hours {
        p.add_hour(&hour(k, 0.0).encode().unwrap()).unwrap();
    }
    p
}

fn ask(p: &mut Planner, q: Value) -> Value {
    serde_json::from_str(&p.call(&q.to_string())).unwrap()
}

const DEN: [f64; 2] = [39.8617, -104.6732];
const JFK: [f64; 2] = [40.6394, -73.7793];
const ATL: [f64; 2] = [33.6367, -84.4279];

#[test]
fn a_file_survives_the_round_trip() {
    let h = hour(3, 0.3);
    let back = Hour::decode(&h.encode().unwrap()).unwrap();
    assert_eq!((back.valid, back.run), (h.valid, h.run));
    for (i, (a, b)) in h.data.iter().zip(&back.data).enumerate() {
        let most = if i / CELLS == 0 || (i / CELLS >= 5 && (i / CELLS - 5) % 4 == 0) { 0.51 }
            else if i / CELLS == 1 { 1.01 } else { 0.0501 };
        assert!((a - b).abs() <= most, "value {i}: {a} became {b}");
    }
    assert!(Hour::decode(&[0; 100]).is_err());
    let mut bad = hour(0, 0.0);
    bad.data[2 * CELLS] = f32::NAN;
    assert!(bad.encode().is_err());
}

#[test]
fn profiles_are_blended_between_grid_points() {
    let h = hour(0, 1.0);
    // Row 10 has 10 m/s extra and row 11 has 11, so a quarter of the way
    // south of row 10 has 10.25.
    let p = h.profile(NORTH - STEP * 10.25, WEST + STEP * 7.6).unwrap();
    let l = p.levels().last().unwrap();
    assert!((l.east - (0.002 * l.z + 10.25)).abs() < 1e-3, "{}", l.east);
    assert!(h.profile(NORTH + 0.1, -100.0).is_err());
    assert!(h.profile(40.0, WEST - 0.1).is_err());
    // The far corner is inside.
    assert!(h.profile(NORTH - STEP * (ROWS - 1) as f64, WEST + STEP * (COLS - 1) as f64).is_ok());
}

#[test]
fn levels_below_ground_are_dropped() {
    let mut h = hour(0, 0.0);
    h.data[..CELLS].fill(1600.0);
    h.data[CELLS..2 * CELLS].fill(standard(1600.0).p as f32);
    let p = h.profile(40.0, -105.0).unwrap();
    assert_eq!(p.base(), 1600.0);
    assert_eq!(p.levels().len(), 1 + LEVELS.iter().filter(|&&q| q < 835).count());
}

#[test]
fn terrain_takes_the_highest_cell_touched() {
    let mut b = vec![1u8; Terrain::ROWS * Terrain::COLS];
    // The cell from 40.0 to 39.9 N and 105.0 to 104.9 W.
    let row = ((NORTH - 39.95) * 10.0) as usize;
    b[row * Terrain::COLS + ((-104.95 - WEST) * 10.0) as usize] = 200;
    let t = Terrain::decode(&b).unwrap();
    assert_eq!(t.highest(39.95, -104.95, 0.0, 0.0), 4000.0);
    assert_eq!(t.highest(39.95, -104.65, 0.0, 0.0), 20.0);
    assert_eq!(t.highest(39.75, -104.75, 0.2, 0.2), 4000.0);
}

#[test]
fn dates_are_right() {
    assert_eq!(stamp(T0), "2026-07-01T00:00");
    assert_eq!(stamp(951_782_400), "2000-02-29T00:00");
    assert_eq!(stamp(1_798_761_540), "2026-12-31T23:59");
}

#[test]
fn a_route_matches_the_same_air_worked_out_directly() {
    let mut p = planner(12);
    let path = ask(&mut p, json!({ "op": "path", "stops": [DEN, JFK] }));
    let km = path["km"].as_f64().unwrap();
    assert!((km - 2616.0).abs() < 10.0, "{km}");
    let r = ask(&mut p, json!({ "op": "route", "hour": 0, "alt_ft": 45000, "signal_m": 100 }));
    let q = &r["points"][3];
    let levels: Vec<Level> = std::iter::once(Level { z: 0.0, p: 101_325.0, t: 288.15, east: 0.0, north: 0.0 })
        .chain(LEVELS.iter().filter_map(|&h| {
            let z = standard_height(h as f64 * 100.0);
            (z > 10.0).then(|| Level { z, p: h as f64 * 100.0, t: standard(z).t, east: 0.002 * z, north: 0.0 })
        }))
        .collect();
    let prof = Profile::new(levels).unwrap();
    let c = Column::new(&prof, 0.0, prof.cruise_height(45_000.0 * FT).unwrap()).unwrap();
    let want = c.limit(q["limit"]["heading"].as_f64().unwrap(), Buffer::Signal(100.0)).mach_buffered.unwrap();
    let got = q["limit"]["buffered"].as_f64().unwrap();
    // The file keeps wind to 0.1 m/s and temperature to 0.1 K.
    assert!((got - want).abs() < 6e-4, "{got} {want}");
    assert!(r["minutes"].as_f64().unwrap() < r["minutes_at_085"].as_f64().unwrap());
}

#[test]
fn a_stop_on_the_way_changes_the_path_and_direction() {
    let mut p = planner(12);
    let straight = ask(&mut p, json!({ "op": "path", "stops": [DEN, JFK] }))["km"].as_f64().unwrap();
    let path = ask(&mut p, json!({ "op": "path", "stops": [DEN, ATL, JFK] }));
    let km = path["km"].as_f64().unwrap();
    assert!(km > straight + 400.0);
    for back in [false, true] {
        let r = ask(&mut p, json!({ "op": "route", "hour": 0, "alt_ft": 45000, "signal_m": 100, "reverse": back }));
        let rows = r["points"].as_array().unwrap();
        assert!((rows.last().unwrap()["km"].as_f64().unwrap() - km).abs() < 1e-6);
        // Following each course for its leg must lead to the next point.
        for w in rows.windows(2) {
            let at = |v: &Value| (v["lat"].as_f64().unwrap(), v["lon"].as_f64().unwrap());
            let want = boom_core::route::course(at(&w[0]), at(&w[1]));
            let turn = (w[0]["track"].as_f64().unwrap() - want + 540.0).rem_euclid(360.0) - 180.0;
            assert!(turn.abs() < 1e-6, "{turn}");
            assert!(w[1]["minutes"].as_f64() > w[0]["minutes"].as_f64());
        }
        let share = r["supersonic_share"].as_f64().unwrap();
        assert!((0.0..=1.0 + 1e-9).contains(&share));
    }
}

#[test]
fn a_turn_keeps_to_the_lowest_limit_on_the_way_round() {
    let mut p = planner(12);
    let q = |op: &str, back: bool| json!({ "op": op, "hour": 0, "alt_ft": 45000, "signal_m": 100, "reverse": back, "craft": concorde(), "fields_ft": [null, null] });
    let quiet = |v: &Value| v["limit"]["buffered"].as_f64().unwrap();
    for (a, c) in [(DEN, JFK), (JFK, DEN)] {
        ask(&mut p, json!({ "op": "path", "stops": [a, ATL] }));
        let into = quiet(ask(&mut p, q("route", false))["points"].as_array().unwrap().last().unwrap());
        ask(&mut p, json!({ "op": "path", "stops": [ATL, c] }));
        let out = quiet(&ask(&mut p, q("route", false))["points"][0]);
        assert!((into - out).abs() > 0.005, "the two courses should differ, {into} and {out}");
        // The same turn, flown forwards by both calculations and backwards by the first.
        for (op, back) in [("route", false), ("flight", false), ("route", true)] {
            ask(&mut p, json!({ "op": "path", "stops": if back { [c, ATL, a] } else { [a, ATL, c] } }));
            let r = ask(&mut p, q(op, back));
            let at = r["points"].as_array().unwrap().iter().find(|v| (v["lat"].as_f64().unwrap() - ATL[0]).abs() < 1e-6).unwrap();
            assert!(quiet(at) <= into.min(out) + 1e-9, "{op} {back}: {} above {into} or {out}", quiet(at));
            assert!(at["flown"].as_f64().unwrap() <= quiet(at).max(0.95) + 1e-9);
        }
    }
}

#[test]
fn it_says_which_hour_it_needs() {
    let mut p = planner(1);
    ask(&mut p, json!({ "op": "path", "stops": [DEN, JFK] }));
    let q = json!({ "op": "route", "hour": 0, "alt_ft": 45000, "signal_m": 100 });
    assert_eq!(ask(&mut p, q.clone())["need"], 1);
    // Hours added after the route was chosen are used.
    for k in 1..6 {
        p.add_hour(&hour(k, 0.0).encode().unwrap()).unwrap();
    }
    assert!(ask(&mut p, q)["minutes"].is_number());
    assert_eq!(ask(&mut p, json!({ "op": "field", "hour": 9, "heading": 90, "alt_ft": 45000, "signal_m": 100 }))["need"], 9);
    // Another forecast's file is refused.
    assert!(p.add_hour(&hour(40, 0.0).encode().unwrap()).is_err());
    let late = ask(&mut p, json!({ "op": "route", "hour": 11.4, "alt_ft": 45000, "signal_m": 100 }));
    assert!(late["error"].is_string() || late["need"].is_number());
}

#[test]
fn bad_routes_are_refused_in_plain_words() {
    let mut p = planner(1);
    for stops in [json!([DEN]), json!([DEN, DEN]), json!([DEN, [21.3, -157.9]]), json!([[1e9, 0], JFK]), json!("x"), json!([DEN, null])] {
        let a = ask(&mut p, json!({ "op": "path", "stops": stops }));
        assert!(a["error"].is_string(), "{stops} gave {a}");
    }
}

#[test]
fn the_map_and_the_comparison_agree_with_the_route() {
    let mut p = planner(12);
    ask(&mut p, json!({ "op": "path", "stops": [DEN, JFK] }));
    let q = json!({ "hour": 0, "alt_ft": 45000, "signal_m": 100, "step_m": 100, "heading": 90 });
    let with = |extra: Value| { let mut q = q.clone(); for (k, v) in extra.as_object().unwrap() { q[k] = v.clone(); } q };
    let map = ask(&mut p, with(json!({ "op": "field" })));
    let mach = map["mach"].as_array().unwrap();
    assert_eq!(mach.len(), CELLS);
    let spot = ask(&mut p, with(json!({ "op": "spot", "i": 0 })));
    assert!((mach[2000].as_f64().unwrap() - spot["limit"]["buffered"].as_f64().unwrap()).abs() < 2e-4);
    let c = ask(&mut p, with(json!({ "op": "compare", "altitudes": [41000, 45000, 10000] })));
    assert!(c["rows"][0]["why"].is_string(), "no craft was given");
    let c = ask(&mut p, with(json!({ "op": "compare", "altitudes": [41000, 45000, 10000], "craft": concorde() })));
    let r = ask(&mut p, with(json!({ "op": "flight", "craft": concorde() })));
    assert_eq!(c["rows"][1]["minutes"], r["minutes"]);
    assert!(c["rows"][2]["why"].is_string());
}

/// Taking higher ground must never raise the limit.
#[test]
fn higher_ground_never_raises_the_limit() {
    for (k, shear) in [0.0, 0.001, 0.003, -0.002, 0.006].iter().enumerate() {
        for inversion in [0.0, 4.0, 9.0] {
            let levels = (0..60).map(|i| {
                let z = i as f64 * 300.0;
                let l = standard(z);
                Level { t: l.t + inversion * (-((z - 1200.0) / 500.0).powi(2)).exp(), east: shear * z, north: 3.0 * (z / 900.0 + k as f64).sin(), ..l }
            }).collect();
            let prof = Profile::new(levels).unwrap();
            for heading in [0.0, 70.0, 180.0, 270.0] {
                for buffer in [Buffer::Signal(0.0), Buffer::Signal(100.0), Buffer::Signal(300.0)] {
                    let mut last = f64::MAX;
                    for g in 0..18 {
                        let c = Column::new(&prof, g as f64 * 250.0, 13_700.0).unwrap();
                        let m = c.limit(heading, buffer).mach_buffered.unwrap_or(0.0);
                        assert!(m <= last + 2e-4, "shear {shear} inversion {inversion} heading {heading} ground {}: {last} to {m}", g * 250);
                        last = m;
                    }
                }
            }
        }
    }
}

fn concorde() -> Value {
    json!({ "top_mach": 2.04, "subsonic": 0.95, "ceiling_ft": 60000, "takeoff_kt": 214, "landing_kt": 162, "climb_fpm": 5000 })
}

fn fly(p: &mut Planner, stops: Value, alt: f64, craft: Value) -> Value {
    ask(p, json!({ "op": "path", "stops": stops }));
    ask(p, json!({ "op": "flight", "hour": 0, "alt_ft": alt, "signal_m": 100, "craft": craft, "fields_ft": [5434, 13] }))
}

/// Whatever the aircraft, height and direction, the flight obeys its own rules.
#[test]
fn a_whole_flight_keeps_to_its_limits() {
    let mut p = planner(12);
    let mut slow = concorde();
    slow["top_mach"] = json!(1.05);
    slow["climb_fpm"] = json!(2500);
    let near = [40.2, -100.0];
    for stops in [json!([DEN, JFK]), json!([JFK, DEN]), json!([DEN, ATL, JFK]), json!([DEN, near])] {
        for alt in [35e3, 45e3, 60e3] {
            for craft in [concorde(), slow.clone()] {
                let f = fly(&mut p, stops.clone(), alt, craft.clone());
                assert!(f["error"].is_null(), "{}", f["error"]);
                let sum = |k: &str| f["phases"].as_array().unwrap().iter().map(|x| x[k].as_f64().unwrap()).sum::<f64>();
                assert!((sum("minutes") - f["minutes"].as_f64().unwrap()).abs() < 1e-6);
                assert!((sum("km") - f["km"].as_f64().unwrap()).abs() < 1e-6);
                assert!(f["top_mach"].as_f64().unwrap() <= craft["top_mach"].as_f64().unwrap() + 1e-9);
                for r in f["points"].as_array().unwrap() {
                    let m = r["flown"].as_f64().unwrap();
                    if m > 1.0 {
                        assert!(m <= r["limit"]["buffered"].as_f64().unwrap() + 1e-3, "{m} over {}", r["limit"]);
                        assert!((r["altitude_ft"].as_f64().unwrap() - alt).abs() < 1.0);
                    }
                }
                let trace = f["trace"].as_array().unwrap();
                let v = |r: &Value, k: usize| r[k].as_f64().unwrap();
                for w in trace.windows(2) {
                    assert!(v(&w[1], 0) > v(&w[0], 0) && v(&w[1], 1) > v(&w[0], 1));
                }
                for r in trace {
                    assert!(v(r, 2) <= alt + 1.0);
                    assert!(v(r, 2) > 10_000.0 || v(r, 4) < 250.5, "{} knots at {} ft", v(r, 4), v(r, 2));
                    assert!(v(r, 3) <= 1.0 || (v(r, 2) - alt).abs() < 1.0);
                }
                assert!((v(&trace[0], 2) - 5434.0).abs() < 60.0 && (v(trace.last().unwrap(), 2) - 13.0).abs() < 60.0);
                assert!((v(&trace[0], 4) - 214.0).abs() < 0.5 && (v(trace.last().unwrap(), 4) - 162.0).abs() < 6.0);
            }
        }
    }
}

/// A strong jet stream about 200 km north of the route makes it worth bending
/// that way eastbound.
#[test]
fn a_bent_path_is_faster_and_keeps_to_its_limits() {
    let mut p = planner(0);
    let row = (NORTH - 43.5) / STEP;
    for k in 0..12 {
        let mut h = hour(k, 0.0);
        for r in 0..ROWS {
            let jet = 95.0 * (-((r as f64 - row) / 3.0).powi(2)).exp() as f32;
            for (n, c) in (0..LEVELS.len()).flat_map(|n| (0..COLS).map(move |c| (n, c))) {
                h.data[field(n, 2) * CELLS + r * COLS + c] += jet * (1.0 - LEVELS[n] as f32 / 1000.0).max(0.0);
            }
        }
        p.add_hour(&h.encode().unwrap()).unwrap();
    }
    let q = |op: &str| json!({ "op": op, "hour": 0, "alt_ft": 40e3, "signal_m": 91.4, "step_m": 100, "craft": concorde(), "fields_ft": [5434, 13],
        "allowance": { "base": 0.01, "per_hour": 0.0002, "age_h": 3 } });
    for stops in [json!([DEN, JFK]), json!([JFK, DEN]), json!([DEN, ATL, JFK])] {
        ask(&mut p, json!({ "op": "path", "stops": stops }));
        let short = ask(&mut p, q("flight"));
        let b = ask(&mut p, q("bend"));
        assert!(b["error"].is_null(), "{}", b["error"]);
        let v = |x: &Value| x.as_f64().unwrap();
        assert_eq!(b["minutes_direct"], short["minutes"]);
        if b["bends"].is_null() { continue; }
        assert!(v(&b["minutes"]) < v(&short["minutes"]) - 0.9 && v(&b["sharpest_turn"]) <= 30.0);
        let line = ask(&mut p, json!({ "op": "path", "stops": stops, "bends": b["bends"] }));
        assert!(v(&line["aside_km"]) > 10.0 && line["shortest"].is_array());
        let f = ask(&mut p, q("flight"));
        // The same answer when flown, with the shortest path and the airliner unchanged beside it.
        assert!((v(&f["minutes"]) - v(&b["minutes"])).abs() < 0.02);
        assert_eq!(f["shortest"]["minutes"], short["minutes"]);
        assert_eq!(f["minutes_airliner"], short["minutes_airliner"]);
        for r in f["points"].as_array().unwrap() {
            assert!(v(&r["flown"]) <= 1.0 || v(&r["flown"]) <= v(&r["planned"]) + 1e-3, "{} over {}", r["flown"], r["planned"]);
        }
        // The comparison stays on the shortest path.
        let mut c = q("compare");
        c["altitudes"] = json!([40e3]);
        let c = ask(&mut p, c);
        assert!((v(&c["rows"][0]["minutes"]) - v(&short["minutes"])).abs() < 0.5);
    }
    // At least one of them has something to gain, so the checks above ran.
    ask(&mut p, json!({ "op": "path", "stops": [DEN, JFK] }));
    let (out, back) = (ask(&mut p, q("bend")), { ask(&mut p, json!({ "op": "path", "stops": [JFK, DEN] })); ask(&mut p, q("bend")) });
    assert!(out["bends"].is_array() || back["bends"].is_array());
}

#[test]
fn bad_turning_points_are_refused() {
    let mut p = planner(1);
    for bends in [json!([]), json!([[[40.0, -90.0]], []]), json!([[[30.0, -120.0]]]), json!([[DEN]]), json!([["x"]])] {
        let r = ask(&mut p, json!({ "op": "path", "stops": [DEN, JFK], "bends": bends }));
        assert!(r["error"].is_string(), "{bends} was taken");
    }
}

/// With an allowance for the forecast, no point is flown above the limit less
/// the allowance for its hour, and the map shows the same number.
#[test]
fn planned_speeds_leave_room_for_the_forecast() {
    let mut p = planner(12);
    let allowance = json!({ "base": 0.02, "per_hour": 0.001, "age_h": 30 });
    ask(&mut p, json!({ "op": "path", "stops": [JFK, DEN] }));
    let q = |allowance: Value| json!({ "op": "flight", "hour": 0, "alt_ft": 45e3, "signal_m": 100, "craft": concorde(), "fields_ft": [13, 5434], "allowance": allowance });
    let (free, held) = (ask(&mut p, q(json!(null))), ask(&mut p, q(allowance.clone())));
    assert!(held["error"].is_null(), "{}", held["error"]);
    assert!(free["top_mach"].as_f64().unwrap() > held["top_mach"].as_f64().unwrap() + 0.04);
    assert!(free["minutes"].as_f64().unwrap() < held["minutes"].as_f64().unwrap());
    let mut fast = 0;
    for r in held["points"].as_array().unwrap() {
        let v = |k: &str| r[k].as_f64().unwrap();
        let want = r["limit"]["buffered"].as_f64().unwrap() - 0.02 - 0.001 * (30.0 + v("hour"));
        assert!((v("planned") - want).abs() < 1e-9);
        if v("flown") > 1.0 {
            fast += 1;
            assert!(v("flown") <= want + 1e-3, "{} over {want}", v("flown"));
        }
    }
    assert!(fast > 10, "only {fast} points above Mach 1");
    let map = |a: Value| json!({ "op": "field", "hour": 2, "heading": 270, "alt_ft": 45e3, "signal_m": 100, "allowance": a });
    let (a, b) = (ask(&mut p, map(json!(null))), ask(&mut p, map(allowance)));
    let at = |f: &Value| f["mach"][2000].as_f64().unwrap();
    assert!((at(&a) - at(&b) - 0.052).abs() < 2e-4);
    for bad in [json!({ "base": 0.5, "per_hour": 0, "age_h": 0 }), json!({ "base": 0.02 })] {
        assert!(ask(&mut p, q(bad))["error"].is_string());
    }
}

/// With no weather change the time follows from the speeds, which a hand sum can check.
#[test]
fn flight_time_is_close_to_a_hand_sum() {
    let mut p = planner(12);
    let mut plane = concorde();
    plane["top_mach"] = json!(0.95);
    let f = fly(&mut p, json!([JFK, DEN]), 45e3, plane);
    let cruise = f["phases"].as_array().unwrap().iter().find(|x| x["phase"] == "subsonic").unwrap();
    // West wind of 0.002 per metre of height at 45,000 ft, flying west, 295.07 m/s sound speed.
    let speed = 0.95 * 295.07 - 0.002 * 45e3 * FT;
    let minutes = cruise["km"].as_f64().unwrap() * 1000.0 / speed / 60.0;
    assert!((cruise["minutes"].as_f64().unwrap() / minutes - 1.0).abs() < 0.01, "{cruise} against {minutes}");
    assert_eq!(f["times_supersonic"], 0);
}

/// A top speed below the subsonic cruise speed holds everywhere.
#[test]
fn a_slow_aircraft_never_passes_its_top_speed() {
    let mut p = planner(12);
    let mut plane = concorde();
    plane["top_mach"] = json!(0.8);
    let f = fly(&mut p, json!([DEN, JFK]), 45e3, plane);
    // Warmer or colder air on the way moves the Mach number a little at a constant true speed.
    assert!(f["top_mach"].as_f64().unwrap() <= 0.805, "{}", f["top_mach"]);
}

#[test]
fn impossible_aircraft_are_refused_in_plain_words() {
    let mut p = planner(12);
    for (k, v) in [("top_mach", json!(9)), ("subsonic", json!(1.2)), ("climb_fpm", json!(0)), ("landing_kt", json!(null)), ("ceiling_ft", json!(40000))] {
        let mut c = concorde();
        c[k] = v;
        let f = fly(&mut p, json!([DEN, JFK]), 45e3, c);
        assert!(f["error"].is_string(), "{k} gave {f}");
    }
}

/// Air above the lower file with a west wind of `jet` m/s centred on 50 km.
fn upper(jet: f64) -> Upper {
    let mut data = Vec::new();
    for _ in 0..2 {
        // Warm near 48 km and cold above, with heights from the balance of
        // pressure and weight, starting where the lower file ends.
        let (mut z, mut from) = (standard_height(7_000.0), 70.0f64);
        for &p in &HIGH {
            let t = |z: f64| if z < 48_000.0 { 216.65 + (z - 18_000.0).max(0.0) * 0.0018 } else { 270.65 - (z - 48_000.0) * 0.0025 };
            for _ in 0..100 {
                z += 29.27 * t(z) * (from / p).ln() / 100.0;
            }
            from = p;
            for v in [z, t(z), 40.0 + jet * (-((z - 50_000.0) / 8_000.0).powi(2)).exp(), 0.0] {
                data.extend(vec![v as f32; HIGH_CELLS]);
            }
        }
    }
    assert_eq!(data.len(), 2 * HIGH_FIELDS * HIGH_CELLS);
    Upper { first: T0, every: 21_600, grid: &US_HIGH, data }
}

#[test]
fn the_upper_air_joins_the_lower() {
    let u = Upper::decode(&upper(60.0).encode().unwrap()).unwrap();
    assert!(Upper::decode(&[0; 100]).is_err());
    let p = hour(3, 0.0).tall(&u, 40.0, -100.0).unwrap();
    let l = p.levels();
    assert!(l.last().unwrap().z > 60_000.0 && l.windows(2).all(|w| w[1].z > w[0].z && w[1].p < w[0].p));
    let top = l.iter().map(|l| l.east).fold(0.0, f64::max);
    assert!((90.0..100.5).contains(&top), "{top}");
    // Past the edges of the file the nearest air is used.
    let edge = hour(3, 0.0).tall(&u, 58.0, -140.0).unwrap();
    assert!((edge.levels().last().unwrap().t - l.last().unwrap().t).abs() < 1e-6);
}

#[test]
fn what_lands_beyond_the_ordinary_boom() {
    let mut p = planner(6);
    let path = ask(&mut p, json!({ "op": "path", "stops": [DEN, JFK] }));
    assert!(path["points"].is_array());
    let q = |heading: f64, mach: f64| json!({ "op": "beyond", "i": 10, "hour": 2, "heading": heading, "mach": mach, "alt_ft": 45000, "signal_m": 91.4 });
    // It asks for the hour, then the upper air.
    let mut late = q(90.0, 1.3);
    late["hour"] = json!(9);
    assert_eq!(ask(&mut p, late)["need"], 9);
    assert_eq!(ask(&mut p, q(90.0, 1.3))["need"], "upper");
    // Without that file the rumble can still be asked for alone.
    let mut low = q(270.0, 1.01);
    low["low"] = json!(true);
    let low = ask(&mut p, low);
    assert!(low["rumble"]["psf"].is_number() && low["secondary"].is_null(), "{low}");
    p.add_upper(&upper(60.0).encode().unwrap()).unwrap();
    // A strong wind aloft carries sound back down ahead of it, not behind.
    let east = ask(&mut p, q(90.0, 1.6));
    assert!(east["rumble"].is_null(), "the boom itself lands");
    let direct = &east["secondary"][0];
    assert_eq!(direct["kind"], "direct");
    assert!(direct["near_km"].as_f64().unwrap() > 100.0 && direct["peak_m"].as_f64().unwrap() > 30_000.0, "{direct}");
    for at in direct["points"].as_array().unwrap() {
        assert!(at[1].as_f64().unwrap() > path["points"][10][1].as_f64().unwrap(), "{at}");
    }
    let west = ask(&mut p, q(270.0, 1.6));
    assert_eq!(west["secondary"].as_array().unwrap().len(), 0, "{west}");
    // At the quiet limit there is one buffer of room, and slower is quieter.
    let limit = ask(&mut p, json!({ "op": "spot", "i": 10, "hour": 2, "heading": 270, "alt_ft": 45000, "signal_m": 91.4 }))["limit"]["buffered"].as_f64().unwrap();
    let (at, under) = (ask(&mut p, q(270.0, limit)), ask(&mut p, q(270.0, limit - 0.02)));
    assert!((at["rumble"]["buffers"].as_f64().unwrap() - 1.0).abs() < 0.01, "{at}");
    assert!(under["rumble"]["psf"].as_f64().unwrap() < at["rumble"]["psf"].as_f64().unwrap());
    assert_eq!(at["secondary"].as_array().unwrap().len(), 0, "even air sends nothing back from a boom that never lands");
    assert!(ask(&mut p, q(90.0, 0.95))["error"].is_string());
    p.call(&json!({ "op": "forecast", "first": T0, "count": 12 }).to_string());
}
