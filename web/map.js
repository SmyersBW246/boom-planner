// The map: speed limits as coloured bands, open sea, coasts, and the route on top.
import { $, int, mach, down } from './util.js';
import { WORLD } from 'data';
import { put, line, text, closest } from './svg.js';
import { fit, reach } from './view.js';

const W = 975, H = 610, FINE = 2; // the colours are drawn at twice the map's own size
export const BANDS = [
  [-Infinity, '#c3c9d6', 'Stay below Mach 1'], [1, '#c9e0fb'], [1.03, '#a3c8f6'], [1.06, '#78abed'],
  [1.1, '#4a89df'], [1.15, '#2a67c2'], [1.2, '#174b9f'], [1.3, '#0a2a78'],
];
export const OPEN = '#bfe7d3';
const MARGIN = 30, FAR = 430; // km: water kept between a boom and land, and where nothing needs checking, as in the physics
const hex = c => parseInt(c.slice(1), 16);
const rgb = BANDS.map(([, c]) => hex(c)), openRgb = hex(OPEN), WAIT = hex('#e4e9f2');

// Lines are lists of longitude and latitude in hundredths of a degree, each a step from the last.
const unpack = list => list.map(l => {
  const p = [];
  for (let i = 0, x = 0, y = 0; i < l.length; i += 2) p.push([(y += l[i + 1]) / 100, (x += l[i]) / 100]);
  return p;
});
const coast = unpack(WORLD.coast), borders = unpack(WORLD.borders), states = unpack(WORLD.states);

/** Distance files: a quarter degree apart from 90 N and 180 W, in steps of 2 km. */
export function away(bytes, lat, lon) {
  const y = Math.max(0, Math.min(720, (90 - lat) * 4)), x = ((lon + 180) % 360 + 360) % 360 * 4;
  const r = Math.min(719, Math.floor(y)), c = Math.floor(x) % 1440, fy = y - r, fx = x - Math.floor(x);
  const a = r * 1440, d = (c + 1) % 1440;
  return 2 * ((bytes[a + c] * (1 - fx) + bytes[a + d] * fx) * (1 - fy) + (bytes[a + 1440 + c] * (1 - fx) + bytes[a + 1440 + d] * fx) * fy);
}

let far = {}, view = null, kind = 'sea', field = null;
let where = null; // latitude, longitude and distance of every pixel, or NaN off the globe
export const start = files => { far = files; };
const clear = (lat, lon) => away(kind === 'empty' ? far.people : far.land, lat, lon);

/** Whether the first boom at full speed stays clear of land here. The grid is coarse, so this is approximate near a coast. */
function full(lat, lon, land) {
  if (land < MARGIN) return false;
  if (land >= FAR) return true;
  return !!field?.room && (blend(field, field.room, lat, lon) ?? 0) >= MARGIN;
}

/** Moves the map to a route. Colours come later, from drawField. */
export function look(points, open) {
  const next = fit(points.map(p => [p.lat, p.lon]), W, H);
  if (view && kind === open && String([next.centre, next.scale, next.shift]) === String([view.centre, view.scale, view.shift])) return;
  view = next;
  kind = open;
  field = null;
  where = null;
  paint();
}
/** The part of the globe in view, for asking only about that: middle and radius in km. */
export const near = () => {
  const mid = view.unproject(W / 2, H / 2) ?? view.centre, w = fitted(mid);
  return [...mid.map(v => +v.toFixed(3)), Math.ceil(w + 250)];
};
const fitted = mid => {
  let most = 0;
  const hav = (a, b) => { const r = Math.PI / 180, h = Math.sin((b[0] - a[0]) * r / 2) ** 2 + Math.cos(a[0] * r) * Math.cos(b[0] * r) * Math.sin((b[1] - a[1]) * r / 2) ** 2; return 12742 * Math.asin(Math.sqrt(h)); };
  for (const [x, y] of [[0, 0], [W, 0], [0, H], [W, H], [W / 2, 0], [W / 2, H], [0, H / 2], [W, H / 2]]) {
    const p = view.unproject(x, y);
    most = Math.max(most, p ? hav(mid, p) : 20040);
  }
  return Math.min(20040, most);
};

