// Wires the form to the physics and writes the answers in words.
import { saved } from 'source';
import { BUILT, MISS } from 'data';
import { Engine } from './engine.js';
import { airport, airports, cityNear, find, placeWords } from './places.js';
import { $, down, mach, int, article, feet, date, pct, span, compass, sun, POINTS } from '../site/util.js';
import * as sky from '../site/sky.js';
import * as chart from './charts.js';
import * as map from './map.js';

const NMI = 1.852, STEP = 100;            // STEP: metres of height between samples for the slow questions
const ALTITUDES = [60e3, 55e3, 50e3, 45e3, 40e3, 35e3];
const s = { stops: [airport('DEN'), airport('JFK')], dep: 0, alt: 45000, wave: 300, heading: 'route', i: -1, mach: null };
const engine = new Engine();
let keepCompare = false; // a choice made in the comparison should not wipe it
let path, route, spot, place, away = false, job = 0, looks = 0;
let shown = null; // the choices behind the results on screen, which can differ from the form for a moment
let fresh = false; // whether the results match the form
const metres = () => s.wave === 300 ? 91.4 : s.wave / 3.28084;
const ends = () => [shown.stops[0], shown.stops.at(-1)];

// Times are given in UTC, as in aviation, with the viewer's own time beside them.
const UTC = { timeZone: 'UTC', hourCycle: 'h23', hour: '2-digit', minute: '2-digit' };
const utcTime = t => new Date(t).toLocaleTimeString('en-US', UTC);
const utcDay = t => new Date(t).toLocaleDateString('en-US', { timeZone: 'UTC', weekday: 'short', month: 'short', day: 'numeric' });
const utc = t => `${utcDay(t)}, ${utcTime(t)} UTC`;
const local = t => new Date(t).toLocaleString([], { weekday: 'short', hour: 'numeric', minute: '2-digit' });
const iso = t => new Date(t).toISOString().slice(0, 16);
const mb = n => `${(n / 1e6).toFixed(n < 95e5 ? 1 : 0)} MB`;

function status(words, bad = false) {
  $('status').textContent = words;
  $('status').className = bad ? 'old' : '';
}
function usual() {
  const last = engine.times.at(-1), age = (Date.now() - engine.run) / 36e5;
  if (saved) return status(`Saved example using the NOAA forecast from ${utc(engine.run)}`);
  if (last < Date.now()) return status(`This forecast ended ${utc(last)}. Newer data has not arrived.`, true);
  status(`NOAA forecast from ${utc(engine.run)}${age > 14 ? `, ${Math.round(age)} hours old` : ''}`, age > 14);
}
/** Results that no longer match the form are greyed out and cannot be exported. */
function settle(ok) {
  fresh = ok;
  document.querySelectorAll('.result, .point').forEach(e => e.classList.toggle('stale', !ok));
  for (const id of ['csv', 'json', 'link', 'print', 'mach', 'mach-reset']) $(id).disabled = !ok;
}
function fail(e) {
  const why = navigator.onLine === false ? 'You are offline, so the forecast could not be downloaded.' : /reach/.test(e.message) ? 'The forecast ends before this flight does. Choose an earlier departure.' : `${e.message}.`;
  error(fresh || !shown ? why : `${why.replace(/[^.]$/, '$&.')} The results below are still for ${shown.stops[0].city} to ${shown.stops.at(-1).city} at ${int(shown.alt)} ft, leaving ${utc(engine.times[shown.dep])}.`);
  $('plan').setAttribute('aria-busy', 'false');
  console.warn(e);
}
function error(words) {
  words = words && words[0].toUpperCase() + words.slice(1);
  $('form-error').hidden = !words;
  $('form-error').textContent = words || '';
}

/** Reads the three airport boxes. Marks the one that cannot be used. */
function readStops() {
  const stops = [];
  for (const id of ['from', 'via', 'to']) {
    $(id).removeAttribute('aria-invalid');
    if (id === 'via' && !$(id).value.trim()) continue;
    try { stops.push(find($(id).value)); } catch (e) {
      $(id).setAttribute('aria-invalid', 'true');
      error(e.message);
      return null;
    }
  }
  if (stops.some((a, i) => i && a === stops[i - 1])) { error('Choose two different airports.'); return null; }
  return stops;
}
function writeStops() {
  $('from').value = s.stops[0].label;
  $('to').value = s.stops.at(-1).label;
  $('via').value = s.stops.length > 2 ? s.stops[1].label : '';
}

