// Wires the form to the physics and writes the answers in words.
import { saved } from 'source';
import { BUILT, MARGIN, RATES } from 'data';
import { Engine } from './engine.js';
import { airport, airports, cityNear, find, placeWords, readyRoutes } from './places.js';
import { $, down, mach, int, article, feet, date, pct, span, compass, sun, POINTS } from './util.js';
import * as sky from './sky.js';
import * as chart from './charts.js';
import * as map from './map.js';
import * as planes from './aircraft.js';
import * as evidence from './evidence.js';

const NMI = 1.852, STEP = 100;            // STEP: metres of height between samples for the slow questions
const ALTITUDES = [60e3, 55e3, 50e3, 45e3, 40e3, 35e3];
const s = { stops: [airport('JFK'), airport('LHR')], dep: 0, alt: 38000, wave: 300, care: 0.015, land: 'quiet', heading: 'route', i: -1, mach: null, craft: planes.standard('overture') };
// What the flight does over land. It always flies at full speed over open sea.
const LANDS = { quiet: { open: 'sea' }, slow: { open: 'sea', land: 'slow' }, empty: { open: 'empty' } };
const MOST = 4; // places to fly over
const engine = new Engine();
let keepCompare = false; // a choice made in the comparison should not wipe it
let path, route, spot, place, job = 0, looks = 0;
let bends = null, bendsFor = ''; // turning points on each leg, and the choices they were found for
let shown = null; // the choices behind the results on screen, which can differ from the form for a moment
let fresh = false; // whether the results match the form
const metres = () => s.wave === 300 ? 91.4 : s.wave / 3.28084;
const fields = stops => [stops[0].feet, stops.at(-1).feet];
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
  for (const id of ['csv', 'json', 'link', 'print', 'bend', 'mach', 'mach-reset']) $(id).disabled = !ok;
}
function fail(e) {
  const why = navigator.onLine === false ? 'You are offline, so the forecast could not be downloaded.' : /reach/.test(e.message) ? (s.dep ? 'The forecast ends before this flight does. Choose an earlier departure.' : 'This flight takes longer than the forecast covers.') : `${e.message}.`;
  error(fresh || !shown ? why : `${why.replace(/[^.]$/, '$&.')} The results below are still for ${shown.stops[0].city} to ${shown.stops.at(-1).city} at ${int(shown.alt)} ft, leaving ${utc(engine.times[shown.dep])}.`);
  $('plan').setAttribute('aria-busy', 'false');
  console.warn(e);
}
function error(words) {
  words = words && words[0].toUpperCase() + words.slice(1);
  $('form-error').hidden = !words;
  $('form-error').textContent = words || '';
}

