// Charts, drawn as SVG at the size of the box they sit in.
import { $, down, mach, int, feet, compass, pct, span, FT } from './util.js';
import { project } from './project.js';
import { MAP, YEAR, FAINT, FORECAST } from 'data';

const tip = document.body.appendChild(Object.assign(document.createElement('div'), { id: 'tip', hidden: true }));
function say(e, text) {
  tip.hidden = !text;
  if (!text) return;
  tip.innerText = text;
  const r = tip.getBoundingClientRect();
  tip.style.left = Math.max(8, Math.min(innerWidth - r.width - 8, e.clientX + 14)) + 'px';
  tip.style.top = Math.max(8, e.clientY - r.height - 12) + 'px';
}
const line = pts => pts.map((p, i) => `${i ? 'L' : 'M'}${p[0].toFixed(1)} ${p[1].toFixed(1)}`).join('');
const scale = (a, b, c, d) => v => c + (v - a) * (d - c) / (b - a);
const ticks = (a, b, step) => {
  const t = [];
  for (let v = Math.ceil(a / step - 1e-9) * step; v <= b + 1e-9; v += step) t.push(v);
  return t;
};
const text = (x, y, s, more = '') => `<text x="${x.toFixed(1)}" y="${y.toFixed(1)}" ${more}>${s}</text>`;
const rule = (x1, y1, x2, y2, cls = 'grid') => `<line class="${cls}" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"/>`;

/** Puts an SVG in a box and shows a tooltip and marker for the nearest thing under the pointer. */
function put(id, W, H, body, label, near) {
  const box = $(id);
  box.innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${label}">${body}<g class="mark"></g></svg>`;
  const svg = box.firstChild, mark = svg.querySelector('.mark');
  if (near) {
    svg.onpointermove = e => {
      const r = svg.getBoundingClientRect();
      const n = near((e.clientX - r.left) * W / r.width, (e.clientY - r.top) * H / r.height);
      mark.innerHTML = n ? n.mark : '';
      say(e, n && n.say);
    };
    svg.onpointerleave = () => { mark.innerHTML = ''; say(null, ''); };
  }
  return svg;
}
const closest = (list, f) => {
  let best = null, d = Infinity;
  for (const p of list) { const k = f(p); if (k < d) { d = k; best = p; } }
  return best;
};
const width = id => Math.max(260, $(id).clientWidth);

// Route colours: faster limits are darker.
const STEPS = ['#9cc3f5', '#74a7ec', '#4a89df', '#2769c6', '#174b9f', '#0a2a78'];
const shade = m => m == null || m <= 1 ? null : STEPS[Math.max(0, Math.min(5, Math.floor((m - 1) / 0.05)))];