/** A new set of airports: work out the ground track, then the flight. */
async function newPath() {
  const mine = ++job, q = { op: 'path', stops: s.stops.map(a => [a.lat, a.lon]) };
  error('');
  settle(false);
  path = null;
  let late = false;
  compareJob++; // an unfinished comparison belongs to the old route
  try {
    const track = await engine.answer(q);
    if (mine !== job) return;
    path = track;
    s.i = -1;
    engine.slow(q).catch(() => {}); // the background copy needs the same track
    const water = map.landTest();
    away = path.points.some(p => !water(p[0], p[1]));
    const last = Math.max(0, engine.times.length - 1 - Math.ceil(path.km / 650));
    $('dep').max = last;
    late = s.dep > last;
    s.dep = Math.min(s.dep, last);
    await plan(mine);
    if (late && fresh && mine === job) error('The forecast ends too soon for that departure, so the latest one that fits is shown.');
  } catch (e) { if (mine === job) fail(e); }
}

/** The flight at the chosen time, altitude and wave length. */
async function plan(mine = ++job) {
  const alive = () => mine === job;
  controls();
  if (!path) return; // the airports have to work first
  settle(false);
  if (!keepCompare) clearCompare();
  keepCompare = false;
  try {
    const hours = [];
    for (let k = s.dep; k <= Math.min(engine.times.length - 1, s.dep + Math.ceil(path.km / 900) + 1); k++) hours.push(k);
    if (engine.missing(hours)) {
      $('plan').setAttribute('aria-busy', 'true');
      status(saved ? 'Reading the saved forecast' : `Downloading ${mb(engine.missing(hours))} of forecast`);
      await engine.loadAll(hours);
      if (!alive()) return;
    }
    const r = await engine.answer({ op: 'route', hour: s.dep, alt_ft: s.alt, signal_m: metres(), reverse: false }, alive);
    if (!r || !alive()) return;
    route = r;
    shown = { stops: s.stops, dep: s.dep, alt: s.alt, wave: s.wave };
    settle(true);
    error('');
    $('plan').setAttribute('aria-busy', 'false');
    usual();
    if (s.i < 0 || s.i >= route.points.length) s.i = startPoint();
    drawTrip();
    await newPoint();
    remember();
    look();
  } catch (e) { if (alive()) fail(e); }
}

/** Start above the biggest city on the way. */
function startPoint() {
  let best = -1, at = Math.floor(route.points.length / 2);
  route.points.forEach((p, i) => {
    const c = cityNear(p.lat, p.lon);
    if (c?.over && c.people > best && i > 1 && i < route.points.length - 2) { best = c.people; at = i; }
  });
  return at;
}

function controls() {
  $('dep').value = s.dep; $('alt').value = s.alt; $('signal').value = s.wave;
  const t = engine.times[s.dep];
  $('dep-out').value = utc(t);
  $('dep').setAttribute('aria-valuetext', utc(t));
  $('dep-local').textContent = `${local(t)} where you are`;
  $('alt-out').value = `${int(s.alt)} ft`;
  $('signal-out').value = `${s.wave} ft`;
}

/** Colours the map in the background. Only the newest request is drawn. */
let looking = false, lookAgain = false;
async function look() {
  if (looking) { lookAgain = true; return; }
  looking = true;
  const alt = shown.alt, mine = ++looks, middle = route.points[Math.floor(route.points.length / 2)];
  const heading = s.heading === 'route' ? Math.round(middle.track) % 360 : +s.heading;
  const hour = Math.min(engine.times.length - 1, Math.round(middle.hour));
  $('map').classList.add('busy');
  try {
    const f = await engine.slow({ op: 'field', hour, heading, alt_ft: alt, signal_m: metres(), step_m: STEP }, () => mine === looks);
    if (f) {
      map.drawField(f);
      map.drawLegend(`Fastest quiet Mach number flying ${compass(heading)} at ${int(alt)} ft, ${utc(engine.times[hour])}`);
    }
  } catch (e) {
    map.drawLegend('The map colours could not be worked out.');
    console.warn(e);
  }
  looking = false;
  $('map').classList.toggle('busy', lookAgain);
  if (lookAgain) { lookAgain = false; look(); }
}

