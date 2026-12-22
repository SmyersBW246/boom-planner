// The planner page. The built site must answer exactly like the native
// program on the saved forecast, and its data and links must hold together.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { build } from 'esbuild';
import { fit } from '../web/view.js';
import { wrap } from '../web/wasm.js';

const dir = 'data/sample/national', out = 'dist/web';
const json = p => JSON.parse(fs.readFileSync(p, 'utf8'));
const built = name => fs.readFileSync(`${out}/a/${fs.readdirSync(`${out}/a`).find(f => f.startsWith(name))}`);
const page = fs.readFileSync(`${out}/index.html`, 'utf8');

// 1. The page's physics against the native program.
const physics = await wrap(built('physics'));
const { hours, upper } = json(`${dir}/manifest.json`);
physics.add(0, fs.readFileSync('web/data/terrain.bin')); // this sample covers the lower 48 states
physics.ask({ op: 'forecast', first: Date.parse(hours[0].time + 'Z') / 1000, count: hours.length });
physics.add(2, gunzipSync(fs.readFileSync(`${dir}/${upper.file}`)));
for (const h of hours) physics.add(1, gunzipSync(fs.readFileSync(`${dir}/${h.file}`)));

const airports = json('web/data/airports.json'), at = code => airports.find(a => a[0] === code).slice(4, 6);
const base = { hour: 0, alt_ft: 45000, signal_m: 91.4 };
const planes = json('web/data/aircraft.json'), figures = ({ top_mach, subsonic, ceiling_ft, takeoff_kt, landing_kt, climb_fpm }) => ({ top_mach, subsonic, ceiling_ft, takeoff_kt, landing_kt, climb_fpm });
const craft = { ...figures(planes[0]), fuel: planes[0].fuel };
assert.ok(craft.fuel);
const questions = [
  { op: 'path', stops: [at('DEN'), at('ORD'), at('JFK')] },
  { op: 'route', ...base, reverse: false },
  { op: 'flight', ...base, allowance: { base: 0.02, per_hour: 0.0002, age_h: 5 }, craft, fields_ft: [5434, 13] },
  { op: 'spot', i: 20, ...base, heading: 80 },
  { op: 'ray', i: 20, ...base, heading: 80, mach: 1.03 },
  { op: 'ray', i: 20, ...base, heading: 80, mach: 1.3 },
  { op: 'beyond', i: 20, ...base, heading: 80, mach: 1.03 },
  { op: 'beyond', i: 20, ...base, heading: 80, mach: 1.3 },
  { op: 'field', ...base, heading: 80, step_m: 100 },
  { op: 'compare', hour: 0, altitudes: [35000, 60000], signal_m: 91.4, step_m: 100, craft, fields_ft: [5434, 13] },
  { op: 'path', stops: [at('DEN'), at('JFK')], bends: [[[41.6, -97.2], [42.3, -88.1]]] },
  { op: 'flight', ...base, craft, fields_ft: [5434, 13] },
  { op: 'path', stops: [at('ORD'), at('DEN')] },
  { op: 'bend', ...base, step_m: 100, craft, fields_ft: [672, 5434] },
  { op: 'path', stops: [at('SEA'), at('SFO')] },
  { op: 'route', ...base, hour: 1, alt_ft: 55000, reverse: true },
];
const bin = `target/release/boom-ingest${process.platform === 'win32' ? '.exe' : ''}`;
const native = (dir, questions) => execFileSync(bin, ['ask', dir, ...questions.map(q => JSON.stringify(q))], { maxBuffer: 1e8 }).toString().trim().split('\n').map(JSON.parse);
function same(a, b, where) {
  if (typeof a === 'number' && typeof b === 'number') assert.ok(Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(a)), `${where}: ${a} and ${b}`);
  else if (a && typeof a === 'object') {
    assert.deepEqual(Object.keys(a), Object.keys(b), where);
    for (const k in a) same(a[k], b[k], `${where}.${k}`);
  } else assert.equal(a, b, where);
}
function agree(physics, dir, questions) {
  const theirs = native(dir, questions);
  return questions.map((q, i) => {
    const mine = physics.ask(q);
    assert.ok(!('need' in mine) && !theirs[i].error, `${q.op} was not answered: ${theirs[i].error}`);
    same(mine, theirs[i], `${dir} ${i} ${q.op}`);
    return mine;
  });
}
agree(physics, dir, questions);
assert.throws(() => physics.ask({ op: 'path', stops: [at('SEA'), at('MIA')] }) && physics.ask({ op: 'route', ...base, hour: 3, reverse: false }), /does not reach this time/);
for (const bad of [{}, { op: 'nope' }, { op: 'path', stops: [[0, 0], [1, 1]] }, { op: 'path', stops: [at('DEN')] }, { op: 'route', ...base, alt_ft: 1e9 }]) {
  assert.throws(() => physics.ask(bad), Error, JSON.stringify(bad));
}
assert.throws(() => physics.add(1, new Uint8Array(50)));
assert.throws(() => physics.add(2, new Uint8Array(50)));

