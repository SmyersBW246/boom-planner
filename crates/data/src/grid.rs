//! Weather, terrain and distance from land, for the lower 48 United States in
//! fine detail and for the whole world more coarsely, in the small files the website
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

/// The places a weather file has values for: rows from north to south, columns
/// from west to east.
#[derive(Debug, PartialEq)]
pub struct Grid {
    magic: &'static [u8; 4],
    pub north: f64,
    pub west: f64,
    pub step: f64,
    pub rows: usize,
    pub cols: usize,
}

/// The lower 48 states.
pub static US: Grid = Grid { magic: b"BPG1", north: NORTH, west: WEST, step: STEP, rows: ROWS, cols: COLS };
/// The whole world, pole to pole. The first column follows the last.
pub static WORLD: Grid = Grid { magic: b"BPG2", north: 90.0, west: -180.0, step: 1.0, rows: 181, cols: 360 };
pub static US_HIGH: Grid = Grid { magic: HIGH_MAGIC, north: HIGH_NORTH, west: WEST, step: HIGH_STEP, rows: HIGH_ROWS, cols: HIGH_COLS };
pub static WORLD_HIGH: Grid = Grid { magic: b"BPU2", north: 90.0, west: -180.0, step: 2.0, rows: 91, cols: 180 };

impl Grid {
    pub fn cells(&self) -> usize { self.rows * self.cols }
    /// Whether the columns go all the way round.
    pub fn wraps(&self) -> bool { self.cols as f64 * self.step >= 360.0 }
    /// Row and column of a place, with fractions, if the grid reaches it.
    pub fn spot(&self, lat: f64, lon: f64) -> Option<(f64, f64)> {
        let r = (self.north - lat) / self.step;
        let east = if self.wraps() { (lon - self.west).rem_euclid(360.0) } else { lon - self.west };
        let c = east / self.step;
        let last = if self.wraps() { self.cols } else { self.cols - 1 };
        ((0.0..=(self.rows - 1) as f64).contains(&r) && (0.0..=last as f64).contains(&c)).then_some((r, c))
    }
    /// The place at a row and column.
    pub fn place(&self, r: usize, c: usize) -> (f64, f64) {
        (self.north - self.step * r as f64, self.west + self.step * c as f64)
    }
    /// Which cell a place is, if it is exactly on one.
    pub fn cell(&self, lat: f64, lon: f64) -> Option<usize> {
        let (r, c) = self.spot(lat, lon)?;
        let on = |x: f64| (x - x.round()).abs() < 1e-3;
        (on(r) && on(c)).then(|| r.round() as usize * self.cols + c.round() as usize % self.cols)
    }
    /// The nearest place inside the grid.
    fn within(&self, lat: f64, lon: f64) -> (f64, f64) {
        let lat = lat.clamp(self.north - self.step * (self.rows - 1) as f64, self.north);
        (lat, if self.wraps() { lon } else { lon.clamp(self.west, self.west + self.step * (self.cols - 1) as f64) })
    }
    /// Between the four points around row `r` and column `c`.
    fn blend(&self, v: &[f32], r: f64, c: f64) -> f64 {
        let i = (r as usize).min(self.rows - 2);
        let j = (c as usize).min(if self.wraps() { self.cols - 1 } else { self.cols - 2 });
        let (y, x) = (r - i as f64, c - j as f64);
        let v = |a: usize, b: usize| v[(i + a) * self.cols + (j + b) % self.cols] as f64;
        (1.0 - y) * ((1.0 - x) * v(0, 0) + x * v(0, 1)) + y * ((1.0 - x) * v(1, 0) + x * v(1, 1))
    }
}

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
    pub grid: &'static Grid,
    /// FIELDS blocks of one value for each cell of the grid.
    pub data: Vec<f32>,
}

impl Hour {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let head = [&self.grid.magic[..], &self.valid.to_le_bytes(), &self.run.to_le_bytes()].concat();
        Ok([head, pack(&self.data, FIELDS, self.grid.cells(), self.grid.cols, unit)?].concat())
    }

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        let grid = [&US, &WORLD].into_iter().find(|g| b.len() == HEAD + 2 * FIELDS * g.cells() && &b[..4] == g.magic)
            .ok_or("this is not a weather file the planner can read")?;
        Ok(Self { valid: time(b, 4), run: time(b, 12), grid, data: unpack(&b[HEAD..], FIELDS, grid.cells(), grid.cols, unit) })
    }

    /// The air above a place, between the four grid points around it.
    pub fn profile(&self, lat: f64, lon: f64) -> Result<Profile, String> {
        Frames::one(self).profile(lat, lon)
    }

    /// The air above a place up to about 65 km.
    pub fn tall(&self, upper: &Upper, lat: f64, lon: f64) -> Result<Profile, String> {
        Frames::one(self).tall(upper, lat, lon)
    }
}

