// The national map: limits as coloured bands, the route on top.
import { $, int, mach, down } from '../site/util.js';
import { project } from '../site/project.js';
import { MAP } from 'data';
import { put, line, text, closest } from './svg.js';

const W = 975, H = 610, FINE = 2; // the bands are drawn at twice the map's own size
export const BANDS = [
  [-Infinity, '#c3c9d6', 'No quiet supersonic speed'], [1, '#c9e0fb'], [1.03, '#a3c8f6'], [1.06, '#78abed'],
  [1.1, '#4a89df'], [1.15, '#2a67c2'], [1.2, '#174b9f'], [1.3, '#0a2a78'],
];
const rgb = BANDS.map(([, c]) => parseInt(c.slice(1), 16));
const land = new Path2D(MAP.outline);

// Latitude and longitude of every pixel, found once by undoing the projection.
const R = Math.PI / 180, s0 = Math.sin(29.5 * R), n = (s0 + Math.sin(45.5 * R)) / 2, c = 1 + s0 * (2 * n - s0);
const [x0, y0] = project(38.7, -96.6), apex = Math.sqrt(c - 2 * n * Math.sin(38.7 * R)) / n;
export function unproject(x, y) {
  // Undo the shift and scale, then the cone. The centre sits 0.6 degrees west of the axis.
  const cx = apex * Math.sin(-0.6 * R * n), cy = apex * Math.cos(-0.6 * R * n);
  const u = cx + (x - x0) / 1300, v = cy + (y - y0) / 1300;
  const r2 = u * u + v * v;
  return [Math.asin((c - r2 * n * n) / (2 * n)) / R, Math.atan2(u, v) / n / R - 96];
}

let where = null; // grid position of every pixel over land, or -1
function pixels(g, f) {
  if (where) return where;
  const w = W * FINE, h = H * FINE;
  where = new Float32Array(w * h * 2).fill(-1);
  g.save();
  g.setTransform(FINE, 0, 0, FINE, 0, 0);
  g.clearRect(0, 0, W, H);
  g.fill(land);
  g.restore();
  const inside = g.getImageData(0, 0, w, h).data;
  for (let y = 0, i = 0; y < h; y++) for (let x = 0; x < w; x++, i++) {
    if (!inside[i * 4 + 3]) continue;
    const [lat, lon] = unproject((x + 0.5) / FINE, (y + 0.5) / FINE);
    where[2 * i] = (f.north - lat) / f.step;
    where[2 * i + 1] = (lon - f.west) / f.step;
  }
  return where;
}

function sample(f, r, q) {
  const i = Math.floor(r), j = Math.floor(q);
  if (i < 0 || j < 0 || i >= f.rows - 1 || j >= f.cols - 1) return null;
  const a = r - i, b = q - j, k = i * f.cols + j;
  // A place without any supersonic answer counts as just below Mach 1.
  const v = m => f.mach[m] ?? 0.99;
  return (v(k) * (1 - b) + v(k + 1) * b) * (1 - a) + (v(k + f.cols) * (1 - b) + v(k + f.cols + 1) * b) * a;
}
const band = m => { let i = 0; while (i < BANDS.length - 1 && m >= BANDS[i + 1][0]) i++; return i; };

let field = null;
export function drawField(f) {
  field = f;
  const cv = $('field');
  if (cv.width !== W * FINE) { cv.width = W * FINE; cv.height = H * FINE; }
  const g = cv.getContext('2d', { willReadFrequently: true });
  const at = pixels(g, f), img = g.createImageData(cv.width, cv.height), d = img.data;
  for (let i = 0; i < at.length / 2; i++) {
    if (at[2 * i] < 0) continue;
    const m = sample(f, at[2 * i], at[2 * i + 1]);
    if (m == null) continue;
    const v = rgb[band(m)];
    d[4 * i] = v >> 16; d[4 * i + 1] = v >> 8 & 255; d[4 * i + 2] = v & 255; d[4 * i + 3] = 255;
  }
  g.putImageData(img, 0, 0);
}