export function map(route, at, names, pick) {
  const xy = route.points.map(p => project(p.lat, p.lon));
  let body = `<path class="land" d="${MAP.outline}"/><path d="${MAP.borders}"/>`;
  body += `<path d="${line(xy)}" style="stroke:#5b78ad;stroke-width:11;stroke-linecap:round"/>`;
  for (let i = 1; i < xy.length; i++) {
    const a = route.points[i - 1].limit.buffered, b = route.points[i].limit.buffered;
    const s = a == null || b == null ? null : shade((a + b) / 2);
    body += `<path d="${line([xy[i - 1], xy[i]])}" style="stroke-width:8;stroke-linecap:${s ? 'round' : 'butt'};stroke:${s || '#d63f17'};${s ? '' : 'stroke-dasharray:3 4'}"/>`;
  }
  const p = xy[at], q = at ? xy[at - 1] : xy[1];
  const turn = Math.atan2(p[1] - q[1], p[0] - q[0]) * 180 / Math.PI + (at ? 0 : 180);
  body += `<g transform="translate(${p}) rotate(${turn})"><circle r="21" fill="#fff" stroke="#0d1b3e" stroke-width="2.5"/><path d="M15 0-9 10-4 0-9-10Z" style="fill:#0d1b3e;stroke:none"/></g>`;
  const big = Math.max(13, 13 * 975 / width('map') * 0.95);
  [[0, names[0]], [xy.length - 1, names[1]]].forEach(([i, n]) => {
    const other = xy[i ? 0 : xy.length - 1], left = xy[i][0] < other[0];
    const x = Math.max(80, Math.min(895, xy[i][0])), up = xy[i][1] - (at === i ? 32 : 20);
    body += text(x, up, n, `class="strong" text-anchor="middle" style="font-size:${big}px;paint-order:stroke;stroke:#f2f6fc;stroke-width:5" data-left="${left}"`);
  });
  const k = 200, y0 = 588;
  STEPS.forEach((c, i) => { body += `<rect x="${k + i * 62}" y="${y0}" width="60" height="10" fill="${c}"/>`; });
  body += text(k - 10, y0 + 11, 'Mach 1.0', `text-anchor="end" style="font-size:${big * 0.9}px"`) + text(k + 382, y0 + 11, '1.3 or more', `style="font-size:${big * 0.9}px"`);
  if (route.points.some(p => shade(p.limit.buffered) == null)) body += `<path d="M${k + 500} ${y0 + 5}h50" style="stroke:#d63f17;stroke-width:8;stroke-dasharray:3 4"/>` + text(k + 560, y0 + 11, 'Must stay below Mach 1', `style="font-size:${big * 0.9}px"`);
  const svg = put('map', 975, 615, body, 'Map of the route, coloured by speed limit', (x, y) => {
    const i = closest(xy.map((_, j) => j), j => Math.hypot(xy[j][0] - x, xy[j][1] - y));
    if (Math.hypot(xy[i][0] - x, xy[i][1] - y) > 60) return null;
    const m = route.points[i].limit.buffered;
    return { say: `${int(route.points[i].km * 0.621371)} miles in\n${m > 1 ? 'Limit ' + mach(m) : 'No quiet supersonic speed'}`, mark: `<circle cx="${xy[i][0]}" cy="${xy[i][1]}" r="9" fill="#fff" stroke="#0d1b3e" stroke-width="3"/>` };
  });
  svg.onclick = e => {
    const r = svg.getBoundingClientRect();
    const x = (e.clientX - r.left) * 975 / r.width, y = (e.clientY - r.top) * 615 / r.height;
    pick(closest(xy.map((_, j) => j), j => Math.hypot(xy[j][0] - x, xy[j][1] - y)));
  };
}