function drawTrip() {
  const [a, b] = ends(), names = `${a.city} to ${b.city}`;
  const gain = route.minutes_at_085 - route.minutes, share = route.supersonic_share;
  $('headline').textContent = share < 0.005 ? `${names} has no quiet supersonic stretch at this time and altitude`
    : `${names} in ${span(route.minutes)}, ${span(gain)} faster than at Mach 0.85`;
  const quick = route.points.filter(p => p.limit.buffered > 1).map(p => p.limit.buffered);
  const what = share > 0.995 ? 'It is supersonic the whole way' : share < 0.005 ? 'The time assumes Mach 0.95 all the way' : `It is supersonic for ${pct(share)} of the way and flies Mach 0.95 for the rest`;
  const range = quick.length ? `, and the quiet limit ${down(Math.min(...quick)) === down(Math.max(...quick)) ? `is ${mach(quick[0])}` : `runs from ${mach(Math.min(...quick))} to ${down(Math.max(...quick))}${share <= 0.995 ? ' where there is one' : ''}`}` : '';
  $('detail').textContent = `${what}${range}. The route is ${int(route.km / NMI)} nautical miles${shown.stops.length > 2 ? ` over ${shown.stops[1].city}` : ' on the shortest path'}. Times cover cruise only, with no climb, descent or taxi.`;
  $('abroad').hidden = !away;
  const towns = [], end = route.points.length - 1;
  route.points.forEach((p, i) => {
    const c = cityNear(p.lat, p.lon);
    if (c?.over && c.people > 400 && i > 1 && i < end - 1 && !towns.some(t => t.name === c.name)) towns.push({ i, name: c.name });
  });
  chart.profile(route, s.i, [{ i: 0, name: a.city }, ...towns, { i: end, name: b.city }], pick);
  map.drawRoute(route, s.i, shown.stops, pick);
  chart.table(route, m => utcTime(+date(route.depart) + m * 6e4));
}

/** A Mach number to three decimals, rounded down. */
const fine = m => `Mach ${(Math.floor(m * 1000 + 1e-6) / 1000).toFixed(3)}`;

async function newPoint() {
  const p = route.points[s.i], mine = job;
  const got = await engine.answer({ op: 'spot', i: s.i, hour: p.hour, alt_ft: shown.alt, signal_m: metres(), heading: p.limit.heading });
  if (mine !== job || p !== route.points[s.i]) return;
  spot = got;
  place = cityNear(p.lat, p.lon);
  const l = spot.limit, when = +date(route.depart) + p.minutes * 6e4;
  $('point-title').textContent = `${placeWords(place, p)} at ${utcTime(when)} UTC`;
  if (l.buffered > 1) {
    $('point-limit').textContent = `The quiet limit is ${fine(l.buffered)}`;
    const kt = Math.floor(l.buffered * 100 + 1e-6) / 100 * l.sound_speed_kt - l.headwind_kt, w = Math.abs(l.headwind_kt);
    $('point-wind').textContent = `That is ${int(kt)} knots over the ground. ` + (w < 5 ? 'There is almost no wind along the path.'
      : l.headwind_kt < 0 ? `${article(w)} ${int(w)} knot tailwind already carries the aircraft, which leaves less room to go faster.`
        : `${article(w)} ${int(w)} knot headwind slows it over the ground, which allows a higher Mach number.`);
    const hold = l.buffered - MISS;
    $('point-care').textContent = `At 45,000 ft, forecasts for the next few hours were within ${MISS.toFixed(3)} Mach of balloon measurements 95% of the time. ${hold > 1 ? `Planning for ${fine(hold)} leaves room for that.` : 'Allowing for that leaves no supersonic speed here.'} ${l.buffered >= l.offtrack ? 'Here the limit comes from sound heading off to one side, which has no margin of its own.' : `With no safety margin above the ground at all, the edge is ${fine(l.offtrack)}.`}`;
  } else {
    $('point-limit').textContent = 'No supersonic speed is quiet here';
    $('point-wind').textContent = 'Sound travels too slowly in the air below for this height and direction. Another altitude, time or direction may work.';
    $('point-care').textContent = l.offtrack > 1 ? `With no safety margin the edge would be ${mach(l.offtrack)}, which is too close to use.` : '';
  }
  s.mach = null;
  await tryMach();
  drawWhy();
}

