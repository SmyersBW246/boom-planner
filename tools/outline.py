"""Makes web/data/world.json: coasts, borders and cities for the page's map.

Usage: python tools/outline.py ne_50m_admin_0_countries.shp ne_10m_populated_places_simple.shp node_modules/us-atlas/states-10m.json

Natural Earth is public domain. Lines are lists of whole hundredths of a
degree: longitude, latitude, then the change to each next point.
"""
import json
import math
import sys

import shapefile

FINE = 0.02  # degrees a simplified line may stray


def simplify(line):
    """Douglas-Peucker, with longitude shrunk towards the poles."""
    k = math.cos(math.radians(sum(p[1] for p in line) / len(line)))
    keep, todo = {0, len(line) - 1}, [(0, len(line) - 1)]
    while todo:
        a, b = todo.pop()
        (x0, y0), (x1, y1) = line[a], line[b]
        dx, dy = (x1 - x0) * k, y1 - y0
        size, far, at = dx * dx + dy * dy, FINE, None
        for i in range(a + 1, b):
            px, py = (line[i][0] - x0) * k, line[i][1] - y0
            t = min(1, max(0, (px * dx + py * dy) / size)) if size else 0
            d = math.hypot(px - t * dx, py - t * dy)
            if d > far:
                far, at = d, i
        if at:
            keep.add(at)
            todo += [(a, at), (at, b)]
    return [line[i] for i in sorted(keep)]


def pack(lines):
    out = []
    for line in lines:
        pts = [(round(x * 100), round(y * 100)) for x, y in simplify(line)]
        pts = [p for i, p in enumerate(pts) if not i or p != pts[i - 1]]
        if len(pts) < 2:
            continue
        flat = [*pts[0]]
        for a, b in zip(pts, pts[1:]):
            flat += [b[0] - a[0], b[1] - a[1]]
        out.append(flat)
    return out


def countries(path):
    rings = []
    for shape in shapefile.Reader(path).shapes():
        ends = [*shape.parts, len(shape.points)]
        rings += [[(round(x, 5), round(y, 5)) for x, y in shape.points[a:b]] for a, b in zip(ends, ends[1:])]
    side = lambda a, b: (a, b) if a < b else (b, a)
    seen = {}
    for r in rings:
        for a, b in zip(r, r[1:]):
            seen[side(a, b)] = seen.get(side(a, b), 0) + 1
    # The file cuts land along the dateline and the south pole. Those cuts are not coasts.
    cut = lambda a, b: (abs(a[0]) > 179.99 and abs(b[0]) > 179.99) or (a[1] < -89.9 and b[1] < -89.9)
    lines, done = {"coast": [], "borders": []}, set()
    for r in rings:
        last = None
        for a, b in zip(r, r[1:]):
            s = side(a, b)
            kind = None if a == b or s in done or cut(a, b) else "borders" if seen[s] > 1 else "coast"
            done.add(s)
            if kind and kind == last:
                lines[kind][-1].append(b)
            elif kind:
                lines[kind].append([a, b])
            last = kind
    return {k: pack(v) for k, v in lines.items()}


def states(path):
    """Lines between two states."""
    topo = json.load(open(path))
    (sx, sy), (tx, ty) = topo["transform"]["scale"], topo["transform"]["translate"]
    uses = {}
    def walk(x, who):
        if isinstance(x, int):
            uses.setdefault(x if x >= 0 else ~x, set()).add(who)
        else:
            for y in x:
                walk(y, who)
    for g in topo["objects"]["states"]["geometries"]:
        walk(g["arcs"], g["id"])
    lines = []
    for i, who in uses.items():
        if len(who) > 1:
            x = y = 0
            line = []
            for dx, dy in topo["arcs"][i]:
                x, y = x + dx, y + dy
                line.append((x * sx + tx, y * sy + ty))
            lines.append(line)
    return pack(lines)


def cities(path):
    rows = [r.as_dict() for r in shapefile.Reader(path, encoding="utf8").records()]
    rows = sorted((r for r in rows if r["pop_max"] >= 200_000), key=lambda r: -r["pop_max"])
    return [[r["name"], round(r["latitude"], 3), round(r["longitude"], 3), round(r["pop_max"] / 1000)] for r in rows]


if __name__ == "__main__":
    world = {**countries(sys.argv[1]), "states": states(sys.argv[3]), "cities": cities(sys.argv[2])}
    with open("web/data/world.json", "w", encoding="utf8", newline="\n") as f:
        json.dump(world, f, ensure_ascii=False, separators=(",", ":"))
    print({k: (len(v), sum(map(len, v))) for k, v in world.items()})
