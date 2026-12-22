"""Makes the world files: world-terrain.bin, land.bin and people.bin in web/data.

Usage: python tools/world.py GMTED_MX30_GRID_FOLDER NATURAL_EARTH_FOLDER
       python tools/world.py people WORLDPOP_2020_1KM.tif
Needs numpy, scipy, rasterio and pyshp.

world-terrain.bin: highest ground in each tenth of a degree, 90 N down, from
180 W east, units of 40 m rounded up. Source: USGS GMTED2010, 30 arc-second,
maximum product (public domain), the global grid mx30_grd.

land.bin: distance to the nearest land at every quarter degree, both poles
included, units of 2 km rounded down, 255 for 510 km or more. Source: Natural
Earth 1:10m land and minor islands (public domain). Any square of a twentieth
of a degree that touches land counts as land, so distances come out short
rather than long.

people.bin: the same for the nearest tenth-degree square where at least
SETTLED people live per square kilometre on average. Source: WorldPop 2020
population counts, 1 km (CC BY 4.0). A village too small to reach that average
over its square (about 1,200 people at the equator) is missed.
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
SETTLED = 10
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


def people(path):
    """Tenth-degree squares with SETTLED people or more per square kilometre on average."""
    n = 10
    on = np.zeros((180 * n, 360 * n), bool)
    with rasterio.open(path) as f:
        cell = f.transform.a
        assert abs(cell * 120 - 1) < 1e-6 and abs(f.transform.e + cell) < 1e-12, f.transform
        top, left = round((90 - f.transform.f) * 120), round((f.transform.c + 180) * 120)
        print("people file:", f.width, "x", f.height, "starts", top, left, "cells in from 90 N 180 W; empty value", f.nodata)
        total = 0
        for r in range(180 * n):
            # Rows of the file under this row of squares, with nobody where the file has nothing.
            a, b = r * 12 - top, r * 12 - top + 12
            lo, hi = max(a, 0), min(b, f.height)
            if lo >= hi:
                continue
            rows = f.read(1, window=((lo, hi), (0, f.width))).astype(float)
            rows[~(rows > 0)] = 0
            total += rows.sum()
            line = np.zeros(360 * 120)
            use = min(f.width, 360 * 120 - left) if left >= 0 else 0
            line[left:left + use] = rows.sum(0)[:use]
            area = (R * np.radians(1 / n)) ** 2 * np.cos(np.radians(90 - (r + .5) / n))
            on[r] = line.reshape(360 * n, 12).sum(1) >= SETTLED * area
    print("people counted:", round(total / 1e6), "million; squares marked", on.sum())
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
    if sys.argv[1] == "people":
        on, n = people(sys.argv[2])
        d = distances(on, n, "people.bin")
        w = np.cos(np.radians(90 - np.arange(721) / 4))[:, None]
        dry = np.frombuffer((OUT / "land.bin").read_bytes(), np.uint8).reshape(721, 1440) == 0
        dry = dry.copy()
        dry[600:] = False  # leave out Antarctica
        print("land outside Antarctica 200 km or more from where people live:", round(float((w * dry * (d >= 100)).sum() / (w * dry).sum()) * 100, 1), "%")
        for name, lat, lon in (("Sahara", 23, 10), ("Alice Springs", -23.75, 133.75), ("Great Victoria Desert", -29, 128), ("Kansas", 38.5, -99),
                               ("Nevada", 39, -117), ("Nunavut", 65, -100), ("Siberia", 66, 105), ("Amazon", -5, -66), ("Antarctica", -80, 90),
                               ("Mongolia", 44, 105), ("mid Atlantic", 45, -35)):
            print(name, at(d, lat, lon), "km")
        sys.exit()
    terrain(sys.argv[1])
    on, n = land(Path(sys.argv[2]))
    d = distances(on, n, "land.bin")
    for name, lat, lon in (("mid Atlantic", 45, -35), ("150 km south of Long Island", 39.4, -72.5), ("Bermuda", 32.25, -64.75),
                           ("London", 51.5, -0.25), ("Point Nemo", -48.75, -123.5), ("English Channel", 50, -2),
                           ("North Pole", 90, 0), ("Lake Superior", 47.75, -87.5)):
        print(name, at(d, lat, lon), "km")
