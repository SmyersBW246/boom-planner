//! Weather and terrain for the whole country, in the small files the website
//! serves. `boom-ingest` writes the weather files from NOAA's GFS and the page
//! reads them, both with the code below.
use boom_core::{Level, Profile};

/// Pressure levels kept, hPa, from the ground up. 60,000 ft is 71.7 hPa.
pub const LEVELS: [u16; 22] = [
    1000, 975, 950, 925, 900, 850, 800, 750, 700, 650, 600, 550, 500, 450, 400, 350, 300, 250, 200,
    150, 100, 70,
];
pub const NORTH: f64 = 53.0; // the shortest Seattle to Maine route passes over Canada
pub const WEST: f64 = -126.0;
pub const STEP: f64 = 0.5;
pub const ROWS: usize = 59; // 53 N to 24 N
pub const COLS: usize = 121; // 126 W to 66 W
pub const CELLS: usize = ROWS * COLS;
const SURFACE: usize = 5;
pub const FIELDS: usize = SURFACE + 4 * LEVELS.len();
const MAGIC: &[u8; 4] = b"BPG1";
const HEAD: usize = 4 + 8 + 8;

/// Number of whole steps one stored unit stands for: (offset, step).
/// Fields 0 to 4 are surface height (m), pressure (Pa), 2 m temperature (K)
/// and 10 m wind (m/s). Then height, temperature and wind at each level.
fn unit(field: usize) -> (f64, f64) {
    let kind = if field < SURFACE { field } else { [0, 2, 3, 4][(field - SURFACE) % 4] };
    match kind {
        0 => (0.0, 1.0),
        1 => (80_000.0, 2.0),
        2 => (250.0, 0.1),
        _ => (0.0, 0.1),
    }
}

/// Position of a field: variable 0 height, 1 temperature, 2 east, 3 north.
pub fn field(level: usize, variable: usize) -> usize {
    SURFACE + level * 4 + variable
}

/// One forecast hour over the whole grid.
#[derive(Clone)]
pub struct Hour {
    /// Seconds since 1970, UTC: when the forecast is for, and when the model started.
    pub valid: i64,
    pub run: i64,
    /// FIELDS blocks of CELLS values, rows from north to south.
    pub data: Vec<f32>,
}

impl Hour {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let head = [&MAGIC[..], &self.valid.to_le_bytes(), &self.run.to_le_bytes()].concat();
        Ok([head, pack(&self.data, FIELDS, CELLS, COLS, unit)?].concat())
    }

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        if b.len() != HEAD + 2 * FIELDS * CELLS || &b[..4] != MAGIC {
            return Err("this is not a weather file the planner can read".into());
        }
        Ok(Self { valid: time(b, 4), run: time(b, 12), data: unpack(&b[HEAD..], FIELDS, CELLS, COLS, unit) })
    }

    /// The air above a place, between the four grid points around it.
    pub fn profile(&self, lat: f64, lon: f64) -> Result<Profile, String> {
        Profile::new(self.levels(lat, lon)?).map_err(|e| e.to_string())
    }

    fn levels(&self, lat: f64, lon: f64) -> Result<Vec<Level>, String> {
        let (r, c) = ((NORTH - lat) / STEP, (lon - WEST) / STEP);
        if !(0.0..=(ROWS - 1) as f64).contains(&r) || !(0.0..=(COLS - 1) as f64).contains(&c) {
            return Err("this place is outside the area covered".into());
        }
        let at = |f: usize| blend(&self.data[f * CELLS..(f + 1) * CELLS], ROWS, COLS, r, c);
        let ground = Level { z: at(0), p: at(1), t: at(2), east: at(3), north: at(4) };
        let mut ls = vec![ground];
        for (n, &hpa) in LEVELS.iter().enumerate() {
            let l = Level {
                z: at(field(n, 0)),
                p: hpa as f64 * 100.0,
                t: at(field(n, 1)),
                east: at(field(n, 2)),
                north: at(field(n, 3)),
            };
            // The model also fills in levels that are underground.
            if l.z > ground.z + 10.0 && l.p < ground.p {
                ls.push(l);
            }
        }
        Ok(ls)
    }

    /// The air above a place up to about 65 km. Places outside the area get
    /// the air at its nearest edge.
    pub fn tall(&self, upper: &Upper, lat: f64, lon: f64) -> Result<Profile, String> {
        let lat = lat.clamp(NORTH - STEP * (ROWS - 1) as f64, NORTH);
        let lon = lon.clamp(WEST, WEST + STEP * (COLS - 1) as f64);
        let mut ls = self.levels(lat, lon)?;
        ls.extend(upper.levels(self.valid, lat, lon));
        Profile::new(ls).map_err(|e| e.to_string())
    }
}