export function strip(route, at, towns, pick, missAt) {
  const W = width('strip'), H = 290, L = 44, R = W - 16, T = 34, B = H - 46;
  const P = route.points, miles = 0.621371;
  const lim = P.map(p => p.limit.buffered);
  const hi = Math.max(1.12, ...P.map(p => p.limit.offtrack)) + 0.02;
  const safe = P.map((p, i) => lim[i] == null ? null : lim[i] - missAt(p.minutes));
  const lo = Math.min(1, ...safe.map(m => m ?? 1), ...P.map(p => p.limit.offtrack)) - 0.02;
  const X = scale(0, route.km, L, R), Y = scale(lo, hi, B, T);
  let b = '';
  for (const t of ticks(lo, hi, hi - lo > 0.22 ? 0.1 : 0.05)) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, t.toFixed(2), 'text-anchor="end"');
  b += text(0, 14, 'Speed limit along the way, Mach', '');
  b += `<path d="${line(P.map(p => [X(p.km), Y(p.limit.offtrack)]))}" fill="none" stroke="#4d5b7c" stroke-width="1.5" stroke-dasharray="2 4"/>`;
  let run = [], low = [];
  const flush = () => {
    if (run.length) {
      b += `<path d="${line(run)}L${run.at(-1)[0]} ${B}L${run[0][0]} ${B}Z" fill="#1f6fd6" opacity=".1"/><path d="${line(run)}L${low.reverse().map(q => q.join(' ')).join('L')}Z" fill="#1f6fd6" opacity=".28"/><path d="${line(run)}" fill="none" stroke="#1f6fd6" stroke-width="2.5" stroke-linejoin="round"/>`;
    }
    run = [];
    low = [];
  };
  P.forEach((p, i) => { if (lim[i] == null) flush(); else { run.push([X(p.km), Y(lim[i])]); low.push([X(p.km), Y(safe[i])]); } });
  flush();
  let edge = -Infinity;
  const endAt = R + 2 - towns.at(-1).name.length * 7.6;
  for (const t of towns) {
    const x = X(P[t.i].km), half = t.name.length * 3.8;
    const px = Math.max(L + half - 10, Math.min(R - half + 10, x));
    if (px - half < edge || (t !== towns.at(-1) && px + half > endAt)) continue;
    edge = px + half + 8;
    b += rule(x, B, x, B + 5) + text(px, B + 20, t.name, 'text-anchor="middle"');
  }
  b += `<g role="slider" tabindex="0" aria-label="Position along the route" aria-valuemin="0" aria-valuemax="${P.length - 1}" aria-valuenow="${at}" aria-valuetext="${int(P[at].km * miles)} miles from departure">`;
  const x = X(P[at].km), y = lim[at] == null ? B : Y(lim[at]);
  b += rule(x, T - 6, x, B).replace('class="grid"', 'stroke="#0d1b3e" stroke-width="1.5"') + `<circle class="plane" cx="${x}" cy="${y}" r="9" fill="#1f6fd6" stroke="#fff" stroke-width="3"/><rect x="${x - 22}" y="${T - 10}" width="44" height="${B - T + 20}" fill="transparent"/></g>`;
  const key = 'M0 0h22';
  b += `<g transform="translate(${L},${H - 6})"><path d="${key}" stroke="#1f6fd6" stroke-width="2.5"/>${text(28, 4, 'Quiet limit')}<g transform="translate(114,0)"><rect y="-6" width="22" height="12" fill="#1f6fd6" opacity=".38"/>${text(28, 4, W < 480 ? 'Forecast' : 'Forecast allowance')}</g><g transform="translate(${W < 480 ? 212 : 284},0)"><path d="${key}" stroke="#4d5b7c" stroke-width="1.5" stroke-dasharray="2 4"/>${text(28, 4, W < 480 ? 'Edge' : 'Edge with no margin')}</g></g>`;
  const had = document.activeElement?.closest?.('#strip');
  const index = px => closest(P.map((_, j) => j), j => Math.abs(X(P[j].km) - px));
  const svg = put('strip', W, H, b, 'Speed limit along the route', px => {
    const p = P[index(px)], m = p.limit.buffered;
    return { say: `${int(p.km * miles)} miles, ${span(p.minutes)} after departure\n${m > 1 ? `Limit ${mach(m)}\n${safe[index(px)] > 1 ? mach(safe[index(px)]) : 'Below Mach 1'} to allow for the forecast` : 'No quiet supersonic speed'}\nEdge ${mach(p.limit.offtrack)}`, mark: rule(X(p.km), T, X(p.km), B) };
  });
  svg.setAttribute('role', 'group');
  const go = e => { const r = svg.getBoundingClientRect(); pick(index((e.clientX - r.left) * W / r.width)); };
  svg.onpointerdown = go;
  const move = svg.onpointermove;
  svg.onpointermove = e => { if (e.buttons) go(e); else move(e); };
  const knob = svg.querySelector('[role=slider]');
  knob.onkeydown = e => {
    const to = { ArrowLeft: at - 1, ArrowDown: at - 1, ArrowRight: at + 1, ArrowUp: at + 1, Home: 0, End: P.length - 1 }[e.key];
    if (to == null) return;
    e.preventDefault();
    pick(Math.max(0, Math.min(P.length - 1, to)));
  };
  if (had) knob.focus({ preventScroll: true });
}

