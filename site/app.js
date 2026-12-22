// Wires the controls to the physics and writes the answers in words.
import { ask, download } from './engine.js';
import { $, down, mach, int, article, feet, date, clock, pct, span, compass, distance, sun } from './util.js';
import * as sky from './sky.js';
import * as chart from './charts.js';
import { MAP, YEAR, FAINT, FORECAST, SAVED, SAVED_AT } from 'data';

// How much too fast a forecast limit may be, 95% of the time. A weather run is
// up to 10 hours old by the time it can be downloaded, so that is added.
const missAt = minutes => FORECAST.margin.base + FORECAST.margin.per_hour * (10 + Math.max(0, (+date(route.depart) + minutes * 6e4 - loaded.at) / 36e5));
const s = { from: 'DEN', to: 'JFK', hour: 0, alt: 45000, signal: 91.4, i: -1, mach: null };
let loaded = null;   // { a, b, at, live, times }
let route, spot, place, job = 0;
const port = c => MAP.ports.find(p => p[0] === c);
const at = c => port(c).slice(2);

for (const id of ['from', 'to']) {
  $(id).innerHTML = MAP.ports.map(p => `<option value="${p[0]}">${p[1]}</option>`).join('');
}

function cityNear(lat, lon) {
  let near = null, below = null;
  for (const [name, a, b, people] of MAP.cities) {
    const km = distance(lat, lon, a, b);
    if (km < 60 && (!below || people > below.people)) below = { name, people, km };
    if (km < 150 && (!near || km < near.km)) near = { name, people, km };
  }
  return below ? { ...below, over: true } : near;
}
const placeWords = (c, p) => c ? `${c.over ? 'Over' : 'Near'} ${c.name}` : `Over open country, ${int(p.km * 0.621371)} miles into the trip`;

/** Loads a route into the physics. `q` is a full "load" question. */
function take(a, b, q, when, live) {
  loaded = { a, b, live, at: when, times: ask(q).times };
}

function newRoute() {
  const reverse = loaded.a === s.to;
  const last = loaded.times.length - 8;
  s.hour = Math.min(s.hour, last);
  $('dep').max = last;
  route = ask({ op: 'route', hour: s.hour, alt_ft: s.alt, signal_m: s.signal, reverse });
  if (s.i < 0 || s.i >= route.points.length) {
    // Start above the biggest city on the way.
    let best = -1;
    route.points.forEach((p, i) => {
      const c = cityNear(p.lat, p.lon);
      if (c?.over && c.people > best) { best = c.people; s.i = i; }
    });
    if (s.i < 0) s.i = Math.floor(route.points.length / 2);
  }
  $('dep').value = s.hour;
  $('alt').value = s.alt;
  $('alt-out').value = `${int(s.alt)} ft`;
  const leave = date(route.depart);
  $('dep-out').value = s.hour === 0 && loaded.live ? 'Now' : leave.toLocaleString([], { weekday: 'short', hour: 'numeric' });
  newPlace();
  drawTrip();
}

function newPlace() {
  const p = route.points[s.i];
  place = cityNear(p.lat, p.lon);
  spot = ask({ op: 'spot', i: s.i, hour: p.hour, alt_ft: s.alt, signal_m: s.signal, heading: p.limit.heading });
  const l = spot.limit, ok = l.buffered > 1;
  const passing = new Date(+date(route.depart) + p.minutes * 6e4);
  $('where').textContent = `${port(s.from)[1]} to ${port(s.to)[1]}, passing at ${clock(passing)} your time`;
  const here = placeWords(place, p);
  if (ok) {
    $('headline').innerHTML = `${here} you can fly <b>${mach(l.buffered)}</b> without a boom reaching the ground`;
    const kt = Math.floor(l.buffered * 100 + 1e-6) / 100 * l.sound_speed_kt - l.headwind_kt;
    const w = Math.abs(l.headwind_kt);
    $('ground').textContent = `That is ${int(kt)} knots (${int(kt * 1.15078)} mph) over the ground. ` + (w < 5 ? 'There is almost no wind along your path.'
      : l.headwind_kt < 0 ? `${article(w)} ${int(w)} knot tailwind already carries you, which leaves less room to go faster.`
        : `${article(w)} ${int(w)} knot headwind slows you over the ground, which lets you fly a higher Mach number.`);
    const miss = missAt(p.minutes), hold = l.buffered - miss;
    $('careful').textContent = `This forecast could be ${miss.toFixed(3)} Mach too fast. To allow for that, ${hold > 1 ? `hold ${mach(hold)}` : 'stay below Mach 1 here'}. The physical edge, with no safety margin, is ${mach(l.offtrack)}.`;
  } else {
    $('headline').innerHTML = `${here} you have to stay <b>below Mach 1</b> because no supersonic speed keeps the boom off the ground`;
    $('ground').textContent = 'The air below carries sound too slowly for this height and direction. Try another altitude, time or direction.';
    $('careful').textContent = l.offtrack > 1 ? `With no safety margin the edge would be ${mach(l.offtrack)}, which is too close to use.` : '';
  }
  s.mach = null;
  tryMach();
  drawWhy();
}