/** Reads the airport boxes. Marks the one that cannot be used. */
function readStops() {
  const stops = [];
  for (const box of [$('from'), ...$('vias').querySelectorAll('input'), $('to')]) {
    box.removeAttribute('aria-invalid');
    if (box.parentNode === $('vias') && !box.value.trim()) continue;
    try { stops.push(find(box.value)); } catch (e) {
      box.setAttribute('aria-invalid', 'true');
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
  $('vias').innerHTML = '';
  s.stops.slice(1, -1).forEach(a => addVia(a.label));
  const code = s.stops.map(a => a.code).join('-');
  $('ready').value = code;
  if ($('ready').selectedIndex < 0) $('ready').value = '';
  vias();
}
/** One more box for a place to fly over. */
function addVia(words = '') {
  const n = $('vias').children.length / 2 + 1;
  $('vias').insertAdjacentHTML('beforeend', `<label for="via${n}">${n > 1 ? 'Then over' : 'Fly over'}</label><input id="via${n}" list="airports" spellcheck="false" enterkeyhint="done" placeholder="Leave empty to remove">`);
  const box = $(`via${n}`);
  box.value = words;
  box.onchange = readForm;
  vias();
  return box;
}
function vias() { $('add-stop').hidden = $('vias').children.length / 2 >= MOST; }

/** A new set of airports: work out the ground track, then the flight. */
async function newPath() {
  const mine = ++job;
  error('');
  settle(false);
  path = null;
  moved = false;
  compareJob++; // an unfinished comparison belongs to the old route
  try {
    if (bends && bendsFor !== choices()) bends = null;
    await track(mine);
    if (mine !== job) return;
    s.i = -1;
    fitDeparture();
    await plan(mine);
  } catch (e) { if (mine === job) fail(e); }
}
/** The ground track through the airports and any turning points. */
async function track(mine) {
  const q = { op: 'path', stops: s.stops.map(a => [a.lat, a.lon]), ...(bends && { bends }) };
  let got;
  try { got = await engine.answer(q); } catch (e) {
    if (mine !== job || !bends) throw e;
    bends = null;
    lost = 'The turning points in this link do not fit this route, so the shortest path is shown.';
    return track(mine);
  }
  if (mine !== job) return;
  path = got;
  engine.slow(q).catch(() => {}); // the background copy needs the same track
}
let lost = ''; // said once when a link's turning points had to be dropped
let searched = false; // the bends came from a search on this forecast, not from a link
/** Everything a bent path depends on. When one of these changes the path is no longer the right one. */
const choices = () => JSON.stringify([s.stops.map(a => a.code), engine.times[s.dep], s.alt, s.wave, s.care, s.land, planes.toLink(s.craft)]);
const question = () => ({ hour: s.dep, alt_ft: s.alt, signal_m: metres(), allowance: allowance(), craft: planes.whole(s.craft), fields_ft: fields(s.stops), ...LANDS[s.land] });

const TOO_LATE = 'The forecast ends too soon for that departure, so the latest one that fits is shown.';
/** A careful ground speed for this aircraft in km/h, with a headwind. */
const pace = () => Math.min(650, Math.min(s.craft.subsonic, s.craft.top_mach) * 1000 - 250);
let moved = false; // the departure was moved, said until another one is picked
/** Keeps the departure early enough for the forecast to cover the flight. */
function fitDeparture() {
  const last = Math.max(0, engine.times.length - 1 - Math.ceil(path.km / pace() + 0.5));
  $('dep').max = last;
  if (s.dep > last) { s.dep = last; moved = true; }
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
    if (bends && bendsFor !== choices()) {
      bends = null;
      s.i = -1;
      await track(mine);
      if (!alive()) return;
    }
    const hours = [];
    for (let k = s.dep; k <= Math.min(engine.times.length - 1, s.dep + Math.ceil(path.km / (pace() + 150)) + 1); k++) hours.push(k);
    if (engine.missing(hours)) {
      $('plan').setAttribute('aria-busy', 'true');
      status(saved ? 'Reading the saved forecast' : `Downloading ${mb(engine.missing(hours))} of forecast`);
      await engine.loadAll(hours);
      if (!alive()) return;
    }
    const r = await engine.answer({ op: 'flight', ...question() }, alive);
    if (!r || !alive()) return;
    route = r;
    shown = { stops: s.stops, dep: s.dep, alt: s.alt, wave: s.wave, care: s.care, land: s.land, craft: s.craft, bends };
    settle(true);
    error(moved ? TOO_LATE : '');
    $('plan').setAttribute('aria-busy', 'false');
    usual();
    bendWords();
    if (s.i < 0 || s.i >= route.points.length) s.i = startPoint();
    returns = null;
    drawTrip();
    await newPoint();
    remember();
    look();
    beyondRoute();
  } catch (e) { if (alive()) fail(e); }
}

/** What bending the path around the wind is worth, or an offer to look. */
function bendWords() {
  const d = route.shortest;
  $('bend').textContent = d ? 'Go back to the shortest path' : 'Find a faster path';
  $('bend').hidden = false;
  if (!d) { $('bend-say').textContent = lost; lost = ''; return; }
  const saves = Math.round(d.minutes - route.minutes), more = Math.round((route.km - d.km) / NMI);
  const worse = d.holds === false ? 'the engines cannot hold the speeds' : d.enough === false ? 'the fuel does not last' : '';
  const time = saves >= 1 ? `lands ${int(saves)} minute${saves > 1 ? 's' : ''} earlier than on` : saves <= -1 ? `takes ${int(-saves)} minute${saves < -1 ? 's' : ''} longer than` : 'takes about as long as';
  const f = route.fuel, extra = f && f.holds && d.holds ? f.used_kg - d.used_kg : null;
  const fuel = extra == null || Math.abs(extra) * LB < 100 ? '' : ` It burns about ${pounds(Math.abs(extra))} ${extra > 0 ? 'more' : 'less'} fuel.`;
  $('bend-say').textContent = `This path bends up to ${int(path.aside_km / NMI)} nautical miles to the side to make better use of the weather, and ${time} the shortest path, the dashed line on the map.${worse ? ` On the shortest path ${worse}.` : ''} It is ${more < 1 ? 'less than a nautical mile' : `${int(more)} nautical mile${more > 1 ? 's' : ''}`} longer.${fuel} ${searched ? 'It is the fastest path found, and airspace' : 'It came with the link, and a new search on this forecast may find a faster one. Airspace'} and other traffic are not considered.${shown.care ? '' : ' With the faster speed margin, bent paths went over their limit more often than the shortest ones in old forecasts, so the chance of no boom is probably a little lower than shown.'}`;
}
$('bend').onclick = async () => {
  if (!fresh) return;
  if (route.shortest) {
    bends = null;
    keepCompare = true;
    s.i = -1;
    const mine = ++job;
    settle(false);
    try { await track(mine); if (mine === job) await plan(mine); } catch (e) { if (mine === job) fail(e); }
    return;
  }
  const mine = job, alive = () => mine === job, wanted = choices();
  const held = document.activeElement === $('bend');
  $('bend').disabled = true;
  $('bend-say').textContent = 'Looking for a faster path. This can take up to half a minute.';
  try {
    // A slightly longer flight can need one more hour than the shortest.
    const more = Math.min(engine.times.length - 1, Math.ceil(route.points.at(-1).hour) + 1);
    await engine.loadAll(Array.from({ length: more - s.dep + 1 }, (_, k) => s.dep + k));
    const b = await engine.slow({ op: 'bend', ...question(), step_m: STEP }, alive);
    if (!b || !alive()) return;
    if (!b.bends) {
      $('bend-say').textContent = 'No path was found that saves a minute or more on this flight, so it stays on the shortest one.';
      $('bend').hidden = true;
      return;
    }
    bends = b.bends;
    bendsFor = wanted;
    searched = true;
    keepCompare = true;
    s.i = -1;
    const next = ++job;
    settle(false);
    await track(next);
    if (next === job) await plan(next);
  } catch (e) {
    if (!alive()) return;
    $('bend-say').textContent = `The search stopped. ${e.message}.`;
    console.warn(e);
  } finally {
    $('bend').disabled = !fresh;
    // A button that was off or hidden loses the keyboard, so give it back.
    if (held && document.activeElement === document.body) ($('bend').hidden || !fresh ? $('bend-say') : $('bend')).focus();
  }
};

/** Start above the biggest city on the way, or half way across the sea when most of the fast flying is there. */
function startPoint() {
  const fast = route.points.map((p, i) => ({ i, p })).filter(x => x.p.flown > 1), sea = fast.filter(x => x.p.open);
  if (sea.length > fast.length / 2) return sea[Math.floor(sea.length / 2)].i;
  let best = -1, at = Math.floor(route.points.length / 2);
  route.points.forEach((p, i) => {
    const c = cityNear(p.lat, p.lon);
    if (c?.over && c.people > best && i > 1 && i < route.points.length - 2) { best = c.people; at = i; }
  });
  return at;
}

function controls() {
  $('alt').max = Math.min(60e3, Math.floor(s.craft.ceiling_ft / 1e3) * 1e3);
  s.alt = Math.min(s.alt, +$('alt').max);
  $('dep').value = s.dep; $('alt').value = s.alt; $('signal').value = s.wave; $('care').value = s.care; $('land').value = s.land;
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
    const f = await engine.slow({ op: 'field', hour, heading, alt_ft: alt, signal_m: metres(), allowance: allowance(), step_m: STEP, near: map.near(), top_mach: shown.craft.top_mach, ...LANDS[shown.land] }, () => mine === looks);
    if (f) {
      map.drawField(f);
      map.drawLegend(`Planned Mach limit flying ${compass(heading)} at ${int(alt)} ft, ${utc(engine.times[hour])}`);
    }
  } catch (e) {
    map.drawLegend('The map colours could not be worked out.');
    console.warn(e);
  }
  looking = false;
  $('map').classList.toggle('busy', lookAgain);
  if (lookAgain) { lookAgain = false; look(); }
}