/// The weather at one moment: a stored hour, or a straight-line blend of the
/// ones before and after when the forecast is stored less often than hourly.
#[derive(Clone, Copy)]
pub struct Frames<'a> {
    before: &'a Hour,
    after: &'a Hour,
    /// How far from the one before to the one after, 0 to 1.
    share: f64,
}

impl<'a> Frames<'a> {
    pub fn one(h: &'a Hour) -> Self {
        Self { before: h, after: h, share: 0.0 }
    }

    /// `share` of the way from one stored hour to a later one on the same grid.
    pub fn between(before: &'a Hour, after: &'a Hour, share: f64) -> Self {
        debug_assert!(before.grid == after.grid && (0.0..=1.0).contains(&share));
        Self { before, after, share }
    }

    pub fn grid(&self) -> &'static Grid {
        self.before.grid
    }

    /// Seconds since 1970, UTC.
    pub fn valid(&self) -> i64 {
        self.before.valid + ((self.after.valid - self.before.valid) as f64 * self.share).round() as i64
    }

    pub fn profile(&self, lat: f64, lon: f64) -> Result<Profile, String> {
        Profile::new(self.levels(lat, lon)?).map_err(|e| e.to_string())
    }

    fn levels(&self, lat: f64, lon: f64) -> Result<Vec<Level>, String> {
        let g = self.grid();
        let (r, c) = g.spot(lat, lon).ok_or("this place is outside the area covered")?;
        let n = g.cells();
        let at = |f: usize| {
            let one = |h: &Hour| g.blend(&h.data[f * n..(f + 1) * n], r, c);
            let a = one(self.before);
            if self.share == 0.0 { a } else { a + self.share * (one(self.after) - a) }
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
        Ok(ls)
    }

    /// The air above a place up to about 65 km. Places outside the area get
    /// the air at its nearest edge.
    pub fn tall(&self, upper: &Upper, lat: f64, lon: f64) -> Result<Profile, String> {
        let (lat, lon) = self.grid().within(lat, lon);
        let mut ls = self.levels(lat, lon)?;
        ls.extend(upper.levels(self.valid(), lat, lon)?);
        Profile::new(ls).map_err(|e| e.to_string())
    }
}