/** What lands when the boom gets down, for an aircraft like Concorde. */
function pressureWords(boom) {
  if (!boom) return '';
  const miles = Math.round((boom.right_km - boom.left_km) / 1.609344);
  if (boom.psf == null || miles < 1) return 'It only grazes the ground here, too close to the edge to work out how strong it is.';
  return `From an airliner like Concorde: about ${boom.psf.toFixed(1)} lb/ft² of pressure, along a strip ${miles} miles wide. The FAA proposes to allow 0.11.`;
}

function tryMach() {
  const l = spot.limit, p = route.points[s.i];
  const m = Math.min(1.5, Math.max(1.001, s.mach ?? Number(down(l.buffered ?? 1))));
  const ray = ask({ op: 'ray', i: s.i, hour: p.hour, alt_ft: s.alt, signal_m: s.signal, heading: l.heading, mach: m });
  $('mach').value = m;
  $('mach-out').value = `Mach ${m.toFixed(3).replace(/0$/, '')}`;
  $('mach-reset').style.visibility = s.mach == null ? 'hidden' : '';
  const who = place?.over ? place.name : 'the ground';
  let words;
  if (ray.reaches_ground) words = `Too fast. At this speed the boom reaches ${who}.`;
  else if (m > l.offtrack) words = `Too fast. Straight ahead the boom turns back, but off to one side it reaches the ground.`;
  else {
    const up = feet(ray.caustic_m - spot.ground_m);
    words = l.buffered && m <= l.buffered + 1e-9
      ? `Quiet. The boom bends back up ${up} ft above ${who}, so no boom lands. A faint rumble may still carry down.`
      : `Too close. The boom turns back only ${up} ft up. A small change in the wind could bring it down.`;
  }
  $('sky-say').textContent = words;
  $('boom-say').textContent = pressureWords(ray.boom);
  $('mach').setAttribute('aria-valuetext', `${$('mach-out').value}. ${words}`);
  sky.show({
    ray, title: `Cruising at ${int(s.alt)} ft`, groundM: spot.ground_m, cruiseM: spot.cruise_m, safeM: l.safe_m,
    city: place?.over, sunHeight: sun(+date(spot.time), p.lat, p.lon),
  });
  chart.column(spot, ray.ground_speed_kt);
}

function pick(i) {
  if (i === s.i) return;
  s.i = i;
  newPlace();
  drawTrip();
}

function drawTrip() {
  const names = [port(s.from)[1], port(s.to)[1]];
  $('trip-title').textContent = `${names[0]} to ${names[1]}`;
  const saved = route.minutes_at_085 - route.minutes;
  const share = route.supersonic_share;
  $('trip-say').innerHTML = `<b>${span(route.minutes)}</b> in cruise at the quiet limit, <b>${span(route.minutes_at_085)}</b> at Mach 0.85. ${share > 0.995 ? `Saves ${span(saved)}.` : share < 0.005 ? 'No part of it can be flown quietly above Mach 1 right now, so this assumes Mach 0.95.' : `Saves ${span(saved)}, supersonic for ${pct(share)} of the way and Mach 0.95 for the rest.`}`;
  const towns = [];
  route.points.forEach((p, i) => {
    const c = cityNear(p.lat, p.lon);
    if (c?.over && c.people > 400 && !towns.some(t => t.name === c.name)) towns.push({ i, name: c.name, people: c.people });
  });
  const end = route.points.length - 1;
  const mid = towns.filter(t => t.i > 1 && t.i < end - 1);
  chart.map(route, s.i, names, pick);
  chart.strip(route, s.i, [{ i: 0, name: names[0] }, ...mid, { i: end, name: names[1] }], pick, missAt);
}