async function tryMach() {
  if (!fresh) return;
  const l = spot.limit, p = route.points[s.i], here = spot;
  const m = Math.min(1.5, Math.max(1.001, s.mach ?? Math.floor((l.buffered ?? 1) * 1000 + 1e-6) / 1000));
  const ray = await engine.answer({ op: 'ray', i: s.i, hour: p.hour, alt_ft: shown.alt, signal_m: metres(), heading: l.heading, mach: m });
  if (here !== spot) return;
  $('mach').value = m;
  $('mach-out').value = fine(m);
  $('mach-reset').disabled = s.mach == null;
  const who = place?.over ? place.name : 'the ground';
  let words;
  if (ray.reaches_ground) words = `Too fast. At this speed the boom reaches ${who}.`;
  else if (m > l.offtrack) words = 'Too fast. Straight ahead the boom turns back, but off to one side it reaches the ground.';
  else {
    const up = feet(ray.caustic_m - spot.ground_m);
    words = l.buffered && m <= l.buffered + 1e-9 ? `Quiet. The boom bends back up ${up} ft above ${who}, so no boom lands. A faint rumble may still carry down.`
      : `Too close. The boom turns back only ${up} ft up. A small change in the wind could bring it down.`;
  }
  $('sky-say').textContent = words;
  $('boom-say').textContent = pressureWords(ray.boom);
  $('mach').setAttribute('aria-valuetext', `${$('mach-out').value}. ${words}`);
  sky.show({ ray, title: `Cruising at ${int(shown.alt)} ft`, groundM: spot.ground_m, cruiseM: spot.cruise_m, safeM: l.safe_m, city: place?.over, sunHeight: sun(+date(spot.time), p.lat, p.lon) });
  chart.column(spot, ray.ground_speed_kt);
}

/** What lands when the boom gets down, for an aircraft like Concorde. */
function pressureWords(boom) {
  if (!boom) return '';
  const miles = Math.round((boom.right_km - boom.left_km) / 1.609344);
  if (boom.psf == null || miles < 1) return 'It only grazes the ground, too close to the edge to work out how strong it is.';
  return `From an airliner like Concorde that is about ${boom.psf.toFixed(1)} lb/ft² of pressure at its strongest, along a strip ${miles} miles wide. The FAA proposes to allow 0.11.`;
}

function drawWhy() {
  const l = spot.limit, gap = l.peak_m - spot.ground_m;
  $('col-say').textContent = `Sound travels fastest ${gap < 150 ? 'at the ground' : `${feet(gap)} ft above the ground`}, at ${int(l.peak_speed_kt)} knots along the path. The aircraft's speed over the ground has to stay under that, with some room.`;
  const d = spot.dial.filter(x => x[1] > 1);
  if (d.length) {
    const best = d.reduce((a, b) => b[1] > a[1] ? b : a), worst = spot.dial.reduce((a, b) => (b[1] ?? 0) < (a[1] ?? 0) ? b : a);
    $('dial-say').textContent = `Flying ${compass(best[0])} allows the most, ${mach(best[1])}. Flying ${compass(worst[0])} allows ${worst[1] > 1 ? `only ${mach(worst[1])}` : 'no quiet supersonic speed'}. The wind makes the difference.`;
  } else $('dial-say').textContent = 'No direction allows a quiet supersonic speed at this height and time.';
  const a = spot.altitudes.filter(x => x[1] > 1);
  if (a.length) {
    const best = a.reduce((x, y) => y[1] > x[1] ? y : x);
    $('alts-say').textContent = best[0] >= 6e4 ? `Higher is better here. At 60,000 ft the limit would be ${mach(best[1])}.` : `The best altitude here is about ${int(best[0])} ft, with a limit of ${mach(best[1])}.`;
  } else $('alts-say').textContent = 'No altitude from 30,000 to 60,000 ft allows a quiet supersonic speed here.';
  chart.dial(spot, l.heading);
  chart.altitudes(spot, shown.alt);
}