export function column(spot, speedKt) {
  const W = width('col'), H = 300, L = 44, R = W - 12, T = 26, B = H - 34;
  const pts = spot.column.map(([z, v, t]) => [v * 1.943844, z * FT / 1e3, t]);
  const xs = pts.map(p => p[0]).concat(speedKt);
  const lo = Math.min(...xs) - 8, hi = Math.max(...xs) + 12;
  const X = scale(lo, hi, L, R), Y = scale(0, spot.cruise_m * FT / 1e3, B, T);
  let b = '';
  for (const t of ticks(0, 60, 10)) if (Y(t) >= T - 1) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, t ? t + 'k' : '0', 'text-anchor="end"');
  const step = hi - lo > 220 ? 100 : 50;
  for (const t of ticks(lo, hi, step)) b += text(X(t), B + 18, int(t), 'text-anchor="middle"');
  b += text(0, 12, 'Height, ft') + text(R, H - 2, 'Knots over the ground', 'text-anchor="end"');
  const ground = Y(spot.ground_m * FT / 1e3);
  if (B - ground > 1) b += `<rect x="${L}" y="${ground}" width="${R - L}" height="${B - ground}" fill="#c6d2e8"/>`;
  b += `<path d="${line(pts.map(p => [X(p[0]), Y(p[1])]))}" fill="none" stroke="#1f6fd6" stroke-width="2.5" stroke-linejoin="round"/>`;
  const x = X(speedKt), right = x > (L + R) / 2;
  b += `<line x1="${x}" x2="${x}" y1="${T}" y2="${B}" stroke="#0d1b3e" stroke-width="2"/>` + text(x + (right ? -7 : 7), T + 12, 'Aircraft', `class="strong" text-anchor="${right ? 'end' : 'start'}"`);
  const mid = closest(pts, p => Math.abs(p[1] - 34));
  const roomy = X(mid[0]) > (L + R) / 2;
  b += text(X(mid[0]) + (roomy ? -9 : 9), Y(mid[1]) + (Math.abs(X(mid[0]) - x) < 70 ? 26 : 4), 'Sound', `class="strong" text-anchor="${roomy ? 'end' : 'start'}"`);
  put('col', W, H, b, 'Speed of sound over the ground at each height, against the aircraft', (_, y) => {
    const p = closest(pts, q => Math.abs(Y(q[1]) - y));
    return { say: `${int(p[1] * 1e3)} ft\nSound travels ${int(p[0])} knots\n${int(p[2] * 9 / 5 + 32)} °F`, mark: `<circle cx="${X(p[0])}" cy="${Y(p[1])}" r="5" fill="#1f6fd6" stroke="#fff" stroke-width="2"/>` };
  });
}

export function dial(spot, heading) {
  const W = width('dial'), H = 300, cx = W / 2, cy = H / 2, r = 116;
  const top = Math.max(1.2, ...spot.dial.map(d => d[1] ?? 0));
  const lo = 0.9, hi = Math.ceil(top * 10 - 1e-9) / 10, S = scale(lo, hi, 0, r);
  const at = (h, m) => [cx + S(Math.max(lo, m)) * Math.sin(h * Math.PI / 180), cy - S(Math.max(lo, m)) * Math.cos(h * Math.PI / 180)];
  let b = '';
  for (const t of ticks(1, hi, 0.1)) b += `<circle class="grid" cx="${cx}" cy="${cy}" r="${S(t)}" fill="none"/>`;
  b += `<path d="${line(spot.dial.map(d => at(d[0], d[1] ?? lo)))}Z" fill="#1f6fd6" fill-opacity=".14" stroke="#1f6fd6" stroke-width="2.5" stroke-linejoin="round"/>`;
  for (const t of ticks(1, hi, 0.1)) b += text(cx + 4, cy - S(t) + 13, t.toFixed(1), 'style="paint-order:stroke;stroke:#f2f6fc;stroke-width:3"');
  [['N', 0], ['E', 90], ['S', 180], ['W', 270]].forEach(([n, h]) => {
    const p = [cx + (r + 16) * Math.sin(h * Math.PI / 180), cy - (r + 16) * Math.cos(h * Math.PI / 180)];
    b += text(p[0], p[1] + 4, n, 'class="strong" text-anchor="middle"');
  });
  const tipAt = at(heading, spot.limit.buffered ?? lo);
  b += `<g transform="translate(${tipAt}) rotate(${heading})"><path d="M0-11 9 10 0 5-9 10Z" fill="#0d1b3e" stroke="#f2f6fc" stroke-width="2"/></g>`;
  put('dial', W, H, b, 'Speed limit for every heading', (x, y) => {
    const h = (Math.atan2(x - cx, cy - y) * 180 / Math.PI + 360) % 360;
    const d = closest(spot.dial, q => Math.abs((q[0] - h + 540) % 360 - 180));
    const p = at(d[0], d[1] ?? lo);
    return { say: `Heading ${d[0]}°, ${compass(d[0])}\n${d[1] > 1 ? 'Limit ' + mach(d[1]) : 'No quiet supersonic speed'}`, mark: `<circle cx="${p[0]}" cy="${p[1]}" r="5" fill="#1f6fd6" stroke="#fff" stroke-width="2"/>` };
  });
}