/** Share of the flight's distance where a test holds. */
const part = test => route.points.reduce((n, p, i) => n + (i && test(p) ? p.km - route.points[i - 1].km : 0), 0);
const miles = km => int(Math.round(km / NMI));
const landWords = km => km > 505 ? 'more than 270 nautical miles' : `${miles(km)} nautical miles`;
const overLand = p => p.land_km < 6;
/** Where the booms of the fast parts land, and what the law says about the parts over land. */
function boomWords() {
  const c = route.coast, open = part(p => p.open && p.flown > 1), empty = shown.land === 'empty';
  $('coast-say').textContent = open < 1 || !c.boom_km ? ''
    : `Over ${empty ? 'open sea and empty land' : 'open sea'} it flies as fast as the aircraft can, and the boom lands ${empty ? 'where almost nobody lives' : 'on the water'}. ` + (c.over_km > 0 ? `For ${miles(c.over_km)} nautical miles of the flight a boom could reach ${empty ? 'people' : 'land'}, so this plan needs a change of route or altitude.`
      : `Booms of 0.11 lb/ft² or more, the limit the FAA proposes, land up to ${miles(c.boom_km)} nautical miles from the aircraft. Where the page checked, every few miles near the coast, they stay at least ${miles(Math.floor(c.room_km))} nautical miles from ${empty ? 'the nearest town or village on our population map' : 'the nearest land'}. The aircraft itself comes within ${miles(c.from_km)} nautical miles while making one. ${empty ? '' : 'Concorde typically kept about 30. '}Weaker booms can go farther.`);
  const land = part(p => overLand(p) && p.flown > 1);
  $('law').textContent = land < 1 ? '' : `This plan is supersonic over land for ${miles(land)} nautical miles. The United States and Canada do not allow civil aircraft to do that today without special permission, even without a boom on the ground, and many other countries have similar bans. To see the flight without it, set “Over land” to “Stay below Mach 1”.`;
}

function drawTrip() {
  map.look(route.points, LANDS[shown.land].open);
  const [a, b] = ends(), names = `${a.city} to ${b.city}`;
  const gain = route.minutes_airliner - route.minutes, share = route.supersonic_share;
  const against = gain >= 1 ? `${span(gain)} faster than` : gain <= -1 ? `${span(-gain)} slower than` : 'about the same as';
  $('headline').textContent = `${names} in ${span(route.minutes)}, ${share < 0.005 ? 'all of it below the speed of sound' : `${against} an ordinary airliner`}`;
  const quick = route.points.filter(p => !p.open && p.planned > 1 && p.flown > 1).map(p => p.planned);
  const open = route.points.some(p => p.planned > 1), sea = part(p => p.open && p.flown > 1) / route.km;
  const what = share < 0.005 ? `${shown.craft.top_mach <= 1 ? 'This aircraft cannot fly faster than sound.' : open ? 'Some of the way has a planned limit above Mach 1, but no stretch at cruise altitude is long enough to be worth speeding up for.' : shown.land === 'slow' ? 'You chose to stay below Mach 1 over land, and no part of this route is far enough out at sea to go faster.' : 'No supersonic speed on this route is safely quiet at this time and altitude.'} It cruises at Mach ${Math.min(shown.craft.subsonic, shown.craft.top_mach).toFixed(2)}, ${against} an ordinary airliner.`
    : `It is supersonic for ${pct(share)} of the way, reaching ${mach(route.top_mach)}, and stays below the speed of sound for the rest.${sea > 0.005 && quick.length ? ` ${pct(sea)} of the way is at full speed over ${shown.land === 'empty' ? 'open sea or empty land' : 'open sea'}, and the other supersonic parts keep to the quiet limit.` : ''}`;
  const via = shown.stops.slice(1, -1).map(a => a.city), far = route.km / NMI, reach = shown.craft.range_nmi;
  const low = Math.min(...quick), high = Math.max(...quick);
  const range = quick.length ? ` The planned limit on ${sea > 0.005 ? 'the quiet parts' : 'those stretches'} ${down(low) === down(high) ? `is ${mach(low)}` : `runs from ${mach(low)} to ${down(high)}`}.` : '';
  $('detail').textContent = `${what}${range}${share < 0.005 || !quick.length ? '' : ` The chance that no boom reaches the ground ${sea > 0.005 ? 'from the quiet parts' : 'anywhere on the way'} is about ${Math.floor(quietChance() * 100)}%.`} The route is ${int(route.km / NMI)} nautical miles${via.length ? ` over ${via.length > 1 ? `${via.slice(0, -1).join(', ')} and ${via.at(-1)}` : via[0]}` : ''}${route.shortest ? ', bent to suit the weather' : via.length ? '' : ' on the shortest path'}. Times run from takeoff to landing, without taxi.${reach && far > reach ? ` That is farther than the ${int(reach)} nautical miles this aircraft can fly.` : ''}`;
  if (route.fuel && !(route.fuel.holds && route.fuel.enough)) $('detail').textContent += route.fuel.holds ? ' By our estimate it does not carry enough fuel for this flight.' : ` By our estimate its engines cannot hold these speeds at ${int(shown.alt)} ft. A lower altitude may work.`;
  flightWords();
  boomWords();
  const towns = [], end = route.points.length - 1;
  route.points.forEach((p, i) => {
    const c = cityNear(p.lat, p.lon);
    if (c?.over && c.people > 400 && i > 1 && i < end - 1 && !towns.some(t => t.name === c.name)) towns.push({ i, name: c.name });
  });
  chart.profile(route, s.i, [{ i: 0, name: a.city }, ...towns, { i: end, name: b.city }], pick);
  drawMap();
  chart.table(route, m => utcTime(+date(route.depart) + m * 6e4));
}

let returns = null; // where secondary booms land at the speed being tried
const drawMap = () => map.drawRoute(route, s.i, shown.stops, route.shortest && path?.shortest, returns, pick);