/// Between the four points around row `r` and column `c`.
fn blend(v: &[f32], rows: usize, cols: usize, r: f64, c: f64) -> f64 {
    let (i, j) = ((r as usize).min(rows - 2), (c as usize).min(cols - 2));
    let (y, x) = (r - i as f64, c - j as f64);
    let v = |o: usize| v[i * cols + j + o] as f64;
    (1.0 - y) * ((1.0 - x) * v(0) + x * v(1)) + y * ((1.0 - x) * v(cols) + x * v(cols + 1))
}

/// The air from 20 to about 65 km, which only secondary booms need. One small
/// file holds the whole forecast, on a coarser grid and every six hours.
pub struct Upper {
    /// Seconds since 1970, UTC, of the first frame, and between frames.
    pub first: i64,
    pub every: i64,
    /// Frames of HIGH_FIELDS blocks of HIGH_CELLS values, rows from north to south.
    pub data: Vec<f32>,
}

/// Pressure levels of the upper-air file, hPa.
pub const HIGH: [f64; 13] = [50.0, 30.0, 20.0, 10.0, 7.0, 5.0, 3.0, 2.0, 1.0, 0.7, 0.4, 0.2, 0.1];
pub const HIGH_NORTH: f64 = 54.0;
pub const HIGH_STEP: f64 = 2.0;
pub const HIGH_ROWS: usize = 16; // 54 N to 24 N
pub const HIGH_COLS: usize = 31; // 126 W to 66 W
pub const HIGH_CELLS: usize = HIGH_ROWS * HIGH_COLS;
/// Height, temperature, east and north wind at each level.
pub const HIGH_FIELDS: usize = 4 * HIGH.len();
const HIGH_MAGIC: &[u8; 4] = b"BPU1";

fn high_unit(field: usize) -> (f64, f64) {
    [(0.0, 4.0), (250.0, 0.1), (0.0, 0.1), (0.0, 0.1)][field % 4]
}

impl Upper {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let mut out = [&HIGH_MAGIC[..], &self.first.to_le_bytes(), &self.every.to_le_bytes()].concat();
        for frame in self.data.chunks(HIGH_FIELDS * HIGH_CELLS) {
            out.extend(pack(frame, HIGH_FIELDS, HIGH_CELLS, HIGH_COLS, high_unit)?);
        }
        Ok(out)
    }

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        let size = 2 * HIGH_FIELDS * HIGH_CELLS;
        if b.len() < HEAD + size || !(b.len() - HEAD).is_multiple_of(size) || &b[..4] != HIGH_MAGIC || time(b, 12) <= 0 {
            return Err("this is not an upper-air file the planner can read".into());
        }
        let data = b[HEAD..].chunks(size).flat_map(|f| unpack(f, HIGH_FIELDS, HIGH_CELLS, HIGH_COLS, high_unit)).collect();
        Ok(Self { first: time(b, 4), every: time(b, 12), data })
    }

    /// Straight-line between the frames before and after, and the last frame after that.
    fn levels(&self, valid: i64, lat: f64, lon: f64) -> Vec<Level> {
        let size = HIGH_FIELDS * HIGH_CELLS;
        let last = self.data.len() / size - 1;
        let g = ((valid - self.first) as f64 / self.every as f64).clamp(0.0, last as f64);
        let k = (g as usize).min(last.saturating_sub(1));
        let f = g - k as f64;
        let (r, c) = ((HIGH_NORTH - lat) / HIGH_STEP, (lon - WEST) / HIGH_STEP);
        let at = |field: usize| {
            let one = |k: usize| {
                let start = k.min(last) * size + field * HIGH_CELLS;
                blend(&self.data[start..start + HIGH_CELLS], HIGH_ROWS, HIGH_COLS, r, c)
            };
            (1.0 - f) * one(k) + f * one(k + 1)
        };
        HIGH.iter().enumerate()
            .map(|(n, hpa)| Level { z: at(4 * n), p: hpa * 100.0, t: at(4 * n + 1), east: at(4 * n + 2), north: at(4 * n + 3) })
            .collect()
    }
}