export function altitudes(spot, now) {
  const W = width('alts'), H = 300, L = 44, R = W - 16, T = 26, B = H - 34;
  const pts = spot.altitudes.filter(a => a[1] != null);
  const all = pts.flatMap(p => [p[1], p[2]]);
  const lo = Math.min(1, ...all) - 0.01, hi = Math.max(1.05, ...all) + 0.02;
  const X = scale(lo, hi, L, R), Y = scale(30e3, 60e3, B, T);
  let b = '';
  for (const t of ticks(30, 60, 10)) b += rule(L, Y(t * 1e3), R, Y(t * 1e3)) + text(L - 8, Y(t * 1e3) + 4, t + 'k', 'text-anchor="end"');
  for (const t of ticks(lo, hi, 0.05)) b += text(X(t), B + 18, t.toFixed(2), 'text-anchor="middle"');
  b += text(0, 12, 'Altitude, ft') + text(R, H - 2, 'Limit, Mach', 'text-anchor="end"');
  b += `<path d="${line(pts.map(p => [X(p[1]), Y(p[0])]))}" fill="none" stroke="#1f6fd6" stroke-width="2.5" stroke-linejoin="round"/>`;
  if (spot.limit.buffered != null) {
    const x = X(spot.limit.buffered), y = Y(now), right = x > (L + R) / 2;
    b += `<circle cx="${x}" cy="${y}" r="7" fill="#0d1b3e" stroke="#f2f6fc" stroke-width="2"/>` + text(x + (right ? -13 : 13), y + 4, 'You', `class="strong" text-anchor="${right ? 'end' : 'start'}"`);
  }
  put('alts', W, H, b, 'Speed limit at each altitude', (_, y) => {
    const p = pts.length && closest(pts, q => Math.abs(Y(q[0]) - y));
    return p && { say: `${int(p[0])} ft\n${p[1] > 1 ? 'Limit ' + mach(p[1]) : 'No quiet supersonic speed'}`, mark: `<circle cx="${X(p[1])}" cy="${Y(p[0])}" r="5" fill="#1f6fd6" stroke="#fff" stroke-width="2"/>` };
  });
}

