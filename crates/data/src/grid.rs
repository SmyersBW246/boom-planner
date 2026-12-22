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
    /// Stored as differences between neighbours, all low bytes and then all
    /// high bytes, which gzip shrinks to about a third.
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        if self.data.len() != FIELDS * CELLS {
            return Err("wrong number of values".into());
        }
        let (mut low, mut high) = (Vec::new(), Vec::new());
        for (f, block) in self.data.chunks(CELLS).enumerate() {
            let (base, step) = unit(f);
            let mut ints: Vec<i16> = Vec::with_capacity(CELLS);
            for (i, &v) in block.iter().enumerate() {
                let n = ((v as f64 - base) / step).round();
                if !(-32_768.0..=32_767.0).contains(&n) {
                    return Err(format!("field {f} has an impossible value {v}"));
                }
                let d = (n as i16).wrapping_sub(before(&ints, i));
                ints.push(n as i16);
                // Fold negatives in between positives: 0, -1, 1, -2, 2...
                let [a, b] = ((d << 1) ^ (d >> 15)).to_le_bytes();
                low.push(a);
                high.push(b);
            }
        }
        let head = [&MAGIC[..], &self.valid.to_le_bytes(), &self.run.to_le_bytes()].concat();
        Ok([head, low, high].concat())
    }

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        if b.len() != HEAD + 2 * FIELDS * CELLS || &b[..4] != MAGIC {
            return Err("this is not a weather file the planner can read".into());
        }
        let time = |i: usize| i64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        let mut data = Vec::with_capacity(FIELDS * CELLS);
        let (low, high) = b[HEAD..].split_at(FIELDS * CELLS);
        for f in 0..FIELDS {
            let (base, step) = unit(f);
            let mut ints: Vec<i16> = Vec::with_capacity(CELLS);
            for i in 0..CELLS {
                let u = u16::from_le_bytes([low[f * CELLS + i], high[f * CELLS + i]]);
                let d = (u >> 1) as i16 ^ -((u & 1) as i16);
                ints.push(d.wrapping_add(before(&ints, i)));
            }
            data.extend(ints.iter().map(|&n| (base + n as f64 * step) as f32));
        }
        Ok(Self { valid: time(4), run: time(12), data })
    }

    /// The air above a place, between the four grid points around it.
    pub fn profile(&self, lat: f64, lon: f64) -> Result<Profile, String> {
        let (r, c) = ((NORTH - lat) / STEP, (lon - WEST) / STEP);
        if !(0.0..=(ROWS - 1) as f64).contains(&r) || !(0.0..=(COLS - 1) as f64).contains(&c) {
            return Err("this place is outside the area covered".into());
        }
        let (i, j) = ((r as usize).min(ROWS - 2), (c as usize).min(COLS - 2));
        let (y, x) = (r - i as f64, c - j as f64);
        let k = i * COLS + j;
        let at = |f: usize| {
            let v = |o: usize| self.data[f * CELLS + k + o] as f64;
            (1.0 - y) * ((1.0 - x) * v(0) + x * v(1)) + y * ((1.0 - x) * v(COLS) + x * v(COLS + 1))
        };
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
        Profile::new(ls).map_err(|e| e.to_string())
    }
}

/// The value a stored difference is measured from: the neighbour to the west,
/// or to the north at the start of a row.
fn before(v: &[i16], i: usize) -> i16 {
    match i {
        0 => 0,
        _ if i.is_multiple_of(COLS) => v[i - COLS],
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
