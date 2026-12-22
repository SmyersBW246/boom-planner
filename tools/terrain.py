"""Makes web/data/terrain.bin: the highest ground in each tenth of a degree.

Usage: python tools/terrain.py FOLDER_WITH_GMTED_TILES
Source: USGS GMTED2010, 30 arc-second, maximum product (public domain), tiles
50N/30N/10N by 150W/120W/090W. Values are units of 20 m, rounded up.
"""
import sys
from pathlib import Path
import numpy as np
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
src = Path(sys.argv[1])
rows = [np.hstack([np.array(Image.open(src / f"{lat}N{lon}W.tif")) for lon in ("150", "120", "090")])
        for lat in ("50", "30", "10")]
z = np.vstack(rows)                      # 70 N down to 10 N, 150 W to 60 W, 120 cells per degree
z = z[17 * 120: 46 * 120, 24 * 120: 84 * 120]    # 53 N to 24 N, 126 W to 66 W
cells = z.reshape(290, 12, 600, 12).max(axis=(1, 3))
units = np.ceil(np.maximum(cells, 0) / 20)
assert units.max() < 256
Path("web/data/terrain.bin").write_bytes(units.astype(np.uint8).tobytes())


def at(lat, lon):
    return units[int((53 - lat) * 10), int((lon + 126) * 10)] * 20


for name, lat, lon in (("Mount Rainier (4392 m)", 46.853, -121.76), ("Mount Elbert (4401 m)", 39.118, -106.445),
                       ("Mount Mitchell (2037 m)", 35.765, -82.265), ("Mount Whitney (4421 m)", 36.578, -118.292),
                       ("New York (JFK)", 40.64, -73.78), ("Death Valley floor", 36.25, -116.83)):
    print(name, at(lat, lon))