function pixels() {
  if (where) return where;
  const w = W * FINE, h = H * FINE;
  where = new Float32Array(w * h * 3).fill(NaN);
  for (let y = 0, i = 0; y < h; y++) for (let x = 0; x < w; x++, i += 3) {
    const p = view.unproject((x + 0.5) / FINE, (y + 0.5) / FINE);
    if (!p) continue;
    where[i] = p[0]; where[i + 1] = p[1]; where[i + 2] = clear(p[0], p[1]);
  }
  return where;
}

/** The limit at a place, from the four grid points around it that are not open sea. Null when all are. */
// A place without any supersonic answer counts as just below Mach 1.
export const sample = (f, lat, lon) => blend(f, f.mach, lat, lon, 0.99, -1);
/** A value at a place from the four grid points around it. `none` stands in for a missing one, and `skip` is left out. */
function blend(f, list, lat, lon, none = 0, skip = null) {
  const r = (f.north - lat) / f.step, i = Math.max(0, Math.min(f.rows - 2, Math.floor(r)));
  const round = Math.round(360 / f.step), whole = f.cols >= round;
  let q = (lon - f.west) / f.step;
  if (whole) q = (q % round + round) % round;
  const j = Math.floor(q);
  if (r < 0 || r > f.rows - 1 || (!whole && (j < 0 || j >= f.cols - 1))) return null;
  const a = r - i, b = q - j, next = whole ? (j + 1) % round : j + 1;
  let sum = 0, weight = 0;
  for (const [m, w] of [[i * f.cols + j, (1 - a) * (1 - b)], [i * f.cols + next, (1 - a) * b], [(i + 1) * f.cols + j, a * (1 - b)], [(i + 1) * f.cols + next, a * b]]) {
    if (skip !== null && list[m] === skip) continue;
    sum += w * (list[m] ?? none);
    weight += w;
  }
  return weight > 1e-6 ? sum / weight : null;
}
const band = m => { let i = 0; while (i < BANDS.length - 1 && m >= BANDS[i + 1][0]) i++; return i; };

function paint() {
  const cv = $('field');
  if (cv.width !== W * FINE) { cv.width = W * FINE; cv.height = H * FINE; }
  const g = cv.getContext('2d', { willReadFrequently: true });
  const at = pixels(), img = g.createImageData(cv.width, cv.height), out = new Uint32Array(img.data.buffer);
  const bgr = v => (255 << 24 | (v & 255) << 16 | (v >> 8 & 255) << 8 | v >> 16) >>> 0;
  const colours = rgb.map(bgr), open = bgr(openRgb), wait = bgr(WAIT);
  for (let i = 0, k = 0; i < out.length; i++, k += 3) {
    if (at[k] !== at[k]) continue;
    if (full(at[k], at[k + 1], at[k + 2])) { out[i] = open; continue; }
    if (!field) { out[i] = wait; continue; }
    const m = sample(field, at[k], at[k + 1]);
    out[i] = m == null ? open : colours[band(m)];
  }
  g.putImageData(img, 0, 0);
  g.save();
  g.setTransform(FINE, 0, 0, FINE, 0, 0);
  g.lineJoin = 'round';
  stroke(g, states, 'rgb(13 27 62 / .16)', 0.6);
  stroke(g, borders, 'rgb(13 27 62 / .34)', 0.8);
  stroke(g, coast, '#33456f', 1);
  g.restore();
}
function stroke(g, lines, colour, width) {
  g.beginPath();
  for (const l of lines) {
    let last = null;
    for (const [lat, lon] of l) {
      const p = view.project(lat, lon);
      // Far round the back of the globe a short line can jump across the map.
      const ok = reach(view, ...p) < 17000 && (!last || Math.hypot(p[0] - last[0], p[1] - last[1]) < W / 4);
      if (last && ok) g.lineTo(...p); else g.moveTo(...p);
      last = p;
    }
  }
  g.strokeStyle = colour;
  g.lineWidth = width;
  g.stroke();
}
export function drawField(f) { field = f; paint(); }