/** Gives a test for whether a place is on land in the contiguous states. */
export function landTest() {
  const g = document.createElement('canvas').getContext('2d');
  return (lat, lon) => { const [x, y] = project(lat, lon); return g.isPointInPath(land, x, y); };
}
const onLand = landTest();

export function drawLegend(title) {
  const cell = ([from, c, name], i) => `<li><svg viewBox="0 0 28 12" width="28" height="12" aria-hidden="true"><rect width="28" height="12" fill="${c}"/></svg>${name || (i === BANDS.length - 1 ? `${from.toFixed(2)} or more` : `${from.toFixed(2)}–${BANDS[i + 1][0].toFixed(2)}`)}</li>`;
  $('legend').innerHTML = `<p>${title}</p><ul>${BANDS.map(cell).join('')}</ul>`;
}

export function drawRoute(route, at, stops, pick) {
  const xy = route.points.map(p => project(p.lat, p.lon));
  const wide = $('map').clientWidth || W, k = Math.max(1, W / wide * 0.95); // keeps marks readable on small screens
  let b = `<path class="borders" d="${MAP.borders}"/><path d="${line(xy)}" stroke="#fff" stroke-width="${7 * k}" fill="none" stroke-linejoin="round" stroke-linecap="round"/><path d="${line(xy)}" stroke="#0d1b3e" stroke-width="${3 * k}" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`;
  for (const s of stops) {
    const [x, y] = project(s.lat, s.lon), side = x > W * 0.86 ? 'end' : x < W * 0.14 ? 'start' : 'middle';
    b += `<circle cx="${x}" cy="${y}" r="${5 * k}" fill="#fff" stroke="#0d1b3e" stroke-width="${2.5 * k}"/>`;
    b += text(x, y + (y < 60 ? 24 * k : -14 * k), s.city, `class="halo strong" text-anchor="${side}" data-size="1"`);
  }
  const p = xy[at], q = at ? xy[at - 1] : xy[1];
  const turn = Math.atan2(p[1] - q[1], p[0] - q[0]) * 180 / Math.PI + (at ? 0 : 180);
  b += `<g transform="translate(${p}) rotate(${turn}) scale(${k})"><circle r="15" fill="#d63f17" stroke="#fff" stroke-width="2.5"/><path d="M10 0-6 7-3 0-6-7Z" fill="#fff"/></g>`;
  const svg = put('route-layer', W, H, b, `Map of the route from ${stops[0].city} to ${stops.at(-1).city}`, (x, y) => {
    const i = closest(xy.map((_, j) => j), j => Math.hypot(xy[j][0] - x, xy[j][1] - y));
    if (Math.hypot(xy[i][0] - x, xy[i][1] - y) < 14 * k) {
      const m = route.points[i].limit.buffered;
      return { say: `${int(route.points[i].km / 1.852)} nautical miles in\n${m > 1 ? 'Limit ' + mach(m) : 'No quiet supersonic speed'}\nSelect to see why`, mark: `<circle cx="${xy[i][0]}" cy="${xy[i][1]}" r="${8 * k}" fill="#fff" stroke="#0d1b3e" stroke-width="${2.5 * k}"/>` };
    }
    if (!field) return null;
    const [lat, lon] = unproject(x, y);
    const m = sample(field, (field.north - lat) / field.step, (lon - field.west) / field.step);
    if (m == null || !onLand(lat, lon)) return null;
    return { say: `${lat.toFixed(1)}° N, ${(-lon).toFixed(1)}° W\n${m >= 1 ? `Limit about Mach ${down(m)}` : 'No quiet supersonic speed'}`, mark: '' };
  });
  svg.querySelectorAll('[data-size]').forEach(n => { n.style.fontSize = `${14 * k}px`; });
  svg.onclick = e => {
    const r = svg.getBoundingClientRect();
    const x = (e.clientX - r.left) * W / r.width, y = (e.clientY - r.top) * H / r.height;
    const i = closest(xy.map((_, j) => j), j => Math.hypot(xy[j][0] - x, xy[j][1] - y));
    if (Math.hypot(xy[i][0] - x, xy[i][1] - y) < 40 * k) pick(i);
  };
}
