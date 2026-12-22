//! Makes the website's weather files from NOAA's GFS forecast.
//!
//! boom-ingest OUT_DIR [--hours 48] [--run YYYYMMDDHH] [--source nomads|s3]
//! boom-ingest OUT_DIR --world [--hours 48] [--run YYYYMMDDHH]
//! boom-ingest ask DIR JSON...
//! boom-ingest past DIR     old forecasts for the error study, 2022 on
//!
//! NOMADS cuts out the country before sending it (about 4 MB an hour). The
//! open data bucket on S3 sends whole-globe fields (about 75 MB an hour) and
//! is the fallback when NOMADS does not answer. The world forecast uses the
//! bucket's one degree files, every three hours.
mod bends;

use boom_core::{Buffer, Column, Profile, FT};
use boom_data::grid::{
    field, stamp, Frames, Grid, Hour, Upper, CELLS, COLS, FIELDS, HIGH, HIGH_FIELDS, HIGH_NORTH, LEVELS, NORTH, ROWS, STEP, US, US_HIGH, WEST,
    WORLD, WORLD_HIGH,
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
/// Hours between the world forecast's files.
const WORLD_EVERY: i64 = 3;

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

/// One frame of the upper-air file.
fn read_high(grib: Vec<u8>, grid: &Grid) -> Res<Vec<f32>> {
    let n = grid.cells();
    let mut data = vec![f32::NAN; HIGH_FIELDS * n];
    each(grib, Part::High, |k, lat, lon, v| {
        if let Some(i) = grid.cell(lat, lon) {
            data[k * n + i] = v;
        }
    })?;
    match data.iter().position(|v| !v.is_finite()) {
        Some(i) => Err(format!("upper-air field {} has gaps", i / n)),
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

fn read(grib: Vec<u8>, grid: &'static Grid, run: i64, valid: i64) -> Res<Hour> {
    let n = grid.cells();
    let mut data = vec![f32::NAN; FIELDS * n];
    each(grib, Part::Low, |k, lat, lon, v| {
        if let Some(i) = grid.cell(lat, lon) {
            data[k * n + i] = v;
        }
    })?;
    let h = Hour { valid, run, grid, data };
    check(&h)?;
    Ok(h)
}

/// Refuses an hour with gaps or impossible weather, so that a bad download
/// never reaches the site.
fn check(h: &Hour) -> Res<()> {
    let g = h.grid;
    if let Some(i) = h.data.iter().position(|v| !v.is_finite()) {
        return Err(format!("field {} has gaps", i / g.cells()));
    }
    // Polar winters bring 70 hPa lower down, and Tibet leaves fewer levels above ground.
    let (top, levels) = if *g == US { (16_000.0, 12) } else { (14_500.0, 10) };
    for r in 0..g.rows {
        for c in 0..g.cols {
            let (lat, lon) = g.place(r, c);
            let p = h.profile(lat, lon)?;
            if p.top() < top || p.levels().len() < levels {
                return Err(format!("the air above row {r}, column {c} is incomplete"));
            }
        }
    }
    Ok(())
}

/// Refuses upper air that is out of order or impossible.
fn check_high(u: &Upper) -> Res<()> {
    let cells = u.grid.cells();
    for (n, v) in u.data.chunks(cells).enumerate() {
        let (level, var) = (n % HIGH_FIELDS / 4, n % 4);
        let (lo, hi) = match var { 0 => (16_000.0, 76_000.0), 1 => (150.0, 340.0), _ => (-250.0, 250.0) };
        if let Some(x) = v.iter().find(|x| !(lo..=hi).contains(*x)) {
            return Err(format!("impossible {} of {x} at {} hPa", ["height", "temperature", "wind", "wind"][var], HIGH[level]));
        }
        if var == 0 && level > 0 && v.iter().zip(&u.data[(n - 4) * cells..]).any(|(a, b)| a <= b) {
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
    // The world's files are further apart, so the first is the last one before now.
    let world = args.iter().any(|a| a == "--world");
    let (grid, high_grid, every) = if world { (&WORLD, &WORLD_HIGH, WORLD_EVERY) } else { (&US, &US_HIGH, 1) };
    let first = first - first % every;
    if hours % every != 0 { return Err(format!("--hours must be a multiple of {every}")); }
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
                data.extend(if world { read_high(s3_fields(run, f, "1p00", Part::High)?, high_grid)? }
                    else { fetch(source.as_deref(), run, f, Part::High, |b| read_high(b, high_grid))? });
            }
            let u = Upper { first: run + first * 3600, every: 21_600, grid: high_grid, data };
            check_high(&u)?;
            let (name, b) = (format!("{folder}/upper.bpu"), gzip(&u.encode()?)?);
            std::fs::write(Path::new(out).join(&name), &b).map_err(|e| e.to_string())?;
            Ok(json!({ "file": name, "bytes": b.len() }))
        });
        for _ in 0..WORKERS {
            s.spawn(|| loop {
                let f = first + every * next.fetch_add(1, Ordering::Relaxed) as i64;
                if f > first + hours {
                    break;
                }
                let valid = run + f * 3600;
                let make = |b| gzip(&read(b, grid, run, valid)?.encode()?);
                let got = if world { s3_fields(run, f, "1p00", Part::Low).and_then(make) } else { fetch(source.as_deref(), run, f, Part::Low, make) };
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
        "format": 1, "every": every,
        "model": if world { "NOAA GFS, 1 degree" } else { "NOAA GFS 0.25 degree, sampled every 0.5 degree" },
        "run": stamp(run), "made": stamp(now()), "upper": high,
        "hours": rows.into_iter().map(|r| r.1).collect::<Vec<_>>(),
    });
    let tmp = Path::new(out).join("manifest.tmp");
    std::fs::write(&tmp, manifest.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, Path::new(out).join("manifest.json")).map_err(|e| e.to_string())?;
    println!("run {} UTC, {} hours ahead, {:.1} MB", stamp(run), hours, total as f64 / 1e6);
    Ok(())
}

/// `boom-ingest ask DIR JSON...`: the site's answers to raw questions about a
/// downloaded forecast, one per line, for checking the page against.
fn ask(args: &[String]) -> Res<()> {
    let (dir, questions) = args.split_first().ok_or("usage: boom-ingest ask DIR JSON...")?;
    let open = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut planner = Planner::new();
    let manifest: Value = serde_json::from_slice(&open(&Path::new(dir).join("manifest.json"))?).map_err(|e| e.to_string())?;
    let hours = manifest["hours"].as_array().ok_or("no hours in the manifest")?;
    let every = manifest["every"].as_u64().unwrap_or(1) as usize;
    for (k, h) in hours.iter().enumerate() {
        let packed = open(&Path::new(dir).join(h["file"].as_str().ok_or("an hour has no file")?))?;
        let mut b = Vec::new();
        GzDecoder::new(&packed[..]).read_to_end(&mut b).map_err(|e| e.to_string())?;
        if k == 0 {
            let world = Hour::decode(&b)?.grid.wraps();
            planner.add_terrain(&open(Path::new(if world { "web/data/world-terrain.bin" } else { "web/data/terrain.bin" }))?)?;
            planner.add_away(&open(Path::new("web/data/land.bin"))?, false)?;
            if let Ok(b) = std::fs::read("web/data/people.bin") { planner.add_away(&b, true)?; }
            planner.call(&json!({ "op": "forecast", "first": Hour::decode(&b)?.valid, "every": every, "count": (hours.len() - 1) * every + 1 }).to_string());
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
                let got = s3_fields(run, f, "0p50", Part::Low).and_then(|b| read(b, &US, run, run + f * 3600)?.encode()).and_then(|b| {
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

/// Prints and returns the size of a list of differences.
fn show(name: &str, d: &mut [f64]) -> Value {
    let n = d.len() as f64;
    let mean = d.iter().sum::<f64>() / n;
    let rms = (d.iter().map(|x| x * x).sum::<f64>() / n).sqrt();
    d.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    let (p95, max) = (d[(n * 0.95) as usize].abs(), d[d.len() - 1].abs());
    println!("{name}: n {n}, mean {mean:+.5}, rms {rms:.5}, 95% within {p95:.5}, largest {max:.5}");
    json!({ "n": n, "mean": mean, "rms": rms, "p95": p95, "max": max })
}

/// `boom-ingest check-world`: how far the world's one degree, three-hourly
/// forecast is from the full quarter-degree one, in the middle of each square,
/// where the difference is largest.
fn compare_world() -> Res<()> {
    let run = newest(18)?;
    let coarse = |f: i64| read(s3_fields(run, f, "1p00", Part::Low)?, &WORLD, run, run + f * 3600);
    let frames = [6, 9, 12, 15, 18].map(coarse).into_iter().collect::<Res<Vec<_>>>()?;
    // The full forecast at the middle of each square, for the hours to compare.
    let full = |f: i64| -> Res<Vec<[f32; FIELDS]>> {
        let mut out = vec![[f32::NAN; FIELDS]; 180 * 360];
        each(s3_fields(run, f, "0p25", Part::Low)?, Part::Low, |k, lat, lon, v| {
            let (r, c) = (89.5 - lat, lon + 179.5);
            if (r - r.round()).abs() < 1e-3 && (c - c.round()).abs() < 1e-3 { out[r.round() as usize * 360 + c.round() as usize][k] = v; }
        })?;
        Ok(out)
    };
    let (at12, at13) = (full(12)?, full(13)?);
    let tests: [(&str, Frames, &Vec<[f32; FIELDS]>); 4] = [
        ("one degree, stored hour", Frames::one(&frames[2]), &at12),
        ("one degree, between hours 3 apart", Frames::between(&frames[2], &frames[3], 1.0 / 3.0), &at13),
        ("one degree, between hours 6 apart", Frames::between(&frames[1], &frames[3], 0.5), &at12),
        ("one degree, between hours 12 apart", Frames::between(&frames[0], &frames[4], 0.5), &at12),
    ];
    let mut out = json!({ "run": stamp(run) });
    for (name, air, truth) in tests {
        let (mut all, mut lost) = (Vec::new(), 0);
        for r in (15..165).step_by(3) {
            for c in (0..360).step_by(3) {
                let (lat, lon) = (89.5 - r as f64, c as f64 - 179.5);
                let v = truth[r * 360 + c];
                // A small world holding only the full forecast's values.
                let level = |z: usize, p: f64| boom_core::Level { z: v[z] as f64, p, t: v[z + 1] as f64, east: v[z + 2] as f64, north: v[z + 3] as f64 };
                let mut ls = vec![boom_core::Level { z: v[0] as f64, p: v[1] as f64, t: v[2] as f64, east: v[3] as f64, north: v[4] as f64 }];
                for (n, &p) in LEVELS.iter().enumerate() {
                    let l = level(field(n, 0), p as f64 * 100.0);
                    if l.z > ls[0].z + 10.0 && l.p < ls[0].p { ls.push(l); }
                }
                let (a, b) = (air.profile(lat, lon)?, Profile::new(ls).map_err(|e| e.to_string())?);
                for heading in [60.0, 250.0] {
                    let limit = |p: &Profile| -> Option<f64> {
                        let c = Column::with_step(p, a.base().max(b.base()), p.cruise_height(45_000.0 * FT).ok()?, 25.0).ok()?;
                        c.limit(heading, Buffer::Signal(100.0)).mach_buffered
                    };
                    match (limit(&a), limit(&b)) { (Some(x), Some(y)) => all.push(x - y), _ => lost += 1 }
                }
            }
        }
        out[name] = show(name, &mut all);
        out[name]["unanswered"] = json!(lost);
    }
    std::fs::write("results/world-grid-check.json", format!("{out:#}\n")).map_err(|e| e.to_string())
}

/// `boom-ingest check-reach DIR`: how far from the aircraft its boom can land
/// over the sea, in a downloaded world forecast. Only booms of 0.11 lb/ft² or
/// more count, the limit the FAA proposed in 2026. It shows how far out the
/// planner has to check.
fn reach(dir: &str) -> Res<()> {
    let dir = Path::new(dir);
    let manifest: Value = serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let machs = [1.03, 1.05, 1.1, 1.15, 1.2, 1.3, 1.4, 1.7, 2.0, 3.0];
    let heights = [35_000.0, 45_000.0, 60_000.0];
    let craft = boom_core::boom::Aircraft { length: 61.7, weight: 1.4e6 };
    let land = std::fs::read("web/data/land.bin").map_err(|e| e.to_string())?;
    let mut far = vec![Vec::<(f64, f64, f64, f64)>::new(); machs.len() * heights.len()];
    let hours = manifest["hours"].as_array().ok_or("no hours in the manifest")?;
    for h in [&hours[0], &hours[hours.len() / 2]] {
        let mut b = Vec::new();
        let packed = std::fs::read(dir.join(h["file"].as_str().ok_or("an hour has no file")?)).map_err(|e| e.to_string())?;
        GzDecoder::new(&packed[..]).read_to_end(&mut b).map_err(|e| e.to_string())?;
        let h = Hour::decode(&b)?;
        let air = Frames::one(&h);
        let places: Vec<(f64, f64)> = (-75..=80).step_by(5).flat_map(|a| (-180..180).step_by(5).map(move |o| (a as f64, o as f64)))
            .filter(|p| land[((90.0 - p.0) * 4.0) as usize * 1440 + ((p.1 + 180.0) * 4.0) as usize] > 0).collect();
        let next = AtomicUsize::new(0);
        let all = Mutex::new(&mut far);
        std::thread::scope(|s| {
            for _ in 0..2 * WORKERS {
                s.spawn(|| while let Some(&(lat, lon)) = places.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Ok(p) = air.profile(lat, lon) else { continue };
                    for (i, ft) in heights.iter().enumerate() {
                        let Ok(z) = p.cruise_height(ft * FT) else { continue };
                        let path = boom_core::boom::Path::with_step(&p, p.base(), z, 50.0);
                        for (j, &m) in machs.iter().enumerate() {
                            for k in 0..8 {
                                let r = path.reach(k as f64 * 45.0, m, craft, 0.11 * 47.88) / 1000.0;
                                if r > 0.0 { all.lock().unwrap()[i * machs.len() + j].push((r, lat, lon, k as f64 * 45.0)); }
                            }
                        }
                    }
                });
            }
        });
    }
    let mut out = Vec::new();
    for (k, f) in far.iter_mut().enumerate() {
        if f.is_empty() { continue; }
        f.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = |s: f64| f[((f.len() - 1) as f64 * s) as usize].0;
        let top = f[f.len() - 1];
        let (ft, m) = (heights[k / machs.len()], machs[k % machs.len()]);
        println!("{ft} ft Mach {m}: n {}, half within {:.0} km, 95% {:.0}, 99% {:.0}, 99.9% {:.0}, farthest {:.0} at {:?}", f.len(), at(0.5), at(0.95), at(0.99), at(0.999), top.0, (top.1, top.2, top.3));
        out.push(json!({ "alt_ft": ft, "mach": m, "n": f.len(), "p50_km": at(0.5), "p95_km": at(0.95), "p99_km": at(0.99), "p999_km": at(0.999), "max_km": top.0 }));
    }
    let out = json!({ "run": manifest["run"], "rows": out });
    std::fs::write("results/reach-check.json", format!("{out:#}\n")).map_err(|e| e.to_string())
}

/// `boom-ingest check-margin`: how far a day-old forecast is wrong about where
/// booms land over the sea. Both forecasts are for the same moments, one made 24
/// hours before the other. A straight coast is imagined on five sides of the
/// aircraft, and the boom nearest to it is compared, over every speed from Mach
/// 1.02 to 1.7. Positive means the boom comes closer to land than planned.
fn margin() -> Res<()> {
    let new = newest(18)?;
    let old = new - 24 * 3600;
    let land = std::fs::read("web/data/land.bin").map_err(|e| e.to_string())?;
    let craft = boom_core::boom::Aircraft { length: 61.7, weight: 1.4e6 };
    let places: Vec<(f64, f64)> = (-75..=80).step_by(5).flat_map(|a| (-180..180).step_by(5).map(move |o| (a as f64, o as f64)))
        .filter(|p| land[((90.0 - p.0) * 4.0) as usize * 1440 + ((p.1 + 180.0) * 4.0) as usize] > 0).collect();
    let near = |p: &Profile, ground: f64, ft: f64, heading: f64| -> Option<[f64; 5]> {
        let path = boom_core::boom::Path::with_step(p, ground, p.cruise_height(ft * FT).ok()?, 100.0);
        let all: Vec<(f64, f64)> = [1.02, 1.05, 1.1, 1.15, 1.2, 1.3, 1.5, 1.7].iter()
            .flat_map(|&m| path.footprint(heading, m, craft, 0.11 * 47.88, 5.0)).collect();
        (!all.is_empty()).then(|| [-90.0f64, -45.0, 0.0, 45.0, 90.0].map(|b| {
            let (s, c) = b.to_radians().sin_cos();
            all.iter().map(|&(ahead, side)| ahead * c + side * s).fold(f64::MIN, f64::max) / 1000.0
        }))
    };
    let (all, lost) = (Mutex::new(vec![Vec::new(); 2]), AtomicUsize::new(0));
    for f in [6, 18] {
        let get = |run: i64, f: i64| read(s3_fields(run, f, "1p00", Part::Low)?, &WORLD, run, run + f * 3600);
        let (a, b) = (get(old, f + 24)?, get(new, f)?);
        let (a, b) = (Frames::one(&a), Frames::one(&b));
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..2 * WORKERS {
                s.spawn(|| while let Some(&(lat, lon)) = places.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (Ok(p), Ok(q)) = (a.profile(lat, lon), b.profile(lat, lon)) else { continue };
                    let ground = p.base().max(q.base());
                    for (i, ft) in [38_000.0, 50_000.0].into_iter().enumerate() {
                        for heading in [0.0, 90.0, 180.0, 270.0] {
                            match (near(&p, ground, ft, heading), near(&q, ground, ft, heading)) {
                                (Some(x), Some(y)) => all.lock().unwrap()[i].extend((0..5).map(|k| y[k] - x[k])),
                                _ => { lost.fetch_add(1, Ordering::Relaxed); }
                            }
                        }
                    }
                });
            }
        });
    }
    let mut rows = Vec::new();
    for (ft, d) in [38_000, 50_000].into_iter().zip(all.into_inner().map_err(|e| e.to_string())?.iter_mut()) {
        d.sort_by(f64::total_cmp);
        let at = |s: f64| d[((d.len() - 1) as f64 * s) as usize];
        let past = |km: f64| d.iter().filter(|x| **x > km).count() as f64 / d.len() as f64;
        rows.push(json!({ "alt_ft": ft, "n": d.len(), "p50_km": at(0.5), "p90_km": at(0.9), "p95_km": at(0.95), "p99_km": at(0.99), "max_km": at(1.0),
            "share_over_10_km": past(10.0), "share_over_20_km": past(20.0), "share_over_30_km": past(30.0), "share_over_50_km": past(50.0) }));
    }
    let out = json!({ "run": stamp(new), "earlier_run": stamp(old), "unanswered": lost.into_inner(), "rows": rows });
    println!("{out:#}");
    std::fs::write("results/margin-check.json", format!("{out:#}\n")).map_err(|e| e.to_string())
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
    let h = Hour::decode(&read(bytes, &US, run, valid)?.encode()?)?;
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
    let out = json!({ "valid": stamp(valid), "run": stamp(run), "unanswered": lost,
        "half_degree_grid": show("half-degree grid", &mut grid), "step_100_m": show("100 m height step", &mut steps) });
    std::fs::write("results/grid-check.json", format!("{out:#}\n")).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("ask") => ask(&args[1..]),
        Some("check") => compare(),
        Some("check-world") => compare_world(),
        Some("check-margin") => margin(),
        Some("check-reach") => args.get(1).ok_or("usage: boom-ingest check-reach DIR".to_string()).and_then(|d| reach(d)),
        Some("bends") => match &args[1..] { [dir, out] => bends::bends(dir, out), _ => Err("usage: boom-ingest bends DIR OUT.json".into()) },
        Some("past") => args.get(1).ok_or("usage: boom-ingest past DIR".to_string()).and_then(|d| past(d)),
        _ => run(),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("boom-ingest: {e}"); ExitCode::FAILURE }
    }
}
