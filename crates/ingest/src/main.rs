//! Makes the website's weather files from NOAA's GFS forecast.
//!
//! boom-ingest OUT_DIR [--hours 48] [--run YYYYMMDDHH] [--source nomads|s3]
//! boom-ingest ask DIR JSON...
//! boom-ingest past DIR     old forecasts for the error study, 2022 on
//!
//! NOMADS cuts out the country before sending it (about 4 MB an hour). The
//! open data bucket on S3 sends whole-globe fields (about 75 MB an hour) and
//! is the fallback when NOMADS does not answer.
mod bends;

use boom_core::{Buffer, Column, Profile, FT};
use boom_data::grid::{
    field, stamp, Hour, Upper, CELLS, COLS, FIELDS, HIGH, HIGH_CELLS, HIGH_COLS, HIGH_FIELDS, HIGH_NORTH, HIGH_ROWS, HIGH_STEP,
    LEVELS, NORTH, ROWS, STEP, WEST,
};
use grib::LatLons;
use boom_data::planner::Planner;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Res<T> = Result<T, String>;
const S3: &str = "https://noaa-gfs-bdp-pds.s3.amazonaws.com";
const NOMADS: &str = "https://nomads.ncep.noaa.gov/cgi-bin/filter_gfs_0p25.pl";
const WORKERS: usize = 4;

fn curl(args: &[&str]) -> Res<Vec<u8>> {
    let o = Command::new("curl")
        .args(["-sSf", "--max-time", "120", "--retry", "2"])
        .args(args)
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    Ok(o.stdout)
}

/// (date "YYYYMMDD", hour "HH") of a model start.
fn names(run: i64) -> (String, String) {
    let s = stamp(run);
    (s[..10].replace('-', ""), s[11..13].to_string())
}

fn s3_file(run: i64, f: i64, grid: &str) -> String {
    let (d, h) = names(run);
    format!("{S3}/gfs.{d}/{h}/atmos/gfs.t{h}z.pgrb2.{grid}.f{f:03}")
}

/// The messages wanted from a forecast file.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// The ground and the air up to 70 hPa, for the hourly files.
    Low,
    /// The air above that.
    High,
}

impl Part {
    fn levels(self) -> Vec<f64> {
        match self { Part::Low => LEVELS.iter().map(|&p| p as f64).collect(), Part::High => HIGH.to_vec() }
    }
}

fn from_nomads(run: i64, f: i64, part: Part) -> Res<Vec<u8>> {
    let (d, h) = names(run);
    let mut u = format!("{NOMADS}?dir=%2Fgfs.{d}%2F{h}%2Fatmos&file=gfs.t{h}z.pgrb2.0p25.f{f:03}&subregion=");
    u += &format!(
        "&toplat={}&bottomlat={}&leftlon={}&rightlon={}",
        if part == Part::Low { NORTH } else { HIGH_NORTH },
        NORTH - STEP * (ROWS - 1) as f64,
        WEST + 360.0,
        WEST + 360.0 + STEP * (COLS - 1) as f64
    );
    for v in ["HGT", "TMP", "UGRD", "VGRD", "PRES"] {
        u += &format!("&var_{v}=on");
    }
    for l in part.levels() {
        u += &format!("&lev_{l}_mb=on");
    }
    if part == Part::Low {
        u += "&lev_surface=on&lev_2_m_above_ground=on&lev_10_m_above_ground=on";
    }
    let b = curl(&[&u])?;
    if !b.starts_with(b"GRIB") { Err("NOMADS sent something other than weather data".into()) } else { Ok(b) }
}

fn from_s3(run: i64, f: i64, part: Part) -> Res<Vec<u8>> {
    s3_fields(run, f, "0p25", part)
}