const EAST = '#b0468f', WEST = '#1f6fd6';
const MONTHS = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ');
const SPAN = `${YEAR.first} to ${YEAR.last}`;
export function year(s) {
  const W = width('year'), H = W < 600 ? 300 : 360, L = 44, R = W - 84, T = 16, B = H - 30;
  const X = scale(0, 11, L + 12, R - 6), Y = scale(0.94, 1.36, B, T);
  const y = v => Y(Math.max(0.94, Math.min(1.36, v)));
  let b = `<rect x="${L}" y="${T}" width="${R - L}" height="${Y(1.1) - T}" fill="#eaf1fb"/>`;
  for (const t of [1, 1.1, 1.2, 1.3]) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, t.toFixed(1), 'text-anchor="end"');
  MONTHS.forEach((m, i) => { if (W > 600 || i % 2 === 0) b += text(X(i), B + 20, m, 'text-anchor="middle"'); });
  for (const [dir, colour] of [['east', EAST], ['west', WEST]]) {
    const has = s[dir].months.map((m, i) => [i, m]).filter(x => x[1]);
    const mid = has.map(([i, m]) => [X(i), y(m.median)]);
    const band = [...has.map(([i, m]) => [X(i), y(m.high)]), ...has.map(([i, m]) => [X(i), y(m.low)]).reverse()];
    b += `<path d="${line(band)}Z" fill="${colour}" opacity=".16"/>`;
    b += `<path d="${line(mid)}" fill="none" stroke="${colour}" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round"/>`;
    b += text(R + 8, mid.at(-1)[1] + 4, dir === 'east' ? 'Eastbound' : 'Westbound', 'class="strong"');
  }
  b += text(L + 8, T + 16, 'Good times: Mach 1.10 or faster', 'class="strong" style="paint-order:stroke;stroke:#eaf1fb;stroke-width:5"');
  const v = m => m < 0.95 ? 'no quiet speed' : mach(m);
  put('year', W, H, b, `Speed limit in each month, ${SPAN}, eastbound and westbound`, x => {
    const i = closest([...MONTHS.keys()], j => Math.abs(X(j) - x));
    const t = m => m ? `typically ${v(m.median)}\n8 in 10 flights: ${v(m.low)} to ${v(m.high)}` : 'no data';
    return { say: `${MONTHS[i]}, ${SPAN}\nEastbound ${t(s.east.months[i])}\nWestbound ${t(s.west.months[i])}`, mark: rule(X(i), T, X(i), B).replace('class="grid"', 'stroke="#0d1b3e"') };
  });
  const cell = m => m ? `<td>${v(m.median) === 'no quiet speed' ? 'none' : down(m.median)}</td><td>${pct(m.usable)}</td>` : '<td>no data</td><td>no data</td>';
  $('year-table').innerHTML = `<table><tr><th>Month</th><th>Eastbound, typical limit</th><th>Mach 1.10 or faster</th><th>Westbound, typical limit</th><th>Mach 1.10 or faster</th></tr>${MONTHS.map((m, i) => `<tr><td>${m}</td>${cell(s.east.months[i])}${cell(s.west.months[i])}</tr>`).join('')}</table>`;
}

/** Share of good times in each single year. Hollow dots are years with gaps. */
export function eachYear(s) {
  const W = width('years'), H = 230, L = 44, R = W - 84, T = 14, B = H - 30;
  const list = s.east.years.map(y => y.year);
  const X = scale(list[0], list.at(-1), L + 12, R - 6), Y = scale(0, 1, B, T);
  let b = '';
  for (const t of [0, 0.5, 1]) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, `${t * 100}%`, 'text-anchor="end"');
  for (const y of list) if (W > 600 || (y - list[0]) % 2 === 0) b += text(X(y), B + 20, y, 'text-anchor="middle"');
  for (const [dir, colour] of [['east', EAST], ['west', WEST]]) {
    const pts = s[dir].years.map(y => [X(y.year), Y(y.share)]);
    b += `<path d="${line(pts)}" fill="none" stroke="${colour}" stroke-width="2" opacity=".5"/>`;
    s[dir].years.forEach((y, i) => { b += `<circle cx="${pts[i][0]}" cy="${pts[i][1]}" r="5" fill="${y.full ? colour : '#fff'}" stroke="${y.full ? '#fff' : colour}" stroke-width="2"/>`; });
    b += text(R + 8, pts.at(-1)[1] + 4, dir === 'east' ? 'Eastbound' : 'Westbound', 'class="strong"');
  }
  put('years', W, H, b, 'Share of times good for Mach 1.10 in each year, eastbound and westbound', x => {
    const i = closest([...list.keys()], j => Math.abs(X(list[j]) - x)), e = s.east.years[i], w = s.west.years.find(y => y.year === e.year);
    return { say: `${e.year}, ${int(e.n)} times${e.full ? '' : '\nSome months have few or no balloons'}\nEastbound ${pct(e.share)}\nWestbound ${pct(w.share)}`, mark: rule(X(e.year), T, X(e.year), B).replace('class="grid"', 'stroke="#0d1b3e"') };
  });
}

