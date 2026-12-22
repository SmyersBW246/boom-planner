"""Makes the world files: web/data/world-terrain.bin and web/data/land.bin.

Usage: python tools/world.py GMTED_MX30_GRID_FOLDER NATURAL_EARTH_FOLDER
Needs numpy, scipy, rasterio and pyshp.

world-terrain.bin: highest ground in each tenth of a degree, 90 N down, from
180 W east, units of 40 m rounded up. Source: USGS GMTED2010, 30 arc-second,
maximum product (public domain), the global grid mx30_grd.

land.bin: distance to the nearest land at every quarter degree, both poles
included, units of 2 km rounded down, 255 for 510 km or more. Source: Natural
Earth 1:10m land and minor islands (public domain). Any square of a twentieth
of a degree that touches land counts as land, so distances come out short
rather than long.
"""
import sys
from pathlib import Path
import numpy as np
import rasterio
import shapefile
from rasterio.features import rasterize
from rasterio.transform import from_origin
from rasterio.windows import Window
from scipy.spatial import cKDTree

R = 6371.0
OUT = Path("web/data")


def sphere(lat, lon):
    la, lo = np.radians(lat), np.radians(lon)
    return np.stack([np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)], axis=-1)


def terrain(src):
    with rasterio.open(src) as f:
        print("terrain grid", f.shape, f.bounds, "no data", f.nodata)
        n = 120
        assert abs(f.res[0] * n - 1) < 1e-6
        # Rows of whole degrees; the grid may stop short of a pole.
        top, left = round(f.bounds.top), round(f.bounds.left)
        out = np.zeros((1800, 3600), dtype=np.int32)
        for d in range(180):
            row = (top - (90 - d)) * n
            if row < 0 or row + n > f.height:
                continue
            col = (-180 - left) * n
            z = f.read(1, window=Window(col, row, 360 * n, n)).astype(np.int32)
            if f.nodata is not None:
                z[z == int(f.nodata)] = 0
            out[d * 10:d * 10 + 10] = z.reshape(10, 12, 3600, 12).max(axis=(1, 3))
    units = np.ceil(np.maximum(out, 0) / 40)
    assert units.max() < 256
    units = units.astype(np.uint8)
    (OUT / "world-terrain.bin").write_bytes(units.tobytes())
    for name, lat, lon in (("Everest (8849 m)", 27.988, 86.925), ("Aconcagua (6961 m)", -32.653, -70.011),
                           ("Kilimanjaro (5895 m)", -3.076, 37.353), ("Mont Blanc (4806 m)", 45.833, 6.865),
                           ("Mount Whitney (4421 m)", 36.578, -118.292), ("South Pole (2835 m)", -89.95, 10.0),
                           ("Heathrow (25 m)", 51.47, -0.45), ("mid Atlantic", 45.0, -35.0)):
        print(name, int(units[int((90 - lat) * 10), int((lon + 180) * 10)]) * 40)
    old = np.frombuffer((OUT / "terrain.bin").read_bytes(), np.uint8).reshape(290, 600).astype(int) * 20
    new = units[370:660, 540:1140].astype(int) * 40
    print("against the country's file: world minus country from", (new - old).min(), "to", (new - old).max(), "m")


def land(folder):
    shapes = []
    for name in ("ne_10m_land", "ne_10m_minor_islands"):
        with shapefile.Reader(str(folder / name)) as f:
            shapes += [s.__geo_interface__ for s in f.shapes()]
    n = 20
    on = rasterize(((s, 1) for s in shapes), out_shape=(180 * n, 360 * n), transform=from_origin(-180, 90, 1 / n, 1 / n),
                   all_touched=True, dtype=np.uint8).astype(bool)
    print(len(shapes), "shapes; land share of the globe",
          (on * np.cos(np.radians(90 - (np.arange(180 * n) + .5) / n))[:, None]).sum() / (np.cos(np.radians(90 - (np.arange(180 * n) + .5) / n)).sum() * 360 * n))
    return on, n


def distances(on, n, name):
    """Distance from every quarter degree to the nearest marked square."""
    # Only squares on an edge can be nearest to a place outside.
    up, down = np.vstack([on[:1], on[:-1]]), np.vstack([on[1:], on[-1:]])
    edge = on & ~(up & down & np.roll(on, 1, 1) & np.roll(on, -1, 1))
    r, c = np.nonzero(edge)
    tree = cKDTree(sphere(90 - (r + .5) / n, -180 + (c + .5) / n))
    lat, lon = np.meshgrid(90 - np.arange(721) / 4, -180 + np.arange(1440) / 4, indexing="ij")
    chord, _ = tree.query(sphere(lat, lon).reshape(-1, 3), workers=-1)
    km = 2 * R * np.arcsin(np.minimum(chord / 2, 1)).reshape(721, 1440)
    # From the square's middle to its farthest corner.
    km = np.maximum(km - R * np.radians(np.hypot(.5, .5) / n), 0)
    rr = np.minimum((90 - lat) * n, 180 * n - 1).astype(int)
    km[on[rr, ((lon + 180) * n).astype(int) % (360 * n)]] = 0
    units = np.minimum(np.floor(km / 2), 255).astype(np.uint8)
    (OUT / name).write_bytes(units.tobytes())
    return units


def at(units, lat, lon):
    return int(units[round((90 - lat) * 4), round((lon + 180) * 4) % 1440]) * 2


if __name__ == "__main__":
    terrain(sys.argv[1])
    on, n = land(Path(sys.argv[2]))
    d = distances(on, n, "land.bin")
    for name, lat, lon in (("mid Atlantic", 45, -35), ("150 km south of Long Island", 39.4, -72.5), ("Bermuda", 32.25, -64.75),
                           ("London", 51.5, -0.25), ("Point Nemo", -48.75, -123.5), ("English Channel", 50, -2),
                           ("North Pole", 90, 0), ("Lake Superior", 47.75, -87.5)):
        print(name, at(d, lat, lon), "km")