fn s3_fields(run: i64, f: i64, grid: &str, part: Part) -> Res<Vec<u8>> {
    let url = s3_file(run, f, grid);
    let index = String::from_utf8(curl(&[&format!("{url}.idx")])?).map_err(|_| "unreadable index")?;
    let rows: Vec<Vec<&str>> = index.lines().map(|l| l.split(':').collect()).collect();
    let start = |r: &Vec<&str>| r.get(1).and_then(|s| s.parse::<u64>().ok()).ok_or("bad index line");
    // Neighbouring messages are fetched together.
    let mut parts: Vec<(u64, Option<u64>)> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if r.len() < 5 || !wanted(r[3], r[4], part) {
            continue;
        }
        let (a, b) = (start(r)?, rows.get(i + 1).map(start).transpose()?);
        match parts.last_mut() {
            Some(p) if p.1 == Some(a) => p.1 = b,
            _ => parts.push((a, b)),
        }
    }
    // One curl for all pieces, so that they share a connection.
    let one = |&(a, b): &(u64, Option<u64>)| {
        let end = b.map_or(String::new(), |b| (b - 1).to_string());
        format!("url = \"{url}\"\nrange = \"{a}-{end}\"\nfail\nsilent\nshow-error\nmax-time = 120\nretry = 2\n")
    };
    let config = parts.iter().map(one).collect::<Vec<_>>().join("next\n");
    let mut child = Command::new("curl")
        .args(["--fail-early", "-K", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| format!("could not run curl: {e}"))?;
    child.stdin.take().ok_or("no input to curl")?.write_all(config.as_bytes()).map_err(|e| e.to_string())?;
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    let known: u64 = parts.iter().filter_map(|&(a, b)| Some(b? - a)).sum();
    if !o.status.success() || (o.stdout.len() as u64) < known {
        return Err(format!("{url}: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(o.stdout)
}

fn wanted(var: &str, level: &str, part: Part) -> bool {
    match level {
        "surface" if part == Part::Low => matches!(var, "HGT" | "PRES"),
        "2 m above ground" if part == Part::Low => var == "TMP",
        "10 m above ground" if part == Part::Low => matches!(var, "UGRD" | "VGRD"),
        _ => {
            matches!(var, "HGT" | "TMP" | "UGRD" | "VGRD")
                && level.strip_suffix(" mb").and_then(|p| p.parse().ok()).is_some_and(|p: f64| part.levels().contains(&p))
        }
    }
}

/// Which stored field a message fills, from its GRIB2 codes.
fn slot(category: u8, number: u8, surface: u8, value: f64, part: Part) -> Option<usize> {
    let var = match (category, number) {
        (3, 5) => 0, // geopotential height
        (0, 0) => 1, // temperature
        (2, 2) => 2, // wind toward the east
        (2, 3) => 3, // wind toward the north
        (3, 0) => 4, // pressure
        _ => return None,
    };
    match surface {
        100 if var < 4 => {
            // Levels are written as a decimal in the file, so 0.7 hPa may not be exactly 70 Pa.
            let level = part.levels().iter().position(|p| (p * 100.0 / value - 1.0).abs() < 1e-3)?;
            Some(if part == Part::Low { field(level, var) } else { 4 * level + var })
        }
        _ if part == Part::High => None,
        1 if var == 0 => Some(0),
        1 if var == 4 => Some(1),
        103 if var == 1 && value == 2.0 => Some(2),
        103 if (var == 2 || var == 3) && value == 10.0 => Some(var + 1),
        _ => None,
    }
}

/// Every wanted field at every point the file holds: (field, lat, lon, value).
fn each(grib: Vec<u8>, part: Part, mut f: impl FnMut(usize, f64, f64, f32)) -> Res<()> {
    let g = grib::from_bytes(grib).map_err(|e| format!("unreadable GRIB: {e:?}"))?;
    for (_, m) in g.iter() {
        let d = m.prod_def();
        let (Some(c), Some(n), Some((s, _))) = (d.parameter_category(), d.parameter_number(), d.fixed_surfaces()) else {
            continue;
        };
        let Some(k) = slot(c, n, s.surface_type, s.value(), part) else { continue };
        let places = m.latlons().map_err(|e| format!("{e:?}"))?;
        let values = grib::Grib2SubmessageDecoder::from(m)
            .and_then(|d| d.dispatch().map(|v| v.collect::<Vec<f32>>()))
            .map_err(|e| format!("could not decode a field: {e:?}"))?;
        for ((lat, lon), v) in places.zip(values) {
            let lon = if lon > 180.0 { lon - 360.0 } else { lon };
            f(k, lat, lon, v);
        }
    }
    Ok(())
}

/// Which cell of a grid a place is, if it is on one.
fn cell(lat: f64, lon: f64, north: f64, step: f64, rows: usize, cols: usize) -> Option<usize> {
    let (r, c) = ((north - lat) / step, (lon - WEST) / step);
    let on = |x: f64, n: usize| (x - x.round()).abs() < 1e-3 && x.round() >= 0.0 && x.round() < n as f64;
    (on(r, rows) && on(c, cols)).then(|| r.round() as usize * cols + c.round() as usize)
}

/// One frame of the upper-air file.
fn read_high(grib: Vec<u8>) -> Res<Vec<f32>> {
    let mut data = vec![f32::NAN; HIGH_FIELDS * HIGH_CELLS];
    each(grib, Part::High, |k, lat, lon, v| {
        if let Some(i) = cell(lat, lon, HIGH_NORTH, HIGH_STEP, HIGH_ROWS, HIGH_COLS) {
            data[k * HIGH_CELLS + i] = v;
        }
    })?;
    match data.iter().position(|v| !v.is_finite()) {
        Some(i) => Err(format!("upper-air field {} has gaps", i / HIGH_CELLS)),
        None => Ok(data),
    }
}

/// NOMADS first, and the copy on S3 when that fails, unless one was asked for.
fn fetch<T>(source: Option<&str>, run: i64, f: i64, part: Part, use_it: impl Fn(Vec<u8>) -> Res<T>) -> Res<T> {
    let s3 = || from_s3(run, f, part).and_then(&use_it);
    let nomads = || from_nomads(run, f, part).and_then(&use_it);
    match source {
        Some("s3") => s3(),
        Some("nomads") => nomads(),
        _ => nomads().or_else(|e| {
            eprintln!("hour {f}: {e}; trying the S3 copy");
            std::thread::sleep(Duration::from_secs(1));
            s3()
        }),
    }
}

fn gzip(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut z = GzEncoder::new(Vec::new(), Compression::best());
    z.write_all(bytes).and_then(|_| z.finish()).map_err(|e| e.to_string())
}

fn read(grib: Vec<u8>, run: i64, valid: i64) -> Res<Hour> {
    let mut data = vec![f32::NAN; FIELDS * CELLS];
    each(grib, Part::Low, |k, lat, lon, v| {
        if let Some(i) = cell(lat, lon, NORTH, STEP, ROWS, COLS) {
            data[k * CELLS + i] = v;
        }
    })?;
    let h = Hour { valid, run, data };
    check(&h)?;
    Ok(h)
}

/// Refuses an hour with gaps or impossible weather, so that a bad download
/// never reaches the site.
fn check(h: &Hour) -> Res<()> {
    if let Some(i) = h.data.iter().position(|v| !v.is_finite()) {
        return Err(format!("field {} has gaps", i / CELLS));
    }
    for r in 0..ROWS {
        for c in 0..COLS {
            let p = h.profile(NORTH - r as f64 * STEP, WEST + c as f64 * STEP)?;
            if p.top() < 16_000.0 || p.levels().len() < 12 {
                return Err(format!("the air above row {r}, column {c} is incomplete"));
            }
        }
    }
    Ok(())
}

/// Refuses upper air that is out of order or impossible.
fn check_high(u: &Upper) -> Res<()> {
    for (n, v) in u.data.chunks(HIGH_CELLS).enumerate() {
        let (level, var) = (n % HIGH_FIELDS / 4, n % 4);
        let (lo, hi) = match var { 0 => (18_000.0, 72_000.0), 1 => (150.0, 340.0), _ => (-250.0, 250.0) };
        if let Some(x) = v.iter().find(|x| !(lo..=hi).contains(*x)) {
            return Err(format!("impossible {} of {x} at {} hPa", ["height", "temperature", "wind", "wind"][var], HIGH[level]));
        }
        if var == 0 && level > 0 && v.iter().zip(&u.data[(n - 4) * HIGH_CELLS..]).any(|(a, b)| a <= b) {
            return Err(format!("the height of {} hPa is out of order", HIGH[level]));
        }
    }
    Ok(())
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

/// The newest run whose last needed hour has been published.
fn newest(hours: i64) -> Res<i64> {
    let t = now();
    for back in 0..6 {
        let run = (t / 21_600 - back) * 21_600;
        let last = t / 3600 - run / 3600 + hours;
        if curl(&["-I", &format!("{}.idx", s3_file(run, last, "0p25"))]).is_ok() {
            return Ok(run);
        }
    }
    Err("no complete forecast found in the last 36 hours".into())
}

fn parse_run(s: &str) -> Res<i64> {
    let bad = || format!("expected YYYYMMDDHH, got {s}");
    let n: i64 = s.parse().map_err(|_| bad())?;
    // Search the last ten years of run times for the matching name.
    let latest = now() / 21_600;
    (0..14_610)
        .map(|k| (latest - k) * 21_600)
        .find(|&r| { let (d, h) = names(r); (d + &h).parse() == Ok(n) })
        .ok_or_else(bad)
}

fn run() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let out = args.first().filter(|a| !a.starts_with("--")).ok_or("usage: boom-ingest OUT_DIR [--hours 48] [--run YYYYMMDDHH] [--source nomads|s3]")?;
    let hours: i64 = opt("--hours").map_or(Ok(48), |h| h.parse()).map_err(|_| "bad --hours")?;
    let (run, first) = match opt("--run") {
        Some(r) => (parse_run(&r)?, 0),
        None => { let r = newest(hours)?; (r, (now() - r) / 3600) }
    };
    if !(0..=120).contains(&hours) || first + hours > 120 {
        return Err("GFS is hourly for the first 120 hours only".into());
    }
    let source = opt("--source");
    let (date, z) = names(run);
    let folder = format!("{date}{z}");
    let dir = Path::new(out).join(&folder);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    let high = std::thread::scope(|s| {
        // One more connection fetches the upper air, every six hours.
        let high = s.spawn(|| -> Res<Value> {
            let mut data = Vec::new();
            for f in (first..=first + hours).step_by(6) {
                data.extend(fetch(source.as_deref(), run, f, Part::High, read_high)?);
            }
            let u = Upper { first: run + first * 3600, every: 21_600, data };
            check_high(&u)?;
            let (name, b) = (format!("{folder}/upper.bpu"), gzip(&u.encode()?)?);
            std::fs::write(Path::new(out).join(&name), &b).map_err(|e| e.to_string())?;
            Ok(json!({ "file": name, "bytes": b.len() }))
        });
        for _ in 0..WORKERS {
            s.spawn(|| loop {
                let f = first + next.fetch_add(1, Ordering::Relaxed) as i64;
                if f > first + hours {
                    break;
                }
                let valid = run + f * 3600;
                let got = fetch(source.as_deref(), run, f, Part::Low, |b| gzip(&read(b, run, valid)?.encode()?));
                let name = format!("{folder}/f{f:03}.bpg");
                let r = got.and_then(|b| {
                    std::fs::write(Path::new(out).join(&name), &b).map_err(|e| e.to_string())?;
                    Ok((f, json!({ "time": stamp(valid), "file": name, "bytes": b.len() })))
                });
                done.lock().unwrap().push(r.map_err(|e| format!("hour {f}: {e}")));
            });
        }
        high.join().unwrap_or_else(|_| Err("could not be read".into()))
    });
    // Only the secondary booms need the upper air, so the forecast is still
    // published without it and the page says what is missing.
    let high = high.map_err(|e| eprintln!("no upper air this time: {e}")).ok();
    // All hours or nothing: the manifest is written last, so the site keeps
    // the previous forecast if anything failed.
    let mut rows = done.into_inner().unwrap().into_iter().collect::<Res<Vec<_>>>()?;
    rows.sort_by_key(|r| r.0);
    let total = rows.iter().map(|r| r.1["bytes"].as_u64().unwrap()).sum::<u64>() + high.as_ref().map_or(0, |h| h["bytes"].as_u64().unwrap());
    let manifest = json!({
        "format": 1, "model": "NOAA GFS 0.25 degree, sampled every 0.5 degree",
        "run": stamp(run), "made": stamp(now()), "upper": high,
        "hours": rows.into_iter().map(|r| r.1).collect::<Vec<_>>(),
    });
    let tmp = Path::new(out).join("manifest.tmp");
    std::fs::write(&tmp, manifest.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, Path::new(out).join("manifest.json")).map_err(|e| e.to_string())?;
    println!("run {} UTC, {} hours, {:.1} MB", stamp(run), hours + 1, total as f64 / 1e6);
    Ok(())
}

/// `boom-ingest ask DIR JSON...`: the site's answers to raw questions about a
/// downloaded forecast, one per line, for checking the page against.
fn ask(args: &[String]) -> Res<()> {
    let (dir, questions) = args.split_first().ok_or("usage: boom-ingest ask DIR JSON...")?;
    let open = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut planner = Planner::new();
    planner.add_terrain(&open(Path::new("web/data/terrain.bin"))?)?;
    let manifest: Value = serde_json::from_slice(&open(&Path::new(dir).join("manifest.json"))?).map_err(|e| e.to_string())?;
    let hours = manifest["hours"].as_array().ok_or("no hours in the manifest")?;
    for (k, h) in hours.iter().enumerate() {
        let packed = open(&Path::new(dir).join(h["file"].as_str().ok_or("an hour has no file")?))?;
        let mut b = Vec::new();
        GzDecoder::new(&packed[..]).read_to_end(&mut b).map_err(|e| e.to_string())?;
        if k == 0 {
            planner.call(&json!({ "op": "forecast", "first": Hour::decode(&b)?.valid, "count": hours.len() }).to_string());
        }
        planner.add_hour(&b)?;
    }
    if let Some(file) = manifest["upper"]["file"].as_str() {
        let mut b = Vec::new();
        GzDecoder::new(&open(&Path::new(dir).join(file))?[..]).read_to_end(&mut b).map_err(|e| e.to_string())?;
        planner.add_upper(&b)?;
    }
    for q in questions {
        println!("{}", planner.call(q));
    }
    Ok(())
}

const DAY: i64 = 86_400;

/// Midnight runs for the error study. January to March every 8 days, because
/// that is where the first study had nothing, and every 20 days otherwise.
/// 2022 is the first full year of the present model (GFS 16).
fn old_runs() -> Vec<i64> {
    let (first, last) = (18_993 * DAY, 20_796 * DAY); // 2022-01-01 to 2026-12-09
    let month = |t: i64| stamp(t)[5..7].parse::<i64>().unwrap_or(0);
    let mut out: Vec<i64> = Vec::new();
    let mut t = first;
    while t <= last {
        out.push(t);
        t += if month(t) <= 3 { 8 } else { 20 } * DAY;
    }
    out
}

/// `boom-ingest past DIR`: each old run 12 to 72 hours ahead, and the starting
/// weather of the runs one and two days later to compare whole routes with.
/// Half-degree files hold the same points as the website's grid. Files already
/// here are skipped, so a stopped download can carry on.
fn past(dir: &str) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let jobs: Vec<(i64, i64)> = old_runs().into_iter()
        .flat_map(|r| [(r, 12), (r, 24), (r, 36), (r, 48), (r, 72), (r + DAY, 0), (r + 2 * DAY, 0)]).collect();
    let (next, bad) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for _ in 0..2 * WORKERS {
            s.spawn(|| while let Some(&(run, f)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                let (d, h) = names(run);
                let path = format!("{dir}/{d}{h}-f{f:03}.bpg");
                if Path::new(&path).exists() {
                    continue;
                }
                let got = s3_fields(run, f, "0p50", Part::Low).and_then(|b| read(b, run, run + f * 3600)?.encode()).and_then(|b| {
                    let mut z = GzEncoder::new(Vec::new(), Compression::default());
                    let b = z.write_all(&b).and_then(|_| z.finish()).map_err(|e| e.to_string())?;
                    let part = format!("{path}.part");
                    std::fs::write(&part, b).and_then(|_| std::fs::rename(&part, &path)).map_err(|e| e.to_string())
                });
                if let Err(e) = got {
                    bad.fetch_add(1, Ordering::Relaxed);
                    eprintln!("{d} hour {f}: {e}");
                }
            });
        }
    });
    println!("{} files wanted, {} failed", jobs.len(), bad.load(Ordering::Relaxed));
    Ok(())
}