export function faint() {
  const W = Math.min(520, width('faint')), H = 320, L = 48, R = W - 14, T = 24, B = H - 38;
  const all = FAINT.passes.flatMap(p => [p[1], p[2]]);
  const lo = Math.min(...all) - 0.01, hi = Math.max(...all) + 0.01;
  const X = scale(lo, hi, L, R), Y = scale(lo, hi, B, T);
  let b = '';
  for (const t of ticks(lo, hi, 0.02)) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, t.toFixed(2), 'text-anchor="end"') + (Math.round(t * 50) % 2 && W < 420 ? '' : text(X(t), B + 18, t.toFixed(2), 'text-anchor="middle"'));
  b += `<path d="M${L} ${B}L${R} ${T}" stroke="#4d5b7c" stroke-width="1.5" stroke-dasharray="2 4"/>`;
  b += text(0, 12, 'This tool, Mach') + text(R, H - 3, 'NASA, Mach', 'text-anchor="end"') + text(X(hi - 0.008), Y(hi - 0.008) + 34, 'Perfect match');
  for (const p of FAINT.passes) b += `<circle cx="${X(p[1])}" cy="${Y(p[2])}" r="5" fill="#1f6fd6" stroke="#f2f6fc" stroke-width="1.5"/>`;
  put('faint', W, H, b, 'NASA threshold Mach against this tool for 31 passes', (x, y) => {
    const p = closest(FAINT.passes, q => Math.hypot(X(q[1]) - x, Y(q[2]) - y));
    if (Math.hypot(X(p[1]) - x, Y(p[2]) - y) > 24) return null;
    return { say: `Flight ${p[0]}\nNASA ${p[1].toFixed(3)}\nThis tool ${p[2].toFixed(3)}`, mark: `<circle cx="${X(p[1])}" cy="${Y(p[2])}" r="7" fill="none" stroke="#0d1b3e" stroke-width="2"/>` };
  });
}

export function forecast() {
  const W = Math.min(520, width('fc')), H = 320, L = 48, R = W - 8, T = 30, B = H - 46;
  const D = FORECAST.leads, X = scale(0, 72, L, R), Y = scale(-0.04, 0.04, B, T), { base, per_hour } = FORECAST.margin;
  const signed = m => (Math.abs(m) < 0.0005 ? '0' : (m > 0 ? '+' : '\u2212') + Math.abs(m).toFixed(3));
  let b = '';
  for (const t of [-0.04, -0.02, 0, 0.02, 0.04]) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, t ? signed(t).slice(0, -1) : '0', 'text-anchor="end"');
  for (const d of D) {
    const x = X(d.from_h + 6), w = Math.min(24, X(12) - X(0) - 6);
    b += `<rect x="${x - w / 2}" y="${Y(d.p95)}" width="${w}" height="${Y(d.p5) - Y(d.p95)}" rx="4" fill="#9cc3f5"/><path d="M${x - w / 2} ${Y(d.p50)}h${w}" stroke="#1f6fd6" stroke-width="2.5"/>`;
  }
  b += `<path d="M${X(0)} ${Y(base)}L${X(72)} ${Y(base + 72 * per_hour)}" stroke="#0d1b3e" stroke-width="2" fill="none"/>`;
  for (const h of [0, 24, 48, 72]) b += text(X(h), B + 18, h, h === 72 ? 'text-anchor="end"' : 'text-anchor="middle"');
  b += text(0, 12, 'Forecast limit minus balloon limit, Mach') + text(R, H - 6, 'Hours ahead', 'text-anchor="end"');
  b += text(X(1), Y(0.0355), 'Allowance used here');
  put('fc', W, H, b, 'How far forecast limits were from balloon limits, by hours ahead', x => {
    const d = D[Math.max(0, Math.min(5, Math.floor((x - L) / (X(12) - L))))];
    return { say: `${d.from_h} to ${d.from_h + 12} hours ahead\n90% between ${signed(d.p5)} and ${signed(d.p95)}\nMiddle ${signed(d.p50)}\n${int(d.n)} comparisons`, mark: '' };
  });
}