/// The air from 20 to about 65 km, which only secondary booms need. One small
/// file holds the whole forecast, on a coarser grid and every six hours.
pub struct Upper {
    /// Seconds since 1970, UTC, of the first frame, and between frames.
    pub first: i64,
    pub every: i64,
    pub grid: &'static Grid,
    /// Frames of HIGH_FIELDS blocks of one value for each cell of the grid.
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
        let mut out = [&self.grid.magic[..], &self.first.to_le_bytes(), &self.every.to_le_bytes()].concat();
        for frame in self.data.chunks(HIGH_FIELDS * self.grid.cells()) {
            out.extend(pack(frame, HIGH_FIELDS, self.grid.cells(), self.grid.cols, high_unit)?);
        }
        Ok(out)
    }

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        let bad = "this is not an upper-air file the planner can read";
        let grid = [&US_HIGH, &WORLD_HIGH].into_iter().find(|g| b.starts_with(g.magic)).ok_or(bad)?;
        let size = 2 * HIGH_FIELDS * grid.cells();
        if b.len() < HEAD + size || !(b.len() - HEAD).is_multiple_of(size) || time(b, 12) <= 0 {
            return Err(bad.into());
        }
        let data = b[HEAD..].chunks(size).flat_map(|f| unpack(f, HIGH_FIELDS, grid.cells(), grid.cols, high_unit)).collect();
        Ok(Self { first: time(b, 4), every: time(b, 12), grid, data })
    }

    /// Straight-line between the frames before and after, and the last frame after that.
    fn levels(&self, valid: i64, lat: f64, lon: f64) -> Result<Vec<Level>, String> {
        let cells = self.grid.cells();
        let size = HIGH_FIELDS * cells;
        let last = self.data.len() / size - 1;
        let g = ((valid - self.first) as f64 / self.every as f64).clamp(0.0, last as f64);
        let k = (g as usize).min(last.saturating_sub(1));
        let f = g - k as f64;
        let (r, c) = self.grid.spot(lat, lon).ok_or("this place is outside the area covered")?;
        let at = |field: usize| {
            let one = |k: usize| {
                let start = k.min(last) * size + field * cells;
                self.grid.blend(&self.data[start..start + cells], r, c)
            };
            (1.0 - f) * one(k) + f * one(k + 1)
        };
        Ok(HIGH.iter().enumerate()
            .map(|(n, hpa)| Level { z: at(4 * n), p: hpa * 100.0, t: at(4 * n + 1), east: at(4 * n + 2), north: at(4 * n + 3) })
            .collect())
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
/// rounded up. The country's file counts in units of 20 m, and the world's in
/// units of 40 m to make room for the Himalaya.
pub struct Terrain { cells: Vec<u8>, north: f64, west: f64, rows: usize, cols: usize, unit: f64 }

impl Terrain {
    const N: f64 = 10.0; // cells per degree
    pub const ROWS: usize = 290;
    pub const COLS: usize = 600;
    pub const WORLD_ROWS: usize = 1800;
    pub const WORLD_COLS: usize = 3600;

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        let (north, west, rows, cols, unit) = match b.len() {
            n if n == Self::ROWS * Self::COLS => (NORTH, WEST, Self::ROWS, Self::COLS, 20.0),
            n if n == Self::WORLD_ROWS * Self::WORLD_COLS => (90.0, -180.0, Self::WORLD_ROWS, Self::WORLD_COLS, 40.0),
            _ => return Err("this is not the terrain file".into()),
        };
        Ok(Self { cells: b.to_vec(), north, west, rows, cols, unit })
    }

    /// Highest ground in every cell touched by a box around a place, m.
    pub fn highest(&self, lat: f64, lon: f64, dlat: f64, dlon: f64) -> f64 {
        let row = |v: f64| ((v * Self::N).floor().max(0.0) as usize).min(self.rows - 1);
        let (r0, r1) = (row(self.north - lat - dlat), row(self.north - lat + dlat));
        let world = self.cols as f64 >= 360.0 * Self::N;
        let col = |v: f64| ((v - self.west) * Self::N).floor() as i64;
        let (c0, c1) = (col(lon - dlon), col(lon + dlon));
        let n = self.cols as i64;
        // Round the world the columns carry on from the start; elsewhere they stop at the edge.
        let (c0, c1) = if !world { (c0.clamp(0, n - 1), c1.clamp(0, n - 1)) } else { (c0, c1.min(c0 + n - 1)) };
        let mut top = 0;
        for r in r0..=r1 {
            for c in c0..=c1 { top = top.max(self.cells[r * self.cols + c.rem_euclid(n) as usize]); }
        }
        top as f64 * self.unit
    }
}

/// How far every place on Earth is from the nearest land, or from the nearest
/// land where people live, in quarter-degree steps. The file counts in units
/// of 2 km, rounded down, and stops at 510 km.
pub struct Away(Vec<u8>);

impl Away {
    const N: f64 = 4.0; // points per degree
    pub const ROWS: usize = 721;
    pub const COLS: usize = 1440;

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        if b.len() != Self::ROWS * Self::COLS { return Err("this is not a distance file".into()); }
        Ok(Self(b.to_vec()))
    }

    /// Distance from a place, m. 0 on the land itself.
    pub fn from(&self, lat: f64, lon: f64) -> f64 {
        let (y, x) = (((90.0 - lat) * Self::N).clamp(0.0, 720.0), (lon + 180.0).rem_euclid(360.0) * Self::N);
        let (r, c) = ((y as usize).min(Self::ROWS - 2), x as usize % Self::COLS);
        let (fy, fx) = (y - r as f64, x - x.floor());
        let at = |r: usize, c: usize| self.0[r * Self::COLS + c % Self::COLS] as f64;
        2_000.0 * ((at(r, c) * (1.0 - fx) + at(r, c + 1) * fx) * (1.0 - fy) + (at(r + 1, c) * (1.0 - fx) + at(r + 1, c + 1) * fx) * fy)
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