function drawWhy() {
  const l = spot.limit;
  const gap = l.peak_m - spot.ground_m;
  $('col-say').textContent = `Sound travels fastest ${gap < 150 ? 'at the ground' : `${feet(gap)} ft above the ground`}, at ${int(l.peak_speed_kt)} knots along your path. Your speed over the ground has to stay under that, with some room.`;
  const d = spot.dial.filter(x => x[1] > 1);
  if (d.length) {
    const best = d.reduce((a, b) => b[1] > a[1] ? b : a), worst = spot.dial.reduce((a, b) => (b[1] ?? 0) < (a[1] ?? 0) ? b : a);
    $('dial-say').textContent = `Heading ${compass(best[0])} allows the most, ${mach(best[1])}. Heading ${compass(worst[0])} allows ${worst[1] > 1 ? `only ${mach(worst[1])}` : 'no quiet supersonic speed'}. The wind makes the difference.`;
  } else $('dial-say').textContent = 'No heading allows a quiet supersonic speed at this height right now.';
  const a = spot.altitudes.filter(x => x[1] > 1);
  if (a.length) {
    const best = a.reduce((x, y) => y[1] > x[1] ? y : x);
    $('alts-say').textContent = best[0] >= 6e4 ? `Higher is better here. At 60,000 ft the limit would be ${mach(best[1])}.` : `Right here the best altitude is about ${int(best[0])} ft, with a limit of ${mach(best[1])}.`;
  } else $('alts-say').textContent = 'No altitude from 30,000 to 60,000 ft allows a quiet supersonic speed here.';
  chart.dial(spot, l.heading);
  chart.altitudes(spot, s.alt);
}

function drawYear() {
  const id = $('station').value;
  const st = id === 'all' ? YEAR.corridor : YEAR.stations.find(x => x.id == id);
  const good = d => { const g = st[d].shares.find(x => x.mach === 1.1); return `<b>${pct(g.share)}</b> of the time (${pct(g.low)} to ${pct(g.high)})`; };
  const who = id === 'all' ? 'Along the whole way from Nebraska to New York' : `Over ${st.name}`;
  $('year-say').innerHTML = `${who}, <i class="dot e"></i>eastbound flights could do Mach 1.10 or faster ${good('east')} and <i class="dot w"></i>westbound flights ${good('west')}.`;
  const gaps = st.east.years.filter(y => !y.full).map(y => y.year);
  $('year-from').textContent = `${id === 'all' ? `This takes the worst of five balloon stations each time, for the ${int(st.east.n)} times all five reported.` : `From ${int(st.east.n)} balloon flights.`} The numbers in brackets are the 95% range for the long-run share, based on how much one year differs from the next.${gaps.length ? ` Hollow dots mark years with few or no balloons in some months: ${gaps.join(', ')}.` : ''}`;
  chart.year(st);
  chart.eachYear(st);
}

function status(extra) {
  const when = new Date(loaded.at).toLocaleString([], { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });
  $('source').className = loaded.live ? '' : 'old';
  $('source').textContent = extra || (loaded.live ? `Live forecast, loaded ${clock(new Date(loaded.at))}` : `Saved forecast from ${when}`);
}