const short = c => c.name.replace(/ \(.*|,.*/, '');
/** The whole flight in a sentence, two charts and a table. */
function flightWords() {
  const by = Object.fromEntries(route.phases.map(p => [p.phase, p])), n = route.times_supersonic;
  const up = (by.takeoff?.minutes ?? 0) + (by.climb?.minutes ?? 0), end = (by.descent?.minutes ?? 0) + (by.landing?.minutes ?? 0);
  const peak = Math.max(...route.trace.map(t => t[2]));
  $('flight-say').textContent = `${shown.craft.id === 'custom' ? 'Your aircraft' : short(shown.craft)} climbs to ${int(Math.round(peak / 100) * 100)} ft in ${span(up)}, still below the speed of sound. ` +
    (n ? `It then speeds up in level flight and slows down again before the ${span(end)} descent${n > 1 ? `, going supersonic ${n} times` : ''}.` : `It never goes supersonic${peak < shown.alt - 100 ? ', and the route is too short to reach the chosen altitude' : ''}. The descent takes ${span(end)}.`) + ' These are estimates.';
  chart.flight(route, m => utcTime(+date(route.depart) + m * 6e4));
  chart.phases(route);
  fuelWords();
}

const LB = 2.204_623;
const pounds = kg => `${int(Math.round(kg * LB / 100) * 100)} lb`;
/** Fuel for the flight, and whether the engines can hold the planned speeds. */
function fuelWords() {
  const f = route.fuel, c = shown.craft, name = short(c);
  if (!f) {
    $('fuel-say').textContent = `There is no fuel estimate for ${c.id === 'custom' ? 'your own figures, because it needs weights, drag and engine data' : `the ${name}, because its weights, drag or engine figures are not published`}.`;
    $('fuel-note').textContent = '';
    return;
  }
  const height = `${int(shown.alt)} ft`, more = f.used_kg / f.subsonic_only_kg - 1, change = Math.round(Math.abs(more) * 100);
  const hold = !f.holds ? `The engines cannot hold these speeds at ${height}. For ${f.steady_short_min > 0.97 * f.steady_min ? 'all' : span(f.steady_short_min)} of the ${span(f.steady_min)} at cruise the drag is more than their full thrust${f.reheat ? ', even with reheat' : ''}. Lower down they make more thrust, so try a lower altitude.`
    : f.steady_reheat_min >= 1 ? `The engines can hold these speeds at ${height}, but only with reheat for ${span(f.steady_reheat_min)} of the ${span(f.steady_min)} at cruise. Reheat burns extra fuel in the exhaust and is loud.`
    : `The engines can hold these speeds at ${height}${f.reheat ? ' without reheat' : ''}.`;
  const climb = f.phases.filter(p => ['takeoff', 'climb', 'accelerate'].includes(p.phase)).reduce((n, p) => n + p.short_min, 0);
  const tank = f.enough ? `The flight uses about ${pounds(f.used_kg)} of fuel, taxiing included. With ${pounds(f.reserve_kg)} kept in reserve, that is ${pct(f.needed_kg / f.room_kg)} of what the aircraft can carry.`
    : `The flight needs about ${pounds(f.needed_kg)} of fuel with its reserve, and the aircraft can only carry ${pounds(f.room_kg)}. It would have to stop on the way.`;
  const near = Math.abs(f.needed_kg / f.room_kg - 1) < 0.05 ? ' That is too close to call with an estimate like this one.' : '';
  const slow = change < 1 ? 'about the same as' : `${change}% ${more > 0 ? 'more' : 'less'} than`;
  $('fuel-say').textContent = f.holds ? `${hold}${climb >= 3 ? ' It would climb and speed up more slowly than shown here.' : ''} ${tank}${near}${route.supersonic_share > 0.005 ? ` The flight itself burns ${slow} the same aircraft would use staying below the speed of sound.` : ''}` : hold;
  $('fuel-note').innerHTML = `${c.fuel_note} The published figures come from <a href="${c.fuel_source[1]}">${c.fuel_source[0]}</a>. <a href="#methods">How the fuel is worked out</a>`;
}

/** Mach taken off every limit because forecasts miss, more for later hours and for a safer whole route. */
const allowance = (care = s.care) => ({ base: MARGIN.base + care, per_hour: MARGIN.per_hour, age_h: (engine.times[0] - engine.run) / 36e5 });

/** The chance that no boom lands from the parts flown at the quiet limit, from old forecasts checked against the weather that followed. */
function quietChance() {
  const rows = RATES[shown.care].map(r => r.row), late = allowance().age_h;
  const at = (p, col) => { // straight lines between the hours tested, carried on past the last
    const h = Math.max(0, late + p.hour), k = h > rows[1][0] ? rows.length - 2 : 0, [x, y] = [rows[k], rows[k + 1]];
    return Math.max(0, x[col] + (y[col] - x[col]) * (h - x[0]) / (y[0] - x[0]));
  };
  const quiet = p => p.flown > 1 && !p.open, fast = route.points.findIndex(quiet);
  let sum = fast < 0 ? 0 : at(route.points[fast], 1);
  route.points.forEach((p, i) => { if (i && quiet(p)) sum += at(p, 2) * (p.km - route.points[i - 1].km) / 1000; });
  return Math.exp(-sum);
}

/** A Mach number to three decimals, rounded down. */
const fine = m => `Mach ${(Math.floor(m * 1000 + 1e-6) / 1000).toFixed(3)}`;

async function newPoint() {
  const p = route.points[s.i], mine = job;
  const got = await engine.answer({ op: 'spot', i: s.i, hour: p.hour, alt_ft: shown.alt, signal_m: metres(), heading: p.limit.heading });
  if (mine !== job || p !== route.points[s.i]) return;
  spot = got;
  place = cityNear(p.lat, p.lon);
  $('point-now').textContent = p.phase === 'supersonic' ? `The plan flies ${fine(p.flown)} here.`
    : `The plan is ${{ takeoff: 'climbing', climb: 'climbing', subsonic: 'below the speed of sound', accelerate: 'speeding up', slow: 'slowing down', descent: 'descending', landing: 'about to land' }[p.phase]} here, at Mach ${p.flown.toFixed(2)} and ${int(Math.round(p.altitude_ft / 100) * 100)} ft.${p.altitude_ft < shown.alt - 100 ? ` The rest of this section is for cruising at ${int(shown.alt)} ft.` : ''}`;
  const l = spot.limit, when = +date(route.depart) + p.minutes * 6e4;
  $('point-title').textContent = `${placeWords(place, p)} at ${utcTime(when)} UTC`;
  const calm = l.buffered > 1 ? `At the quiet limit it could fly ${fine(l.buffered)} here without a boom landing, if the forecast is right.` : 'No supersonic speed would be quiet here in this weather.';
  if (p.open) {
    $('point-limit').textContent = `Full speed is allowed here, up to ${fine(p.planned)}`;
    $('point-wind').textContent = shown.land === 'empty' ? 'Our population map shows almost nobody where the boom lands, so it is allowed here in this plan.' : `The nearest land is ${landWords(p.land_km)} away, and the boom lands on the water before it gets there.`;
    $('point-care').textContent = calm;
  } else if (p.planned == null && shown.land === 'slow') {
    $('point-limit').textContent = 'The plan stays below the speed of sound here';
    $('point-wind').textContent = `You chose to stay below Mach 1 over land${overLand(p) ? '' : `, and the coast is only ${landWords(p.land_km)} away`}.`;
    $('point-care').textContent = calm;
  } else if (l.buffered > 1) {
    const hold = p.planned, miss = p.limit.buffered - hold;
    $('point-limit').textContent = hold > 1 ? `The planned limit is ${fine(hold)}` : 'The plan stays below the speed of sound here';
    const kt = Math.floor(Math.max(1, hold) * 100 + 1e-6) / 100 * l.sound_speed_kt - l.headwind_kt, w = Math.abs(l.headwind_kt);
    $('point-wind').textContent = `${hold > 1 ? 'That' : 'Mach 1'} is ${int(kt)} knots over the ground. ` + (w < 5 ? 'There is almost no wind along the path.'
      : l.headwind_kt < 0 ? `${article(w)} ${int(w)} knot tailwind already carries the aircraft, which leaves less room to go faster.`
        : `${article(w)} ${int(w)} knot headwind slows it over the ground, which allows a higher Mach number.`);
    const ahead = Math.max(0, (when - engine.run) / 36e5);
    $('point-care').textContent = `With a perfect forecast the quiet limit would be ${fine(l.buffered)}. This is ${int(ahead)} hours into the forecast, and in 95% of checks against weather balloons a limit that far ahead was at most ${(miss - shown.care).toFixed(3)} Mach too fast. ${hold > 1 ? 'The plan takes that off' : 'Taking that off'}${shown.care ? ` and another ${shown.care} for the whole route` : ''}${hold > 1 ? '' : ' leaves no room for a supersonic speed'}. With no safety margin above the ground at all, the edge is ${fine(l.offtrack)}.`;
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
  const top = p.open ? Math.max(1.5, shown.craft.top_mach) : 1.5;
  $('mach').max = top;
  const m = Math.min(top, Math.max(1.001, s.mach ?? Math.floor((p.planned ?? 1) * 1000 + 1e-6) / 1000));
  const ray = await engine.answer({ op: 'ray', i: s.i, hour: p.hour, alt_ft: shown.alt, signal_m: metres(), heading: l.heading, mach: m });
  if (here !== spot) return;
  $('mach').value = m;
  $('mach-out').value = fine(m);
  $('mach-reset').disabled = s.mach == null;
  const sea = p.land_km > 4, who = place?.over ? place.name : sea ? 'the water' : 'the ground';
  let words;
  if (p.open && (ray.reaches_ground || m > l.offtrack)) words = shown.land === 'empty' ? 'The boom reaches the ground here, where almost nobody lives.' : `The boom reaches the water here, ${landWords(p.land_km)} from the nearest land.`;
  else if (ray.reaches_ground) words = `Too fast. At this speed the boom reaches ${who}.`;
  else if (m > l.offtrack) words = 'Too fast. Straight ahead the boom turns back, but off to one side it reaches the ground.';
  else {
    const up = feet(ray.caustic_m - spot.ground_m);
    words = l.buffered && m <= l.buffered + 1e-9 ? `Quiet. The boom bends back up ${up} ft above ${who}, so no boom lands. A faint rumble may still carry down.`
      : `Too close. The boom turns back only ${up} ft up. A small change in the wind could bring it down.`;
  }
  $('sky-say').textContent = words;
  $('boom-say').textContent = pressureWords(ray.boom);
  beyond(p, l.heading, m, ray.reaches_ground);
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

const beyondAsk = (i, hour, heading, m) => ({ op: 'beyond', i, hour, heading, mach: m, alt_ft: shown.alt, signal_m: metres(), low: !engine.manifest.upper });
const psf = x => x < 0.01 ? 'under 0.01' : `about ${x.toFixed(2)}`;
let beyondJob = 0;
/** The rumble and the secondary booms at the speed being tried, worked out in the background. */
async function beyond(p, heading, m, lands) {
  const mine = ++beyondJob, alive = () => mine === beyondJob && fresh;
  if (returns) { returns = null; drawMap(); }
  $('beyond-say').textContent = 'Working out the rumble and any secondary boom.';
  await new Promise(ok => setTimeout(ok, 300)); // a moving slider asks once
  if (!alive()) return;
  try {
    const b = await engine.slow(beyondAsk(s.i, p.hour, heading, m), alive);
    if (!b || !alive()) return;
    $('beyond-say').textContent = `${lands ? '' : rumbleWords(b.rumble)}${returnWords(b.secondary)}`;
    returns = (b.secondary ?? []).flatMap(x => x.points);
    if (returns.length) drawMap(); else returns = null;
  } catch (e) {
    if (alive()) $('beyond-say').textContent = `The rumble and secondary booms could not be worked out. ${e.message}.`;
  }
}
/** Lowest and highest rumble measured under fighters, by the room below the turn over the safety margin. */
const measured = r => r < 1 ? [0.03, 0.35] : r < 2 ? [0.03, 0.21] : [0, 0.10];
const range = ([a, b]) => a ? `${a.toFixed(2)} to ${b.toFixed(2)}` : `up to ${b.toFixed(2)}`;
/** What flight tests measured with the same room, then the theory. */
function rumbleWords(r) {
  if (!r) return '';
  const seen = r.buffers == null ? '' : `Fighters flown with this much room left ${range(measured(r.buffers))} lb/ft² of rumble on the ground in flight tests. `;
  return `${seen}Theory gives ${psf(r.psf)} here${r.buffers >= 1 ? ', and it reads too low this far below the turning height' : ''}. The FAA proposes to allow 0.11. `;
}
function returnWords(list) {
  if (!list) return 'This forecast has no upper air, so secondary booms could not be checked.';
  if (!list.length) return 'No secondary boom comes back down within about 500 miles.';
  const top = list.reduce((a, b) => b.psf > a.psf ? b : a), first = Math.min(...list.map(x => x.near_km));
  return `Secondary booms also come back down, the nearest ${int(Math.round(first / 16.09344) * 10)} miles away. The strongest lands about ${Math.round(top.minutes)} minutes later at ${top.psf < 0.01 ? 'under 0.01' : `roughly ${top.psf.toFixed(top.psf < 0.15 ? 2 : 1)}`} lb/ft², after turning back at ${int(Math.round(top.peak_m * 3.28084 / 5000) * 5000)} ft${top.peak_m < 25000 ? ', where the jet stream bent it down' : ''}. The orange dots on the map show where they land. This is a rough estimate.`;
}

/** Secondary booms can come down much farther away than the first one, so see whether any reach land. */
async function shoreCheck(sea, alive) {
  const out = $('beyond-route'), n = Math.min(8, sea.length), empty = shown.land === 'empty', far = empty ? engine.people : engine.land;
  out.textContent = 'Checking whether secondary booms from the full speed parts reach land.';
  let hit = 0, top = 0;
  try {
    for (let k = 0; k < n; k++) {
      const p = sea[n === 1 ? 0 : Math.round(k * (sea.length - 1) / (n - 1))]; // both ends are nearest the coast
      const b = await engine.slow(beyondAsk(p.i, p.hour, p.limit.heading, p.flown), alive);
      if (!b || !alive()) return;
      if (!b.secondary) { out.textContent = 'Secondary booms could not be checked, because this forecast has no upper air.'; return; }
      const ashore = b.secondary.filter(x => x.points.some(([lat, lon]) => map.away(far, lat, lon) < 2));
      if (ashore.length) { hit++; top = Math.max(top, ...ashore.map(x => x.psf)); }
    }
    const who = empty ? 'places where people live' : 'land';
    out.textContent = `Fainter secondary booms can come back down hundreds of miles away. At the ${n > 1 ? `${n} places` : 'one place'} checked on the full speed parts, ${hit ? `${hit === 1 ? 'one sends a secondary boom' : `${hit} send secondary booms`} to ${who}, at roughly ${top < 0.01 ? 'under 0.01' : top.toFixed(2)} lb/ft² at the strongest. The FAA proposes to allow 0.11` : `no secondary boom reaches ${who}`}. They do not change this plan. The FAA proposal counts them as well as the first boom${hit && top > 0.11 ? ', so under that rule this flight might have to slow down farther out' : ''}.`;
  } catch (e) { if (alive()) out.textContent = `Secondary booms could not be checked. ${e.message}.`; }
}

let routeJob = 0;
const PLACES = 12;
/** The same two checks at places along the supersonic part of the flight. */
async function beyondRoute() {
  const mine = ++routeJob, alive = () => mine === routeJob && fresh, out = $('beyond-route');
  const all = route.points.map((p, i) => ({ ...p, i })).filter(p => p.flown > 1.001), fast = all.filter(p => !p.open), sea = all.filter(p => p.open);
  out.textContent = '';
  if (sea.length) await shoreCheck(sea, alive);
  if (!fast.length || !alive()) return;
  const before = out.textContent && `${out.textContent} `;
  const n = Math.min(PLACES, fast.length), places = Array.from({ length: n }, (_, k) => fast[Math.floor((k + 0.5) * fast.length / n)]);
  out.textContent = `${before}Checking the ${sea.length ? 'quiet parts' : 'flight'} for rumble and secondary booms.`;
  let loud = 0, back = 0, over = 0, room = Infinity, high = true;
  try {
    for (const p of places) {
      const b = await engine.slow(beyondAsk(p.i, p.hour, p.limit.heading, p.flown), alive);
      if (!b || !alive()) return;
      loud = Math.max(loud, b.rumble?.psf ?? 0);
      room = Math.min(room, b.rumble?.buffers ?? Infinity);
      high &&= !!b.secondary;
      const most = Math.max(0, ...(b.secondary ?? []).map(x => x.psf));
      if (most) back++;
      if (most > 0.11 || b.rumble?.psf > 0.11) over++;
    }
    const where = n > 1 ? `the ${n} places checked along the ${sea.length ? 'quiet' : 'supersonic'} part` : `the one place checked on the ${sea.length ? 'quiet' : 'supersonic'} part`;
    const above = !high ? 'secondary booms could not be checked, because this forecast has no upper air' : back ? n > 1 ? `a secondary boom comes back down from ${back} of them` : 'a secondary boom comes back down' : 'no secondary boom comes back down';
    const under = room < Infinity ? ` Where the boom turns back closest to the ground, fighters with the same room left ${range(measured(room))} lb/ft² of rumble in flight tests.` : '';
    out.textContent = `${before}At ${where}, ${above}.${under} Theory gives ${loud < 0.01 ? 'under 0.01' : `at most ${loud.toFixed(2)}`} for the rumble. The FAA proposes to allow 0.11.${over ? ` ${n > 1 ? `At ${over} of these places an` : 'An'} estimate is above that.` : ''}`;
  } catch (e) { if (alive()) out.textContent = `Rumble and secondary booms could not be checked. ${e.message}.`; }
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
  returns = null;
  drawTrip();
  newPoint().catch(fail);
}

// The comparison of departures and altitudes.
function departures() {
  const n = +$('dep').max + 1, every = Math.max(1, Math.ceil(n / 16));
  return { every, list: Array.from({ length: Math.ceil(n / every) }, (_, k) => k * every) };
}
let compareJob = 0;
const heights = () => {
  const list = ALTITUDES.filter(a => a <= s.craft.ceiling_ft);
  return list.length ? list : [Math.floor(s.craft.ceiling_ft / 1000) * 1000];
};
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
  $('compare-say').textContent = `Minutes saved from takeoff to landing against an ordinary airliner, both on the shortest path, for a departure every ${every === 1 ? 'hour' : `${every} hours`} the forecast covers. Select one to see that flight.${s.craft.fuel ? ' Crossed out means the engines cannot hold the speed or the fuel does not last.' : ''}`;
  try {
    for (const k of list) {
      $('compare-status').textContent = `Working out departure ${cols.length + 1} of ${list.length}`;
      const a = await engine.slow({ op: 'compare', hour: k, altitudes: heights(), signal_m: metres(), allowance: allowance(), step_m: STEP, craft: planes.whole(s.craft), fields_ft: fields(s.stops), ...LANDS[s.land] }, alive);
      if (!a || !alive()) return;
      cols.push({ k, rows: a.rows });
      drawCompare(cols);
    }
    const all = cols.flatMap(c => c.rows.filter(r => r.minutes != null && r.holds !== false && r.enough !== false).map(r => ({ ...r, k: c.k, gain: r.minutes_airliner - r.minutes })));
    const best = all.reduce((x, y) => y.gain > x.gain ? y : x, all[0]);
    $('compare-status').textContent = best ? `The best of these leaves ${utc(engine.times[best.k])} at ${int(best.alt_ft)} ft and ${best.gain >= 1 ? `saves ${span(best.gain)}` : best.gain > -1 ? 'takes about as long as an ordinary airliner' : `takes ${span(-best.gain)} longer than an ordinary airliner`}.` : all.length || !cols.some(c => c.rows.some(r => r.minutes != null)) ? 'None of these flights fits inside the forecast.' : 'This aircraft cannot fly any of these with its engines and fuel.';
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
    const gain = Math.round(x.minutes_airliner - x.minutes), shade = SHADES.findLastIndex(v => gain >= v);
    const on = c.k === s.dep && x.alt_ft === s.alt;
    const words = gain < 0 ? `${-gain} minutes longer` : `${gain} minutes saved`;
    const no = x.holds === false ? 'the engines cannot hold the speed' : x.enough === false ? 'the fuel does not last' : '';
    return `<td><button type="button" class="${no ? 'no' : `g${shade}`}" data-at="${c.k},${x.alt_ft}" aria-pressed="${on}" aria-label="${words} leaving ${when} at ${int(x.alt_ft)} feet${no && `, but ${no}`}" title="${words}, supersonic for ${pct(x.supersonic_share)} of the way${no && `, but ${no}`}">${gain}</button></td>`;
  };
  $('grid').innerHTML = `<table class="cells"><thead><tr><th scope="col" rowspan="2">Altitude, ft</th>${days.map(d => `<th scope="colgroup" colspan="${d.n}">${d.d}</th>`).join('')}</tr><tr>${cols.map(c => `<th scope="col">${utcTime(engine.times[c.k])}</th>`).join('')}</tr></thead><tbody>${cols[0].rows.map(x => x.alt_ft).map((a, r) => `<tr><th scope="row">${int(a)}</th>${cols.map(c => cell(c, r)).join('')}</tr>`).join('')}</tbody></table>`;
  if (focus) $('grid').querySelector(`[data-at="${focus}"]`)?.focus({ preventScroll: true });
}
$('grid').onclick = e => {
  const b = e.target.closest('button');
  if (!b) return;
  [s.dep, s.alt] = b.dataset.at.split(',').map(Number);
  $('grid').querySelectorAll('button').forEach(x => x.setAttribute('aria-pressed', x === b));
  keepCompare = true;
  moved = false;
  plan();
  $('headline').scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
};

// Taking the answer away.
function save(name, type, text) {
  const a = Object.assign(document.createElement('a'), { href: URL.createObjectURL(new Blob([text], { type })), download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1e4);
}
const fuelLb = kg => route.fuel.holds ? Math.round(kg * LB) : null;
const fileName = end => `boom-planner-${shown.stops.map(a => a.code).join('-')}-${iso(engine.times[shown.dep]).replace(':', '')}Z-${shown.alt}ft.${end}`;
const about = () => ({
  notice: 'For research and planning studies only. Not for operational flight planning or navigation.',
  forecast_model: engine.manifest.model, forecast_run_utc: iso(engine.run), planner_version: BUILT,
  airports: shown.stops.map(a => a.code), departure_utc: iso(engine.times[shown.dep]),
  altitude_ft: shown.alt, pressure_wave_length_ft: shown.wave, mach_taken_off_at_forecast_start: +allowance(shown.care).base.toFixed(4), mach_taken_off_per_hour: MARGIN.per_hour,
  over_land: { quiet: 'quiet limit', slow: 'below Mach 1', empty: 'quiet limit, and full speed over empty land' }[shown.land],
  path: shown.bends ? 'bent to suit the weather' : 'shortest', turning_points: shown.bends?.flat().map(p => p.join('/')),
  aircraft: shown.craft.name, ...Object.fromEntries(Object.entries(planes.figures(shown.craft)).map(([k, v]) => [`aircraft_${k}`, v])),
});
const legs = () => route.points.map(p => ({
  distance_nmi: +(p.km / NMI).toFixed(1), time_utc: iso(+date(route.depart) + p.minutes * 6e4), latitude: +p.lat.toFixed(4), longitude: +p.lon.toFixed(4),
  track_deg: +p.track.toFixed(1), ground_ft: Math.round(p.ground_m * 3.28084),
  planned_limit_mach_at_cruise_altitude: p.planned > 1 ? +(Math.floor(p.planned * 1000) / 1000).toFixed(3) : null,
  quiet_limit_mach_if_the_forecast_is_right: p.limit.buffered > 1 ? +(Math.floor(p.limit.buffered * 1000) / 1000).toFixed(3) : null,
  edge_without_margin_mach: p.limit.offtrack > 1 ? +(Math.floor(p.limit.offtrack * 1000) / 1000).toFixed(3) : null,
  full_speed_allowed: p.open, distance_to_land_nmi: p.land_km > 505 ? null : +(p.land_km / NMI).toFixed(0),
  phase: p.phase, altitude_ft: Math.round(p.altitude_ft), mach_flown: +(Math.floor(p.flown * 1000 + 1e-6) / 1000).toFixed(3), ground_speed_kt: Math.round(p.ground_speed_kt), headwind_kt: Math.round(p.limit.headwind_kt),
}));
$('csv').onclick = () => {
  const rows = legs(), cell = v => /[",\n]/.test(v ?? '') ? `"${String(v).replaceAll('"', '""')}"` : v ?? '';
  const head = Object.entries(about()).filter(([, v]) => v !== undefined).map(([k, v]) => `# ${k}: ${Array.isArray(v) ? v.join(' ') : v}`);
  save(fileName('csv'), 'text/csv', [...head, Object.keys(rows[0]).join(','), ...rows.map(r => Object.values(r).map(cell).join(','))].join('\r\n') + '\r\n');
};
$('json').onclick = () => save(fileName('json'), 'application/json', JSON.stringify({
  ...about(), distance_nmi: +(route.km / NMI).toFixed(1), takeoff_to_landing_minutes: +route.minutes.toFixed(1),
  ordinary_airliner_minutes: +route.minutes_airliner.toFixed(1), supersonic_share: +route.supersonic_share.toFixed(3), chance_no_boom_lands_from_quiet_parts: Math.floor(quietChance() * 100) / 100,
  fuel_estimate: route.fuel && { engines_can_hold_the_speeds: route.fuel.holds, enough_fuel: route.fuel.holds ? route.fuel.enough : null,
    fuel_used_lb: fuelLb(route.fuel.used_kg), reserve_lb: fuelLb(route.fuel.reserve_kg), most_fuel_lb: fuelLb(route.fuel.room_kg) },
  phases: route.phases.map(p => ({ phase: p.phase, minutes: +p.minutes.toFixed(1), distance_nmi: +(p.km / NMI).toFixed(1) })), points: legs(),
}, null, 1));
/** For browsers that refuse the clipboard to this page. */
function copyOldWay(text) {
  const box = Object.assign(document.createElement('textarea'), { value: text, readOnly: true });
  box.style.cssText = 'position:fixed;opacity:0';
  document.body.append(box);
  box.select();
  let ok = false;
  try { ok = document.execCommand('copy'); } catch { /* the button says what to do */ }
  box.remove();
  $('link').focus();
  return ok;
}
$('link').onclick = async () => {
  remember();
  let words = 'Link copied';
  try { await navigator.clipboard.writeText(location.href); } catch { if (!copyOldWay(location.href)) words = 'Copy the address bar'; }
  $('link').textContent = words;
  setTimeout(() => { $('link').textContent = 'Copy link'; }, 2500);
};
$('print').onclick = () => print();

// The address holds the plan, so a link brings it back.
let planHash = '#plan';
const OTHERS = { '#methods': 'Methods and limits', '#evidence': 'Studies and checks' };
function remember() {
  const q = new URLSearchParams({ route: shown.stops.map(a => a.code).join('-'), leave: iso(engine.times[shown.dep]), alt: shown.alt, wave: shown.wave, margin: shown.care ? 'route' : 'place', land: shown.land, craft: planes.toLink(shown.craft), ...(shown.bends && { bends: shown.bends.map(l => l.map(p => p.join(',')).join('_')).join('*') }) });
  planHash = `#${q}`.replaceAll('%3A', ':').replaceAll('%2C', ',');
  document.querySelectorAll('[data-page=plan], a.name').forEach(a => { a.href = planHash; });
  if (!OTHERS[location.hash]) try { history.replaceState(null, '', planHash); } catch { /* not allowed in some viewers */ }
}
/** Takes a plan from the address. Says so when its time is gone. */
function recall() {
  const q = new URLSearchParams(location.hash.slice(1));
  let note = '';
  const stops = (q.get('route') || '').split('-').map(airport);
  if (stops.length > 1 && stops.length < MOST + 3 && stops.every(Boolean) && stops.every((a, i) => !i || a !== stops[i - 1])) s.stops = stops;
  else if (q.get('route')) note = 'The route in this link could not be read. ';
  const within = (k, lo, hi, step) => { const v = +q.get(k); return v >= lo && v <= hi ? Math.round(v / step) * step : null; };
  s.alt = within('alt', 30e3, 60e3, 1000) ?? s.alt;
  if (q.get('craft')) {
    const c = planes.fromLink(q.get('craft'));
    if (c) s.craft = c; else note += 'The aircraft in this link could not be read. ';
    showCraft(s.craft);
  }
  s.wave = within('wave', 100, 500, 10) ?? s.wave;
  if (q.get('margin') === 'place') s.care = 0;
  if (q.get('margin') === 'route') s.care = 0.015;
  if (LANDS[q.get('land')]) s.land = q.get('land');
  s.dep = Math.max(0, engine.times.findIndex(t => t >= Date.now() - 18e5));
  if (saved) s.dep = Math.min(6, engine.times.length - 1);
  if (q.get('leave')) {
    const k = engine.times.indexOf(Date.parse(q.get('leave') + 'Z'));
    if (k >= 0) s.dep = k; else note += 'The departure in this link is outside the current forecast, so another time is shown.';
  }
  bends = null;
  searched = false;
  if (q.get('bends') && !note) {
    bends = q.get('bends').split('*').map(l => l ? l.split('_').map(p => p.split(',').map(Number)) : []);
    bendsFor = choices();
    if (bends.length !== s.stops.length - 1 || !bends.flat().every(p => p.length === 2 && p.every(Number.isFinite))) { bends = null; note = 'The turning points in this link could not be read, so the shortest path is shown.'; }
  }
  return note;
}
function page() {
  const other = OTHERS[location.hash], now = other ? location.hash.slice(1) : 'plan';
  for (const id of ['plan', 'methods', 'evidence']) $(id).hidden = id !== now;
  document.title = other ? `${other}, Boom planner` : 'Boom planner';
  document.querySelectorAll('[data-page]').forEach(a => { if (a.dataset.page === now) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current'); });
  if (now === 'evidence') evidence.show();
  if (now === 'plan' && spot) redraw();
}
addEventListener('hashchange', () => {
  page();
  scrollTo(0, 0);
  if (OTHERS[location.hash] || location.hash === planHash || !engine.times) return;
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
const showCraft = planes.setup(c => {
  s.craft = c;
  showCraft(c);
  if (path) fitDeparture(); // a slower aircraft needs more of the forecast
  plan();
});
showCraft(s.craft);
$('ready').innerHTML = '<option value="">a ready-made route</option>' + readyRoutes();
$('ready').onchange = e => {
  if (!e.target.value) return;
  s.stops = e.target.value.split('-').map(airport);
  writeStops();
  newPath();
};
$('add-stop').onclick = () => addVia().focus();
function readForm() {
  const stops = readStops();
  if (!stops) return;
  s.stops = stops;
  writeStops();
  newPath();
}
$('from').onchange = $('to').onchange = readForm;
$('swap').onclick = () => {
  const boxes = [$('from'), ...$('vias').querySelectorAll('input'), $('to')], words = boxes.map(b => b.value).reverse();
  boxes.forEach((b, i) => { b.value = words[i]; });
  readForm();
};
$('dep').oninput = e => { moved = false; s.dep = +e.target.value; controls(); later(() => plan()); };
$('alt').oninput = e => { s.alt = +e.target.value; controls(); later(() => plan()); };
$('signal').oninput = e => { s.wave = +e.target.value; controls(); later(() => plan()); };
$('care').onchange = e => { s.care = +e.target.value; controls(); later(() => plan()); };
$('land').onchange = e => { s.land = e.target.value; plan(); };
$('heading').onchange = e => { s.heading = e.target.value; look(); };
$('mach').oninput = e => { s.mach = +e.target.value; later(() => tryMach().catch(fail)); };
$('mach-reset').onclick = () => { s.mach = null; tryMach().catch(fail); $('mach').focus(); };
$('compare-go').onclick = () => { if (path) compare(); };

function redraw() { if (s.i < 0) return; drawTrip(); drawWhy(); tryMach().catch(fail); }
let wide = innerWidth;
addEventListener('resize', () => {
  if (innerWidth === wide) return;
  if (!$('evidence').hidden) { wide = innerWidth; later(evidence.show); }
  if (!spot || $('plan').hidden) return;
  wide = innerWidth;
  later(redraw);
});

$('trust-say').textContent = `The physics was checked against NASA flight tests and balloon measurements. Weather forecasts miss. In 95% of checks a day ahead, the limit was at most ${(MARGIN.base + MARGIN.per_hour * 24).toFixed(3)} Mach too fast. Every planned speed has at least that taken off.`;
map.drawLegend('Planned Mach limit');
writeStops();
page();
try {
  await engine.start();
  map.start({ land: engine.land, people: engine.people });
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