function pick(i) {
  if (i === s.i || !fresh) return;
  s.i = i;
  drawTrip();
  newPoint().catch(fail);
}

// The comparison of departures and altitudes.
function departures() {
  const n = +$('dep').max + 1, every = Math.max(1, Math.ceil(n / 16));
  return { every, list: Array.from({ length: Math.ceil(n / every) }, (_, k) => k * every) };
}
let compareJob = 0;
function clearCompare() {
  compareJob++;
  $('grid').innerHTML = '';
  $('compare-status').textContent = '';
  $('compare-go').hidden = false;
  const { list } = departures(), left = saved ? 0 : engine.missing(engine.times.map((_, k) => k));
  $('compare-go').textContent = `Compare ${list.length} departures${left ? ` (downloads ${mb(left)})` : ''}`;
}
async function compare() {
  const mine = ++compareJob, alive = () => mine === compareJob;
  const { list, every } = departures(), cols = [];
  $('compare-go').hidden = true;
  $('compare-say').textContent = `Minutes saved against the same route at Mach 0.85, for a departure every ${every === 1 ? 'hour' : `${every} hours`} the forecast covers. Select one to see that flight.`;
  try {
    for (const k of list) {
      $('compare-status').textContent = `Working out departure ${cols.length + 1} of ${list.length}`;
      const a = await engine.slow({ op: 'compare', hour: k, altitudes: ALTITUDES, signal_m: metres(), step_m: STEP }, alive);
      if (!a || !alive()) return;
      cols.push({ k, rows: a.rows });
      drawCompare(cols);
    }
    const all = cols.flatMap(c => c.rows.filter(r => r.minutes != null).map(r => ({ ...r, k: c.k, gain: r.minutes_at_085 - r.minutes })));
    const best = all.reduce((x, y) => y.gain > x.gain ? y : x, all[0]);
    $('compare-status').textContent = best ? `The best of these leaves ${utc(engine.times[best.k])} at ${int(best.alt_ft)} ft and saves ${span(best.gain)}.` : 'None of these flights fits inside the forecast.';
  } catch (e) {
    if (!alive()) return;
    $('compare-status').textContent = `The comparison stopped. ${e.message}.`;
    $('compare-go').hidden = false;
  }
}
const SHADES = [-Infinity, 5, 10, 20, 30, 45]; // minutes saved where each darker shade starts
function drawCompare(cols) {
  const focus = document.activeElement?.closest?.('#grid') && document.activeElement.dataset.at;
  const days = [];
  for (const c of cols) { const d = utcDay(engine.times[c.k]); if (days.at(-1)?.d === d) days.at(-1).n++; else days.push({ d, n: 1 }); }
  const cell = (c, r) => {
    const x = c.rows[r], when = utc(engine.times[c.k]);
    if (x.minutes == null) return '<td>–</td>';
    const gain = Math.round(x.minutes_at_085 - x.minutes), shade = SHADES.findLastIndex(v => gain >= v);
    const on = c.k === s.dep && ALTITUDES[r] === s.alt;
    return `<td><button type="button" class="g${shade}" data-at="${c.k},${ALTITUDES[r]}" aria-pressed="${on}" aria-label="${gain} minutes saved leaving ${when} at ${int(ALTITUDES[r])} feet" title="${gain} min saved, supersonic for ${pct(x.supersonic_share)} of the way">${gain}</button></td>`;
  };
  $('grid').innerHTML = `<table class="cells"><thead><tr><th scope="col" rowspan="2">Altitude, ft</th>${days.map(d => `<th scope="colgroup" colspan="${d.n}">${d.d}</th>`).join('')}</tr><tr>${cols.map(c => `<th scope="col">${utcTime(engine.times[c.k])}</th>`).join('')}</tr></thead><tbody>${ALTITUDES.map((a, r) => `<tr><th scope="row">${int(a)}</th>${cols.map(c => cell(c, r)).join('')}</tr>`).join('')}</tbody></table>`;
  if (focus) $('grid').querySelector(`[data-at="${focus}"]`)?.focus({ preventScroll: true });
}
$('grid').onclick = e => {
  const b = e.target.closest('button');
  if (!b) return;
  [s.dep, s.alt] = b.dataset.at.split(',').map(Number);
  $('grid').querySelectorAll('button').forEach(x => x.setAttribute('aria-pressed', x === b));
  keepCompare = true;
  plan();
  $('headline').scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
};

