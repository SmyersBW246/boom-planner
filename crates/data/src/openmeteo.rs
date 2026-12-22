//! Open-Meteo GFS responses.
use boom_core::atmosphere::wind_components;
use boom_core::{Level, Profile};
use serde_json::Value;

pub const LEVELS: [u32; 21] = [
    1000, 975, 950, 925, 900, 850, 800, 750, 700, 650, 600, 550, 500, 450, 400, 350, 300, 250, 200,
    150, 100,
];
/// Levels above 100 hPa are needed only for cruise above about 53,000 ft.
pub const HIGH: [u32; 2] = [70, 50];

pub struct Place {
    pub lat: f64,
    pub lon: f64,
    /// Ground height the forecast uses here, m.
    pub elevation: f64,
    pub times: Vec<String>,
    /// One entry per hour. An hour that cannot be used says why.
    pub hours: Vec<Result<Profile, String>>,
}

/// The `hourly=` list to request.
pub fn variables() -> String {
    names(LEVELS.iter().chain(&HIGH))
}

/// The `hourly=` list for the archive of single forecast runs.
pub fn variables_archived() -> String {
    names(ARCHIVED.iter())
}

fn names<'a>(levels: impl Iterator<Item = &'a u32>) -> String {
    let mut v = vec![
        "temperature_2m".to_string(),
        "surface_pressure".into(),
        "wind_speed_10m".into(),
        "wind_direction_10m".into(),
    ];
    for p in levels {
        for n in ["temperature", "wind_speed", "wind_direction", "geopotential_height"] {
            v.push(format!("{n}_{p}hPa"));
        }
    }
    v.join(",")
}

/// Levels kept in Open-Meteo's archive of single forecast runs.
pub const ARCHIVED: [u32; 13] = [1000, 925, 850, 700, 600, 500, 400, 300, 250, 200, 150, 100, 50];

/// Parses one place or a list of places.
pub fn parse(text: &str) -> Result<Vec<Place>, String> {
    parse_levels(text, &LEVELS, &HIGH)
}

/// Same, using only the archived levels, for studies of past forecasts.
pub fn parse_archived(text: &str) -> Result<Vec<Place>, String> {
    parse_levels(text, &ARCHIVED[..12], &ARCHIVED[12..])
}

fn parse_levels(text: &str, need: &[u32], extra: &[u32]) -> Result<Vec<Place>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("unreadable weather data: {e}"))?;
    if let Some(r) = v.get("reason").and_then(Value::as_str) {
        return Err(format!("the weather service refused: {r}"));
    }
    match &v {
        Value::Array(a) => a.iter().map(|p| place(p, need, extra)).collect(),
        _ => Ok(vec![place(&v, need, extra)?]),
    }
}

fn place(v: &Value, need: &[u32], extra: &[u32]) -> Result<Place, String> {
    let num = |k: &str| v[k].as_f64().ok_or(format!("weather data has no {k}"));
    let (lat, lon, elevation) = (num("latitude")?, num("longitude")?, num("elevation")?);
    let h = &v["hourly"];
    if v["hourly_units"]["wind_speed_10m"].as_str() != Some("m/s") {
        return Err("wind is not in m/s".into());
    }
    let times: Vec<String> = h["time"]
        .as_array()
        .ok_or("weather data has no times")?
        .iter()
        .map(|t| t.as_str().unwrap_or("").to_string())
        .collect();
    let hours = (0..times.len()).map(|i| hour(h, i, elevation, need, extra)).collect();
    Ok(Place { lat, lon, elevation, times, hours })
}

fn hour(h: &Value, i: usize, elevation: f64, need: &[u32], extra: &[u32]) -> Result<Profile, String> {
    let get = |k: String| h[k.as_str()][i].as_f64();
    let level = |z: Option<f64>, p: Option<f64>, t: Option<f64>, s: Option<f64>, d: Option<f64>| {
        let (east, north) = wind_components(s?, d?);
        Some(Level { z: z?, p: p? * 100.0, t: t? + 273.15, east, north })
    };
    let surface = level(
        Some(elevation),
        get("surface_pressure".into()),
        get("temperature_2m".into()),
        get("wind_speed_10m".into()),
        get("wind_direction_10m".into()),
    )
    .ok_or("no surface weather for this hour")?;
    let mut ls = vec![surface];
    let mut missing = 0;
    for p in need.iter().chain(extra) {
        let l = level(
            get(format!("geopotential_height_{p}hPa")),
            Some(*p as f64),
            get(format!("temperature_{p}hPa")),
            get(format!("wind_speed_{p}hPa")),
            get(format!("wind_direction_{p}hPa")),
        );
        match l {
            // The service also reports levels that are underground. The model
            // invents those values, so only levels above the surface count.
            Some(l) if l.z > elevation + 10.0 && l.p < surface.p => ls.push(l),
            Some(_) => {}
            None if *p >= 100 => missing += 1,
            None => {}
        }
    }
    if missing > 2 {
        return Err(format!("{missing} weather levels are missing for this hour"));
    }
    Profile::new(ls).map_err(|e| e.to_string())
}