fn time(b: &[u8], i: usize) -> i64 {
    i64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

/// Stored as differences between neighbours, all low bytes and then all high
/// bytes, which gzip shrinks to about a third.
fn pack(data: &[f32], fields: usize, cells: usize, cols: usize, unit: fn(usize) -> (f64, f64)) -> Result<Vec<u8>, String> {
    if data.len() != fields * cells {
        return Err("wrong number of values".into());
    }
    let (mut low, mut high) = (Vec::new(), Vec::new());
    for (f, block) in data.chunks(cells).enumerate() {
        let (base, step) = unit(f);
        let mut ints: Vec<i16> = Vec::with_capacity(cells);
        for (i, &v) in block.iter().enumerate() {
            let n = ((v as f64 - base) / step).round();
            if !(-32_768.0..=32_767.0).contains(&n) {
                return Err(format!("field {f} has an impossible value {v}"));
            }
            let d = (n as i16).wrapping_sub(before(&ints, i, cols));
            ints.push(n as i16);
            // Fold negatives in between positives: 0, -1, 1, -2, 2...
            let [a, b] = ((d << 1) ^ (d >> 15)).to_le_bytes();
            low.push(a);
            high.push(b);
        }
    }
    Ok([low, high].concat())
}

fn unpack(b: &[u8], fields: usize, cells: usize, cols: usize, unit: fn(usize) -> (f64, f64)) -> Vec<f32> {
    let mut data = Vec::with_capacity(fields * cells);
    let (low, high) = b.split_at(fields * cells);
    for f in 0..fields {
        let (base, step) = unit(f);
        let mut ints: Vec<i16> = Vec::with_capacity(cells);
        for i in 0..cells {
            let u = u16::from_le_bytes([low[f * cells + i], high[f * cells + i]]);
            let d = (u >> 1) as i16 ^ -((u & 1) as i16);
            ints.push(d.wrapping_add(before(&ints, i, cols)));
        }
        data.extend(ints.iter().map(|&n| (base + n as f64 * step) as f32));
    }
    data
}

/// The value a stored difference is measured from: the neighbour to the west,
/// or to the north at the start of a row.
fn before(v: &[i16], i: usize, cols: usize) -> i16 {
    match i {
        0 => 0,
        _ if i.is_multiple_of(cols) => v[i - cols],
        _ => v[i - 1],
    }
}

/// Highest ground in each tenth of a degree (USGS GMTED2010, maximum product),
/// in units of 20 m, rounded up.
pub struct Terrain(Vec<u8>);

impl Terrain {
    const N: f64 = 10.0; // cells per degree
    pub const ROWS: usize = 290;
    pub const COLS: usize = 600;

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        if b.len() != Self::ROWS * Self::COLS {
            return Err("this is not the terrain file".into());
        }
        Ok(Self(b.to_vec()))
    }

    /// Highest ground in every cell touched by a box around a place, m.
    pub fn highest(&self, lat: f64, lon: f64, dlat: f64, dlon: f64) -> f64 {
        let cell = |v: f64, n: usize| ((v * Self::N).floor().max(0.0) as usize).min(n - 1);
        let (r0, r1) = (cell(NORTH - lat - dlat, Self::ROWS), cell(NORTH - lat + dlat, Self::ROWS));
        let (c0, c1) = (cell(lon - dlon - WEST, Self::COLS), cell(lon + dlon - WEST, Self::COLS));
        let mut top = 0;
        for r in r0..=r1 {
            top = top.max(*self.0[r * Self::COLS + c0..=r * Self::COLS + c1].iter().max().unwrap());
        }
        top as f64 * 20.0
    }
}

/// "2026-12-21T18:00" from seconds since 1970, UTC.
pub fn stamp(t: i64) -> String {
    let (d, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}", doy - (153 * mp + 2) / 5 + 1, s / 3600, s % 3600 / 60)
}