/// `boom-ingest check`: how far the site's half-degree grid is from the full
/// quarter-degree forecast, at the points in the middle of each square, where
/// the difference is largest. Also the cost of the coarser height step.
fn compare() -> Res<()> {
    let run = newest(6)?;
    let (bytes, valid) = (from_nomads(run, 6, Part::Low)?, run + 6 * 3600);
    let mut full = vec![[f32::NAN; FIELDS]; CELLS];
    each(bytes.clone(), Part::Low, |k, lat, lon, v| {
        let (r, c) = ((NORTH - lat) / STEP - 0.5, (lon - WEST) / STEP - 0.5);
        if (r - r.round()).abs() < 1e-3 && (c - c.round()).abs() < 1e-3 && r > -0.1 && c > -0.1 {
            full[r.round() as usize * COLS + c.round() as usize][k] = v;
        }
    })?;
    let h = Hour::decode(&read(bytes, run, valid)?.encode()?)?;
    let (mut grid, mut steps, mut lost) = (Vec::new(), Vec::new(), 0);
    for r in (0..ROWS - 1).step_by(2) {
        for c in (0..COLS - 1).step_by(2) {
            let (lat, lon) = (NORTH - (r as f64 + 0.5) * STEP, WEST + (c as f64 + 0.5) * STEP);
            // The same place as a grid holding only the full forecast's values.
            let mut one = h.clone();
            for k in 0..FIELDS {
                for o in [0, 1, COLS, COLS + 1] {
                    one.data[k * CELLS + r * COLS + c + o] = full[r * COLS + c][k];
                }
            }
            let (a, b) = (h.profile(lat, lon)?, one.profile(lat, lon)?);
            for heading in [60.0, 250.0] {
                let limit = |p: &Profile, step| -> Option<f64> {
                    let ground = a.base().max(b.base());
                    let c = Column::with_step(p, ground, p.cruise_height(45_000.0 * FT).ok()?, step).ok()?;
                    c.limit(heading, Buffer::Signal(100.0)).mach_buffered
                };
                match (limit(&a, 25.0), limit(&b, 25.0), limit(&a, 100.0)) {
                    (Some(x), Some(y), Some(z)) => {
                        grid.push(x - y);
                        steps.push(z - x);
                    }
                    _ => lost += 1,
                }
            }
        }
    }
    let show = |name: &str, d: &mut Vec<f64>| {
        let n = d.len() as f64;
        let mean = d.iter().sum::<f64>() / n;
        let rms = (d.iter().map(|x| x * x).sum::<f64>() / n).sqrt();
        d.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
        let (p95, max) = (d[(n * 0.95) as usize].abs(), d[d.len() - 1].abs());
        println!("{name}: n {n}, mean {mean:+.5}, rms {rms:.5}, 95% within {p95:.5}, largest {max:.5}");
        json!({ "n": n, "mean": mean, "rms": rms, "p95": p95, "max": max })
    };
    let out = json!({ "valid": stamp(valid), "run": stamp(run), "unanswered": lost,
        "half_degree_grid": show("half-degree grid", &mut grid), "step_100_m": show("100 m height step", &mut steps) });
    std::fs::write("results/grid-check.json", format!("{out:#}\n")).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("ask") => ask(&args[1..]),
        Some("check") => compare(),
        Some("bends") => match &args[1..] { [dir, out] => bends::bends(dir, out), _ => Err("usage: boom-ingest bends DIR OUT.json".into()) },
        Some("past") => args.get(1).ok_or("usage: boom-ingest past DIR".to_string()).and_then(|d| past(d)),
        _ => run(),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("boom-ingest: {e}"); ExitCode::FAILURE }
    }
}