async function load() {
  const mine = ++job, { from, to } = s;
  const same = loaded && [loaded.a, loaded.b].includes(from) && [loaded.a, loaded.b].includes(to);
  if (same) newRoute();
  if (same && loaded.live && Date.now() - loaded.at < 18e5) return status();
  status(`Loading live weather for ${port(from)[1]} to ${port(to)[1]}`);
  $('source').className = '';
  try {
    const got = await download(at(from), at(to));
    if (mine !== job) return;
    take(from, to, got.q, got.at, true);
    newRoute();
    status();
    try { localStorage.setItem('boom-route', JSON.stringify({ a: from, b: to, ...got })); } catch { /* storage full or blocked */ }
  } catch (e) {
    if (mine !== job) return;
    const why = navigator.onLine === false ? 'You are offline' : e.busy ? `The weather service has a limit on free requests, so try again ${e.busy}` : 'Live weather did not load';
    if (!same) {
      s.from = loaded.a; s.to = loaded.b;
      $('from').value = s.from; $('to').value = s.to;
      s.i = -1;
      newRoute();
    }
    status(`${why}. Showing ${port(s.from)[1]} to ${port(s.to)[1]} from ${new Date(loaded.at).toLocaleString([], { month: 'short', day: 'numeric', hour: 'numeric' })}.`);
    $('source').className = 'old';
    console.warn(e);
  }
}

function choose(from, to, keep) {
  s.from = from; s.to = to;
  $('from').value = from; $('to').value = to;
  s.i = keep ? route.points.length - 1 - s.i : -1;
  load();
}
$('from').onchange = e => choose(e.target.value, e.target.value === s.to ? s.from : s.to, e.target.value === s.to);
$('to').onchange = e => choose(e.target.value === s.from ? s.to : s.from, e.target.value, e.target.value === s.from);
$('swap').onclick = () => choose(s.to, s.from, true);

// Sliders fire faster than the screen refreshes, so do the work once per frame.
let due = null;
const later = f => { if (!due) requestAnimationFrame(() => { const g = due; due = null; g(); }); due = f; };
$('alt').oninput = e => { s.alt = +e.target.value; later(newRoute); };
$('dep').oninput = e => { s.hour = +e.target.value; later(newRoute); };
$('mach').oninput = e => { s.mach = +e.target.value; later(tryMach); };
$('mach-reset').onclick = () => { s.mach = null; tryMach(); $('mach').focus(); };
const wave = () => { $('signal-out').value = `${$('signal').value} ft`; };
$('signal').oninput = e => { const v = +e.target.value; s.signal = v === 300 ? 91.4 : v / 3.28084; wave(); later(newRoute); };

$('station').innerHTML = '<option value="all">the whole Denver to New York route</option>' + YEAR.stations.map(x => `<option value="${x.id}">${x.name}</option>`).join('');
$('station').value = 'all';
$('station').onchange = drawYear;
$('faint-say').textContent = `In 2012 NASA flew an F-18 near its own boom limit over California. For ${FAINT.passes.length} passes I compared NASA's published limit with mine, using that day's weather balloons. The typical difference is ${FAINT.rms.toFixed(3)} Mach. NASA's limits hardly changed over those days, so this shows the level is right, not that every small swing is caught.`;
$('fc-say').textContent = `I compared limits from ${FORECAST.runs} forecasts made between April and December 2026 with limits from weather balloons. A day ahead, 95% of forecast limits were less than ${(FORECAST.margin.base + 24 * FORECAST.margin.per_hour).toFixed(3)} Mach too fast. Three days ahead that grows to ${(FORECAST.margin.base + 72 * FORECAST.margin.per_hour).toFixed(3)}. Each bar holds 90% of the comparisons. On the first hours of older forecasts, 2021 to 2026, the same allowance held about 95% of the time, and 93% in January to March.`;

function fixed() { drawYear(); chart.faint(); chart.forecast(); }
let wide = innerWidth;
addEventListener('resize', () => {
  if (innerWidth === wide) return;
  wide = innerWidth;
  later(() => { drawTrip(); drawWhy(); tryMach(); fixed(); });
});

// Start with what is already here, then ask for live weather.
let start = { a: 'DEN', b: 'JFK', q: SAVED, at: Date.parse(SAVED_AT) };
try {
  const old = JSON.parse(localStorage.getItem('boom-route'));
  if (old?.q && old.at > start.at) { take(old.a, old.b, old.q, old.at, Date.now() - old.at < 18e5); start = null; s.from = old.a; s.to = old.b; }
} catch { /* nothing usable stored */ }
if (start) take(start.a, start.b, start.q, start.at, false);
$('from').value = s.from; $('to').value = s.to;
wave();
await document.fonts.ready;
fixed();
load();