// The same for the world forecast, where one has been downloaded: a flight over the
// ocean, one across the dateline, and what each choice for land does.
const world = 'data/world', haveWorld = fs.existsSync(`${world}/manifest.json`);
if (haveWorld) {
  const m = json(`${world}/manifest.json`), w = await wrap(built('physics'));
  const first = Date.parse(m.hours[0].time + 'Z') / 1000, count = (Date.parse(m.hours.at(-1).time + 'Z') / 1000 - first) / 3600 + 1;
  for (const [k, n] of [[0, 'terrain'], [3, 'land'], [4, 'people']]) w.add(k, built(n));
  w.ask({ op: 'forecast', first, count, every: m.every });
  const ocean = { hour: 2, alt_ft: 38000, signal_m: 91.4, open: 'sea' }, jet = figures(planes.find(p => p.id === 'overture')), fields_ft = [13, 83];
  const lhr = [at('JFK'), at('LHR')], route = { op: 'path', stops: lhr };
  // The page asks for the path before any weather has arrived.
  assert.ok(w.ask(route).km > 5000);
  assert.ok('need' in w.ask({ op: 'flight', ...ocean, craft: jet, fields_ft }));
  w.add(2, gunzipSync(fs.readFileSync(`${world}/${m.upper.file}`)));
  for (const h of m.hours) w.add(1, gunzipSync(fs.readFileSync(`${world}/${h.file}`)));
  const [, quiet, , slow, pacific, , over] = agree(w, world, [
    route, { op: 'flight', ...ocean, craft: jet, fields_ft }, { op: 'field', ...ocean, heading: 80, step_m: 200 },
    { op: 'flight', ...ocean, land: 'slow', craft: jet, fields_ft },
    { op: 'path', stops: [at('HND'), at('SFO')] }, { op: 'flight', ...ocean, craft: jet, fields_ft },
    { op: 'flight', ...ocean, craft: jet, fields_ft: [21, 13] },
  ]);
  assert.ok(Math.abs(quiet.top_mach - 1.7) < 1e-6 && quiet.minutes < slow.minutes, 'full speed over the ocean');
  assert.ok(pacific.km > 8000 && pacific.km < 8500, 'the short way across the dateline');
  assert.ok(over.top_mach > 1.69);
}

// 2. Airports: unique codes, on the map, and found by code, label and name.
const bundle = async (entry, data) => {
  const r = await build({ entryPoints: [entry], bundle: true, write: false, format: 'esm', plugins: [{ name: 'data', setup(b) {
    b.onResolve({ filter: /^data$/ }, () => ({ path: 'data', namespace: 'v' }));
    b.onLoad({ filter: /.*/, namespace: 'v' }, () => ({ contents: Object.entries(data).map(([k, v]) => `export const ${k}=${JSON.stringify(v)};`).join('') }));
  } }] });
  return import('data:text/javascript;base64,' + Buffer.from(r.outputFiles[0].text).toString('base64'));
};
const WORLD = json('web/data/world.json');
const ROUTES = json('web/data/routes.json');
const places = await bundle('web/places.js', { WORLD, AIRPORTS: airports, ROUTES });
assert.equal(new Set(airports.map(a => a[0])).size, airports.length);
for (const [code, , , , lat, lon] of airports) {
  assert.ok(Math.abs(lat) < 85 && Math.abs(lon) <= 180, code);
  assert.equal(places.find(code.toLowerCase()).code, code);
  assert.equal(places.find(places.airport(code).label).code, code);
}
assert.throws(() => places.find('QQQ'), /No airport/);
assert.throws(() => places.find(''), /Enter/);