// Taking the answer away.
function save(name, type, text) {
  const a = Object.assign(document.createElement('a'), { href: URL.createObjectURL(new Blob([text], { type })), download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1e4);
}
const fileName = end => `boom-planner-${shown.stops.map(a => a.code).join('-')}-${iso(engine.times[shown.dep]).replace(':', '')}Z-${shown.alt}ft.${end}`;
const about = () => ({
  notice: 'For research and planning studies only. Not for operational flight planning or navigation.',
  forecast_model: engine.manifest.model, forecast_run_utc: iso(engine.run), planner_version: BUILT,
  airports: shown.stops.map(a => a.code), departure_utc: iso(engine.times[shown.dep]),
  altitude_ft: shown.alt, pressure_wave_length_ft: shown.wave,
});
const legs = () => route.points.map(p => ({
  distance_nmi: +(p.km / NMI).toFixed(1), time_utc: iso(+date(route.depart) + p.minutes * 6e4), latitude: +p.lat.toFixed(4), longitude: +p.lon.toFixed(4),
  track_deg: +p.track.toFixed(1), ground_ft: Math.round(p.ground_m * 3.28084),
  quiet_limit_mach: p.limit.buffered > 1 ? +(Math.floor(p.limit.buffered * 1000) / 1000).toFixed(3) : null,
  edge_without_margin_mach: p.limit.offtrack > 1 ? +(Math.floor(p.limit.offtrack * 1000) / 1000).toFixed(3) : null,
  mach_flown: +(Math.floor(p.flown * 1000 + 1e-6) / 1000).toFixed(3), ground_speed_kt: Math.round(p.ground_speed_kt), headwind_kt: Math.round(p.limit.headwind_kt),
}));
$('csv').onclick = () => {
  const rows = legs(), cell = v => /[",\n]/.test(v ?? '') ? `"${String(v).replaceAll('"', '""')}"` : v ?? '';
  const head = Object.entries(about()).map(([k, v]) => `# ${k}: ${Array.isArray(v) ? v.join(' ') : v}`);
  save(fileName('csv'), 'text/csv', [...head, Object.keys(rows[0]).join(','), ...rows.map(r => Object.values(r).map(cell).join(','))].join('\r\n') + '\r\n');
};
$('json').onclick = () => save(fileName('json'), 'application/json', JSON.stringify({
  ...about(), distance_nmi: +(route.km / NMI).toFixed(1), cruise_minutes: +route.minutes.toFixed(1),
  cruise_minutes_at_mach_0_85: +route.minutes_at_085.toFixed(1), supersonic_share: +route.supersonic_share.toFixed(3), points: legs(),
}, null, 1));
$('link').onclick = async () => {
  remember();
  let words = 'Link copied';
  try { await navigator.clipboard.writeText(location.href); } catch { words = 'Copy the address bar'; }
  $('link').textContent = words;
  setTimeout(() => { $('link').textContent = 'Copy link'; }, 2500);
};
$('print').onclick = () => print();

// The address holds the plan, so a link brings it back.
let planHash = '#plan';
function remember() {
  const q = new URLSearchParams({ route: shown.stops.map(a => a.code).join('-'), leave: iso(engine.times[shown.dep]), alt: shown.alt, wave: shown.wave });
  planHash = `#${q}`.replaceAll('%3A', ':');
  document.querySelectorAll('a[href^="#"]:not([href="#methods"])').forEach(a => { if (a.dataset.page || a.className === 'name') a.href = planHash; });
  if (location.hash !== '#methods') try { history.replaceState(null, '', planHash); } catch { /* not allowed in some viewers */ }
}
/** Takes a plan from the address. Says so when its time is gone. */
function recall() {
  const q = new URLSearchParams(location.hash.slice(1));
  let note = '';
  const stops = (q.get('route') || '').split('-').map(airport);
  if (stops.length > 1 && stops.length < 4 && stops.every(Boolean) && stops.every((a, i) => !i || a !== stops[i - 1])) s.stops = stops;
  else if (q.get('route')) note = 'The route in this link could not be read. ';
  const within = (k, lo, hi, step) => { const v = +q.get(k); return v >= lo && v <= hi ? Math.round(v / step) * step : null; };
  s.alt = within('alt', 30e3, 60e3, 1000) ?? s.alt;
  s.wave = within('wave', 100, 500, 10) ?? s.wave;
  s.dep = Math.max(0, engine.times.findIndex(t => t >= Date.now() - 18e5));
  if (saved) s.dep = Math.min(6, engine.times.length - 1);
  if (q.get('leave')) {
    const k = engine.times.indexOf(Date.parse(q.get('leave') + 'Z'));
    if (k >= 0) s.dep = k; else note += 'The departure in this link is outside the current forecast, so another time is shown.';
  }
  return note;
}
function page() {
  const methods = location.hash === '#methods';
  $('plan').hidden = methods;
  $('methods').hidden = !methods;
  document.title = methods ? 'Methods and limits, Boom planner' : 'Boom planner';
  document.querySelectorAll('[data-page]').forEach(a => { if ((a.dataset.page === 'methods') === methods) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current'); });
  if (!methods && spot) redraw();
}
addEventListener('hashchange', () => {
  page();
  scrollTo(0, 0);
  if (location.hash === '#methods' || location.hash === planHash || !engine.times) return;
  if (location.hash === '#plan') return remember();
  const note = recall();
  writeStops();
  newPath().then(() => note && error(note));
});

// Controls. Sliders fire faster than the screen refreshes, so work once per frame.
let due = null;
const later = f => { if (!due) requestAnimationFrame(() => { const g = due; due = null; g(); }); due = f; };
$('airports').innerHTML = airports.map(a => `<option value="${a.label}">${a.name}</option>`).join('');
$('heading').innerHTML = '<option value="route">along the route</option>' + POINTS.map((p, i) => `<option value="${i * 45}">${p}</option>`).join('');
$('form').onsubmit = e => e.preventDefault();
for (const id of ['from', 'to', 'via']) $(id).onchange = () => {
  const stops = readStops();
  if (!stops) return;
  s.stops = stops;
  writeStops();
  newPath();
};
$('swap').onclick = () => {
  [$('from').value, $('to').value] = [$('to').value, $('from').value];
  $('from').onchange();
};
$('dep').oninput = e => { s.dep = +e.target.value; controls(); later(() => plan()); };
$('alt').oninput = e => { s.alt = +e.target.value; controls(); later(() => plan()); };
$('signal').oninput = e => { s.wave = +e.target.value; controls(); later(() => plan()); };
$('heading').onchange = e => { s.heading = e.target.value; look(); };
$('mach').oninput = e => { s.mach = +e.target.value; later(() => tryMach().catch(fail)); };
$('mach-reset').onclick = () => { s.mach = null; tryMach().catch(fail); $('mach').focus(); };
$('compare-go').onclick = () => { if (path) compare(); };

function redraw() { if (s.i < 0) return; drawTrip(); drawWhy(); tryMach().catch(fail); }
let wide = innerWidth;
addEventListener('resize', () => {
  if (innerWidth === wide || !spot || $('plan').hidden) return;
  wide = innerWidth;
  later(redraw);
});

$('trust-say').textContent = `The physics was checked against NASA flight tests and balloon measurements. Weather forecasts miss, and a flight a day or two away can miss by more than the ${MISS.toFixed(3)} Mach seen in checks of short forecasts at 45,000 ft.`;
map.drawLegend('Fastest quiet Mach number');
writeStops();
page();
try {
  await engine.start();
  $('dep').max = engine.times.length - 1;
  const note = recall();
  writeStops();
  controls();
  usual();
  await document.fonts.ready;
  await newPath();
  if (note) error(note);
} catch (e) {
  status('The forecast did not load', true);
  $('headline').textContent = 'The planner could not start';
  $('detail').textContent = 'Check your connection and reload the page.';
  console.error(e);
}