const key = (c, words) => `<li><svg viewBox="0 0 28 12" width="28" height="12" aria-hidden="true"><rect width="28" height="12" fill="${c}"/></svg>${words}</li>`;
export function drawLegend(title) {
  const cell = ([from, c, name], i) => key(c, name || (i === BANDS.length - 1 ? `${from.toFixed(2)} or more` : `${from.toFixed(2)}–${BANDS[i + 1][0].toFixed(2)}`));
  $('legend').innerHTML = `<p>${title}</p><ul>${BANDS.map(cell).join('')}${key(OPEN, kind === 'empty' ? 'Full speed, booms land far from people' : 'Full speed, booms land on open sea')}</ul>`;
}
const degrees = (v, a, b) => `${Math.abs(v).toFixed(1)}° ${v < 0 ? b : a}`;
export const position = (lat, lon) => `${degrees(lat, 'N', 'S')}, ${degrees(lon, 'E', 'W')}`;

/** `shortest` is the undisturbed path, drawn dashed when the route bends away from it. */
/** `returns` are places where a secondary boom lands. */
export function drawRoute(route, at, stops, shortest, returns, pick) {
  const { project, unproject } = view;
  const xy = route.points.map(p => project(p.lat, p.lon));
  const wide = $('map').clientWidth || W, k = Math.max(1, W / wide * 0.95); // keeps marks readable on small screens
  const dashed = shortest ? `<path d="${line(shortest.map(p => project(p[0], p[1])))}" stroke="#0d1b3e" stroke-width="${2 * k}" stroke-dasharray="${6 * k} ${5 * k}" fill="none"/>` : '';
  let b = `${dashed}<path d="${line(xy)}" stroke="#fff" stroke-width="${7 * k}" fill="none" stroke-linejoin="round" stroke-linecap="round"/><path d="${line(xy)}" stroke="#0d1b3e" stroke-width="${3 * k}" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`;
  b += (returns ?? []).map(([lat, lon]) => project(lat, lon)).filter(([x, y]) => x > 0 && x < W && y > 0 && y < H)
    .map(([x, y]) => `<circle class="return" cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${3.2 * k}" fill="#d63f17" stroke="#fff" stroke-width="${k}"/>`).join('');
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
      const r = route.points[i], m = r.planned;
      return { say: `${int(r.km / 1.852)} nautical miles in\n${r.open ? `Full speed, up to ${mach(m)}` : m > 1 ? 'Planned limit ' + mach(m) : 'Stay below Mach 1'}\nSelect to see why`, mark: `<circle cx="${xy[i][0]}" cy="${xy[i][1]}" r="${8 * k}" fill="#fff" stroke="#0d1b3e" stroke-width="${2.5 * k}"/>` };
    }
    const place = unproject(x, y);
    if (!place) return null;
    const land = away(far.land, ...place), off = land < 2 ? 'Land' : `Sea, ${land > 505 ? 'more than 270' : int(land / 1.852)} nautical miles from land`;
    const fast = full(...place, clear(...place)), m = field && !fast ? sample(field, ...place) : null;
    const words = fast ? `Full speed. ${kind === 'empty' ? 'Booms land far from people' : 'Booms land on open sea'}` : !field ? '' : m == null ? 'Close to where full speed starts' : m >= 1 ? `Planned limit about Mach ${down(m)}` : 'Stay below Mach 1';
    return { say: `${position(...place)}\n${off}${words && '\n' + words}`, mark: '' };
  });
  svg.querySelectorAll('[data-size]').forEach(n => { n.style.fontSize = `${14 * k}px`; });
  svg.onclick = e => {
    const r = svg.getBoundingClientRect();
    const x = (e.clientX - r.left) * W / r.width, y = (e.clientY - r.top) * H / r.height;
    const i = closest(xy.map((_, j) => j), j => Math.hypot(xy[j][0] - x, xy[j][1] - y));
    if (Math.hypot(xy[i][0] - x, xy[i][1] - y) < 40 * k) pick(i);
  };
}