// Ready-made routes use known airports, and every aircraft can be flown and linked to.
for (const code of ROUTES.flatMap(r => r[1]).flatMap(r => r.split('-'))) assert.ok(places.airport(code), code);
assert.ok(!places.readyRoutes().includes('undefined'));
physics.ask(questions[0]);
const craftPage = await bundle('web/aircraft.js', { AIRCRAFT: planes, WORLD, AIRPORTS: airports, ROUTES });
for (const p of planes) {
  assert.ok(!p.fuel || (p.fuel_note && p.fuel_source[1].startsWith('https://')), `${p.id} has fuel figures without a source`);
  const f = physics.ask({ op: 'flight', ...base, craft: craftPage.whole(p), fields_ft: [5434, 13] });
  assert.equal(!!f.fuel, !!p.fuel, p.id);
  if (f.fuel) assert.ok(f.fuel.phases.reduce((n, x) => n + x.kg, 0) < f.fuel.used_kg && f.fuel.needed_kg > f.fuel.used_kg, p.id);
  assert.ok(f.top_mach <= p.top_mach && f.minutes > 60, p.id);
  assert.ok(p.assumed.every(k => k in figures(p)) && p.source[1].startsWith('https://'), p.id);
  assert.deepEqual(craftPage.fromLink(craftPage.toLink(p)), p);
}
const own = { ...craftPage.custom(planes[1]), top_mach: 1.55 };
assert.deepEqual(craftPage.fromLink(craftPage.toLink(own)), own);
for (const bad of ['nope', 'custom', 'custom,1,2', 'custom,9,0.9,60000,4000,200,160', 'custom,1.7,,60000,4000,200,160']) assert.equal(craftPage.fromLink(bad), null, bad);

// 3. The map's projection can be undone, which places every forecast colour, and
// each ready-made route fits on its map, also across the dateline.
const [W, H] = [975, 610];
for (const code of ROUTES.flatMap(r => r[1])) {
  const stops = code.split('-').map(at), g = fit(stops, W, H);
  for (const [lat, lon] of stops) {
    const [x, y] = g.project(lat, lon), back = g.unproject(x, y);
    assert.ok(x > 0 && x < W && y > 0 && y < H, `${code} leaves the map`);
    assert.ok(Math.abs(back[0] - lat) < 1e-6 && Math.abs((back[1] - lon + 540) % 360 - 180) < 1e-6, code);
  }
}

// 4. The built page loads only its own files, and every one exists.
for (const [, file] of page.matchAll(/<(?:script|link)[^>]*(?:src|href)="([^"]+)"/g)) {
  assert.ok(!/^https?:/.test(file) && fs.existsSync(`${out}/${file}`), file);
}
assert.ok(!page.includes('<!--'), 'a slot in the page was left empty');
assert.match(page, /Not for operational flight planning/);

// 5. Every link inside the page leads somewhere, and the studies page has a
// place for each thing its script fills in.
const ids = new Set([...page.matchAll(/ id="([^"]+)"/g)].map(m => m[1]));
for (const [, id] of page.matchAll(/ href="#([^"=]+)"/g)) assert.ok(ids.has(id), `#${id} leads nowhere`);
const studies = fs.readFileSync('web/evidence.js', 'utf8');
const filled = [...studies.matchAll(/(?:\$|put|width)\('([^']+)'/g)].map(m => m[1]);
assert.ok(filled.length > 8);
for (const id of filled) assert.ok(ids.has(id), `studies page has no ${id}`);
assert.ok(!/ style="/.test(page), 'the hosted page blocks inline styles');
assert.match(fs.readFileSync(`${out}/_headers`, 'utf8'), /default-src 'none'/);
console.log(`planner page: ${questions.length} answers match the native program${haveWorld ? ', and 7 for the world' : ' (no world forecast here to check)'}, ${airports.length} airports, map and files fine`);
