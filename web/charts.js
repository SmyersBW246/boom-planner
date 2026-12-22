// The charts about a route and one point on it.
import { $, down, mach, int, compass, span, FT } from './util.js';
import { put, line, scale, ticks, text, rule, width, closest } from './svg.js';

const NMI = 1.852;
const BLUE = '#1f6fd6', INK = '#0d1b3e', GREY = '#4d5b7c';
const limitWords = m => m > 1 ? 'Limit ' + mach(m) : 'No quiet supersonic speed';
const GREEN = '#2c9a6b'; // full speed allowed

export function profile(route, at, places, pick) {
  const W = width('profile'), H = 300, L = 44, R = W - 16, T = 34, B = H - 62;
  const P = route.points, lim = P.map(p => p.planned);
  const all = [1, ...lim.map(m => m ?? 1), ...P.map(p => p.limit.offtrack ?? 1)];
  const hi = Math.max(1.12, ...all) + 0.02, lo = Math.min(...all) - 0.02;
  const X = scale(0, route.km, L, R), Y = scale(lo, hi, B, T);
  let b = '';
  for (const t of ticks(lo, hi, hi - lo > 0.25 ? 0.1 : 0.05)) b += rule(L, Y(t), R, Y(t), Math.abs(t - 1) < 1e-6 ? `stroke="${GREY}"` : 'class="grid"') + text(L - 8, Y(t) + 4, t.toFixed(2), 'text-anchor="end"');
  b += text(0, 14, 'Planned limit at the cruise altitude, Mach');
  const runs = f => {
    let d = '', on = false;
    P.forEach((p, i) => { const m = f(p, i); if (m == null) { on = false; return; } d += `${on ? 'L' : 'M'}${X(p.km).toFixed(1)} ${Y(m).toFixed(1)}`; on = true; });
    return d;
  };
  b += `<path d="${runs(p => p.limit.offtrack)}" fill="none" stroke="${GREY}" stroke-width="1.5" stroke-dasharray="2 4"/>`;
  b += `<path d="${runs((_, i) => lim[i])}" fill="none" stroke="${BLUE}" stroke-width="2.5" stroke-linejoin="round"/>`;
  // Stretches with no quiet supersonic speed, and those where a boom may land.
  P.forEach((p, i) => {
    if (lim[i] > 1 && !p.open) return;
    const a = i ? (P[i - 1].km + p.km) / 2 : p.km, z = i < P.length - 1 ? (P[i + 1].km + p.km) / 2 : p.km;
    b += `<rect x="${X(a)}" y="${B - 6}" width="${Math.max(1, X(z) - X(a))}" height="6" fill="${p.open ? GREEN : '#d63f17'}"/>`;
  });
  let edge = -Infinity;
  const last = places.at(-1), endAt = R - last.name.length * 7.6;
  for (const t of places) {
    const x = X(P[t.i].km), half = t.name.length * 3.8, px = Math.max(half, Math.min(R - half + 10, x));
    if (px - half < edge || (t !== last && px + half > endAt)) continue;
    edge = px + half + 8;
    b += rule(x, B, x, B + 5) + text(px, B + 20, t.name, 'text-anchor="middle"');
  }
  const x = X(P[at].km), y = lim[at] == null ? B : Y(lim[at]);
  b += `<g role="slider" tabindex="0" aria-label="Position along the route" aria-valuemin="0" aria-valuemax="${P.length - 1}" aria-valuenow="${at}" aria-valuetext="${int(P[at].km / NMI)} nautical miles from departure, ${P[at].open ? 'full speed allowed' : lim[at] > 1 ? 'planned limit ' + mach(lim[at]) : 'stay below Mach 1'}">`;
  b += rule(x, T - 6, x, B, `stroke="${INK}" stroke-width="1.5"`) + `<circle class="plane" cx="${x}" cy="${y}" r="9" fill="#d63f17" stroke="#fff" stroke-width="3"/><rect x="${x - 22}" y="${T - 10}" width="44" height="${B - T + 20}" fill="transparent"/></g>`;
  const items = [['Planned limit', `stroke="${BLUE}" stroke-width="2.5"`], ['Edge with no margin', `stroke="${GREY}" stroke-width="1.5" stroke-dasharray="2 4"`]];
  if (lim.some(m => !(m > 1))) items.push(['Stay below Mach 1', 'stroke="#d63f17" stroke-width="6"']);
  if (P.some(p => p.open)) items.push(['Full speed, a boom may land', `stroke="${GREEN}" stroke-width="6"`]);
  let kx = L, ky = H - 22;
  for (const [name, look] of items) {
    const w = 46 + name.length * 7.2;
    if (kx + w > W && kx > L) { kx = L; ky += 18; }
    b += `<path d="M${kx} ${ky}h22" ${look}/>` + text(kx + 28, ky + 4, name);
    kx += w;
  }
  const had = document.activeElement?.closest?.('#profile');
  const index = px => closest(P.map((_, j) => j), j => Math.abs(X(P[j].km) - px));
  const svg = put('profile', W, H, b, 'Speed limit along the route', px => {
    const p = P[index(px)];
    return { say: `${int(p.km / NMI)} nautical miles, ${span(p.minutes)} after departure\n${p.open ? `Full speed allowed, up to ${mach(p.planned)}` : p.planned > 1 ? 'Planned limit ' + mach(p.planned) : 'Stay below Mach 1'}\n${p.limit.buffered > 1 ? `Quiet limit ${mach(p.limit.buffered)} if the forecast is right\n` : ''}${p.limit.offtrack ? `Edge ${mach(p.limit.offtrack)}` : ''}`, mark: rule(X(p.km), T, X(p.km), B) };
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
  for (const t of ticks(lo, hi, hi - lo > 220 ? 100 : hi - lo > 110 ? 50 : 20)) b += text(X(t), B + 18, int(Math.abs(t)), 'text-anchor="middle"');
  b += text(0, 12, 'Height, ft') + text(R, H - 2, 'Knots over the ground', 'text-anchor="end"');
  const ground = Y(spot.ground_m * FT / 1e3);
  if (B - ground > 1) b += `<rect x="${L}" y="${ground}" width="${R - L}" height="${B - ground}" fill="#c6d2e8"/>`;
  b += `<path d="${line(pts.map(p => [X(p[0]), Y(p[1])]))}" fill="none" stroke="${BLUE}" stroke-width="2.5" stroke-linejoin="round"/>`;
  const x = X(speedKt), right = x > (L + R) / 2;
  b += rule(x, T, x, B, `stroke="${INK}" stroke-width="2"`) + text(x + (right ? -7 : 7), T + 12, 'Aircraft', `class="strong" text-anchor="${right ? 'end' : 'start'}"`);
  const mid = closest(pts, p => Math.abs(p[1] - 0.75 * spot.cruise_m * FT / 1e3)), roomy = X(mid[0]) > (L + R) / 2;
  b += text(X(mid[0]) + (roomy ? -9 : 9), Y(mid[1]) + (Math.abs(X(mid[0]) - x) < 70 ? 26 : 4), 'Sound', `class="strong" text-anchor="${roomy ? 'end' : 'start'}"`);
  put('col', W, H, b, 'Speed of sound over the ground at each height, against the aircraft', (_, y) => {
    const p = closest(pts, q => Math.abs(Y(q[1]) - y));
    return { say: `${int(p[1] * 1e3)} ft\nSound travels ${int(p[0])} knots\n${int(p[2])} °C`, mark: `<circle cx="${X(p[0])}" cy="${Y(p[1])}" r="5" fill="${BLUE}" stroke="#fff" stroke-width="2"/>` };
  });
}

export function dial(spot, heading) {
  const W = width('dial'), H = 300, cx = W / 2, cy = H / 2, r = 116;
  const top = Math.max(1.2, ...spot.dial.map(d => d[1] ?? 0));
  const lo = 0.9, hi = Math.ceil(top * 10 - 1e-9) / 10, S = scale(lo, hi, 0, r);
  const at = (h, m) => [cx + S(Math.max(lo, m)) * Math.sin(h * Math.PI / 180), cy - S(Math.max(lo, m)) * Math.cos(h * Math.PI / 180)];
  let b = '';
  for (const t of ticks(1, hi, 0.1)) b += `<circle class="grid" cx="${cx}" cy="${cy}" r="${S(t)}" fill="none"/>`;
  b += `<path d="${line(spot.dial.map(d => at(d[0], d[1] ?? lo)))}Z" fill="${BLUE}" fill-opacity=".14" stroke="${BLUE}" stroke-width="2.5" stroke-linejoin="round"/>`;
  const every = hi > 1.55 ? 0.2 : 0.1;
  for (const t of ticks(1, hi, every)) b += text(cx + 4, cy - S(t) + 13, t.toFixed(1), 'class="halo"');
  [['N', 0], ['E', 90], ['S', 180], ['W', 270]].forEach(([n, h]) => {
    b += text(cx + (r + 16) * Math.sin(h * Math.PI / 180), cy - (r + 16) * Math.cos(h * Math.PI / 180) + 4, n, 'class="strong" text-anchor="middle"');
  });
  b += `<g transform="translate(${at(heading, spot.limit.buffered ?? lo)}) rotate(${heading})"><path d="M0-11 9 10 0 5-9 10Z" fill="#d63f17" stroke="#fff" stroke-width="2"/></g>`;
  put('dial', W, H, b, 'Speed limit for every heading', (x, y) => {
    const h = (Math.atan2(x - cx, cy - y) * 180 / Math.PI + 360) % 360;
    const d = closest(spot.dial, q => Math.abs((q[0] - h + 540) % 360 - 180)), p = at(d[0], d[1] ?? lo);
    return { say: `Heading ${d[0]}°, ${compass(d[0])}\n${limitWords(d[1])}`, mark: `<circle cx="${p[0]}" cy="${p[1]}" r="5" fill="${BLUE}" stroke="#fff" stroke-width="2"/>` };
  });
}

export function altitudes(spot, now) {
  const W = width('alts'), H = 300, L = 44, R = W - 16, T = 26, B = H - 34;
  const pts = spot.altitudes.filter(a => a[1] != null);
  const all = pts.map(p => p[1]);
  const lo = Math.min(1, ...all) - 0.01, hi = Math.max(1.05, ...all) + 0.02;
  const X = scale(lo, hi, L, R), Y = scale(30e3, 60e3, B, T);
  let b = '';
  for (const t of ticks(30, 60, 10)) b += rule(L, Y(t * 1e3), R, Y(t * 1e3)) + text(L - 8, Y(t * 1e3) + 4, t + 'k', 'text-anchor="end"');
  for (const t of ticks(lo, hi, hi - lo > 0.3 ? 0.1 : hi - lo > 0.12 ? 0.05 : 0.02)) b += text(X(t), B + 18, t.toFixed(2), 'text-anchor="middle"');
  b += text(0, 12, 'Altitude, ft') + text(R, H - 2, 'Limit, Mach', 'text-anchor="end"');
  b += `<path d="${line(pts.map(p => [X(p[1]), Y(p[0])]))}" fill="none" stroke="${BLUE}" stroke-width="2.5" stroke-linejoin="round"/>`;
  if (spot.limit.buffered != null) b += `<circle cx="${X(spot.limit.buffered)}" cy="${Y(now)}" r="7" fill="#d63f17" stroke="#fff" stroke-width="2"/>`;
  put('alts', W, H, b, 'Speed limit at each altitude', (_, y) => {
    const p = pts.length && closest(pts, q => Math.abs(Y(q[0]) - y));
    return p && { say: `${int(p[0])} ft\n${limitWords(p[1])}`, mark: `<circle cx="${X(p[1])}" cy="${Y(p[0])}" r="5" fill="${BLUE}" stroke="#fff" stroke-width="2"/>` };
  });
}

export const PHASES = { takeoff: 'Takeoff to 10,000 ft', climb: 'Climb', subsonic: 'Cruise below Mach 1', accelerate: 'Speeding up', supersonic: 'Supersonic cruise', slow: 'Slowing down', descent: 'Descent', landing: 'Below 10,000 ft to landing' };
const ORDER = Object.keys(PHASES);

/** Altitude and speed from takeoff to landing, one above the other. */
export function flight(route, utc) {
  const W = width('flight'), H = 340, L = 44, R = W - 16, T = 26, MID = 150, T2 = 196, B = H - 58;
  const F = route.trace, X = scale(0, route.km, L, R);
  const top = Math.max(...F.map(p => p[2])), fast = Math.max(1.05, ...F.map(p => p[3]));
  const Y = scale(0, Math.max(3e4, top) * 1.04, MID, T), V = scale(0, fast * 1.04, B, T2);
  let b = text(0, 12, 'Altitude, ft') + text(0, T2 - 14, 'Mach flown');
  for (const t of ticks(0, top, 2e4)) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, t ? t / 1e3 + 'k' : '0', 'text-anchor="end"');
  for (const t of ticks(0, fast, 0.5)) b += rule(L, V(t), R, V(t), t === 1 ? `stroke="${GREY}"` : 'class="grid"') + text(L - 8, V(t) + 4, t.toFixed(1), 'text-anchor="end"');
  // Supersonic parts are drawn over the grey line in a thicker blue one.
  const runs = [];
  F.forEach((p, i) => { if (p[3] > 1) { if (runs.at(-1)?.end === i - 1) runs.at(-1).end = i; else runs.push({ from: Math.max(0, i - 1), end: i }); } });
  for (const [k, S] of [[2, Y], [3, V]]) {
    const at = list => line(list.map(p => [X(p[1]), S(p[k])]));
    b += `<path d="${at(F)}" fill="none" stroke="${GREY}" stroke-width="2" stroke-linejoin="round"/>`;
    for (const r of runs) b += `<path d="${at(F.slice(r.from, r.end + 2))}" fill="none" stroke="${BLUE}" stroke-width="3.5" stroke-linejoin="round"/>`;
  }
  const far = route.km / NMI, every = [50, 100, 250, 500, 1000].find(s => far / s <= Math.max(3, W / 130)) ?? 1000;
  for (const t of ticks(0, far, every)) b += text(X(t * NMI), B + 18, int(Math.abs(t)), 'text-anchor="middle"');
  b += text(R, B + 36, 'Nautical miles from departure', 'text-anchor="end"');
  b += `<path d="M${L} ${H - 6}h22" stroke="${GREY}" stroke-width="2"/>` + text(L + 28, H - 2, 'Below Mach 1') + `<path d="M${L + 130} ${H - 6}h22" stroke="${BLUE}" stroke-width="3.5"/>` + text(L + 158, H - 2, 'Supersonic');
  put('flight', W, H, b, 'Altitude and speed from takeoff to landing. The table beside it has the same flight in numbers.', px => {
    const p = closest(F, q => Math.abs(X(q[1]) - px)), dot = y => `<circle cx="${X(p[1])}" cy="${y}" r="5" fill="${p[3] > 1 ? BLUE : GREY}" stroke="#fff" stroke-width="2"/>`;
    return { say: `${PHASES[ORDER[p[6]]]}\n${utc(p[0])} UTC, ${span(p[0])} after takeoff\n${int(Math.round(p[2] / 100) * 100)} ft at Mach ${(Math.floor(p[3] * 100 + 1e-6) / 100).toFixed(2)}\n${int(p[5])} knots over the ground${p[3] <= 1 ? `, ${int(p[4])} on the airspeed dial` : ''}`, mark: rule(X(p[1]), T, X(p[1]), B) + dot(Y(p[2])) + dot(V(p[3])) };
  });
}

/** Time, distance and speeds in each phase. */
export function phases(route) {
  const range = (list, f) => { const a = f(Math.min(...list)), z = f(Math.max(...list)); return a === z ? a : `${a}–${z}`; };
  const f = route.fuel?.holds ? route.fuel : null; // no fuel figure for a speed the engines cannot hold
  const rows = route.phases.map(p => {
    const k = ORDER.indexOf(p.phase), at = [];
    // Each phase runs up to the first step of the next one.
    route.trace.forEach((t, i) => { if (t[6] === k) at.push(t, ...(route.trace[i + 1] && route.trace[i + 1][6] !== k ? [route.trace[i + 1]] : [])); });
    return `<tr><th scope="row">${PHASES[p.phase]}</th><td>${p.minutes < 10 ? p.minutes.toFixed(1) : Math.round(p.minutes)}</td><td>${int(p.km / NMI)}</td>${f ? `<td>${int(Math.round((f.phases.find(x => x.phase === p.phase)?.kg ?? 0) * 2.204623 / 100) * 100)}</td>` : ''}<td>${range(at.map(t => t[3]), v => (Math.floor(v * 100 + 1e-6) / 100).toFixed(2))}</td><td>${range(at.map(t => t[5]), int)}</td></tr>`;
  });
  $('phases').innerHTML = `<table><thead><tr><th scope="col">Phase</th><th scope="col">Minutes</th><th scope="col">Nautical miles</th>${f ? '<th scope="col">Fuel, lb</th>' : ''}<th scope="col">Mach</th><th scope="col">Knots over the ground</th></tr></thead><tbody>${rows.join('')}</tbody></table>`;
}

/** The route as a table, one row for each point. */
export function table(route, utc) {
  const rows = route.points.map(p => `<tr><td>${int(p.km / NMI)}</td><td>${utc(p.minutes)}</td><td>${p.lat.toFixed(2)}, ${p.lon.toFixed(2)}</td><td>${int(p.track)}°</td><td>${p.planned > 1 ? down(p.planned) : 'none'}${p.open ? ', full speed' : ''}</td><td>${p.land_km > 505 ? 'over 270' : int(p.land_km / NMI)}</td><td>${p.limit.buffered > 1 ? down(p.limit.buffered) : 'none'}</td><td>${p.limit.offtrack > 1 ? down(p.limit.offtrack) : 'none'}</td><td>${int(Math.round(p.altitude_ft / 100) * 100)}</td><td>${(Math.floor(p.flown * 1000 + 1e-6) / 1000).toFixed(3)}</td><td>${int(p.ground_speed_kt)}</td><td>${int(p.limit.headwind_kt)}</td></tr>`);
  $('table').innerHTML = `<table><thead><tr><th>Nautical miles</th><th>Time, UTC</th><th>Position</th><th>Track</th><th>Planned limit, Mach</th><th>Distance to land, nautical miles</th><th>Quiet limit if the forecast is right</th><th>Edge with no margin</th><th>Altitude, ft</th><th>Mach flown</th><th>Ground speed, kt</th><th>Headwind, kt</th></tr></thead><tbody>${rows.join('')}</tbody></table>`;
}
