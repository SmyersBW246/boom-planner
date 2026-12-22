// The national planner. The built site must answer exactly like the native
// program on the saved forecast, and its data and links must hold together.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { build } from 'esbuild';
import { wrap } from '../web/wasm.js';

const dir = 'data/sample/national', out = 'dist/web';
const json = p => JSON.parse(fs.readFileSync(p, 'utf8'));
const built = name => fs.readFileSync(`${out}/a/${fs.readdirSync(`${out}/a`).find(f => f.startsWith(name))}`);
const page = fs.readFileSync(`${out}/index.html`, 'utf8');

// 1. The page's physics against the native program.
const physics = await wrap(built('physics'));
const { hours } = json(`${dir}/manifest.json`);
physics.add(0, built('terrain'));
physics.ask({ op: 'forecast', first: Date.parse(hours[0].time + 'Z') / 1000, count: hours.length });
for (const h of hours) physics.add(1, gunzipSync(fs.readFileSync(`${dir}/${h.file}`)));

const airports = json('web/data/airports.json'), at = code => airports.find(a => a[0] === code).slice(4, 6);
const base = { hour: 0, alt_ft: 45000, signal_m: 91.4 };
const questions = [
  { op: 'path', stops: [at('DEN'), at('ORD'), at('JFK')] },
  { op: 'route', ...base, reverse: false },
  { op: 'spot', i: 20, ...base, heading: 80 },
  { op: 'ray', i: 20, ...base, heading: 80, mach: 1.03 },
  { op: 'ray', i: 20, ...base, heading: 80, mach: 1.3 },
  { op: 'field', ...base, heading: 80, step_m: 100 },
  { op: 'compare', hour: 0, altitudes: [35000, 60000], signal_m: 91.4, step_m: 100 },
  { op: 'path', stops: [at('SEA'), at('SFO')] },
  { op: 'route', ...base, hour: 1, alt_ft: 55000, reverse: true },
];
const bin = `target/release/boom-ingest${process.platform === 'win32' ? '.exe' : ''}`;
const native = execFileSync(bin, ['ask', dir, ...questions.map(q => JSON.stringify(q))], { maxBuffer: 1e8 }).toString().trim().split('\n').map(JSON.parse);
function same(a, b, where) {
  if (typeof a === 'number' && typeof b === 'number') assert.ok(Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(a)), `${where}: ${a} and ${b}`);
  else if (a && typeof a === 'object') {
    assert.deepEqual(Object.keys(a), Object.keys(b), where);
    for (const k in a) same(a[k], b[k], `${where}.${k}`);
  } else assert.equal(a, b, where);
}
questions.forEach((q, i) => {
  const mine = physics.ask(q);
  assert.ok(!('need' in mine) && !native[i].error, `${q.op} was not answered`);
  same(mine, native[i], `${i} ${q.op}`);
});
assert.throws(() => physics.ask({ op: 'path', stops: [at('SEA'), at('MIA')] }) && physics.ask({ op: 'route', ...base, hour: 3, reverse: false }), /does not reach this time/);
for (const bad of [{}, { op: 'nope' }, { op: 'path', stops: [[0, 0], [1, 1]] }, { op: 'path', stops: [at('DEN')] }, { op: 'route', ...base, alt_ft: 1e9 }]) {
  assert.throws(() => physics.ask(bad), Error, JSON.stringify(bad));
}
assert.throws(() => physics.add(1, new Uint8Array(50)));

// 2. Airports: unique codes, on the forecast grid, and found by code, label and name.
const bundle = async (entry, data) => {
  const r = await build({ entryPoints: [entry], bundle: true, write: false, format: 'esm', plugins: [{ name: 'data', setup(b) {
    b.onResolve({ filter: /^data$/ }, () => ({ path: 'data', namespace: 'v' }));
    b.onLoad({ filter: /.*/, namespace: 'v' }, () => ({ contents: Object.entries(data).map(([k, v]) => `export const ${k}=${JSON.stringify(v)};`).join('') }));
  } }] });
  return import('data:text/javascript;base64,' + Buffer.from(r.outputFiles[0].text).toString('base64'));
};
const MAP = json('site/data/map.json');
const places = await bundle('web/places.js', { MAP, AIRPORTS: airports });
assert.equal(new Set(airports.map(a => a[0])).size, airports.length);
for (const [code, , , , lat, lon] of airports) {
  assert.ok(lat > 24 && lat < 53 && lon > -126 && lon < -66, code);
  assert.equal(places.find(code.toLowerCase()).code, code);
  assert.equal(places.find(places.airport(code).label).code, code);
}
assert.throws(() => places.find('LHR'), /No airport/);
assert.throws(() => places.find(''), /Enter/);

// 3. The map's projection can be undone, which places every forecast colour.
globalThis.Path2D = class {};
globalThis.document = { getElementById: () => null };
const { unproject } = await bundle('web/map.js', { MAP });
const { project } = await bundle('site/project.js', {}).catch(() => ({}));
if (project) for (const a of airports) {
  const [lat, lon] = unproject(...project(a[4], a[5]));
  assert.ok(Math.hypot(lat - a[4], lon - a[5]) < 1e-6, a[0]);
}
assert.ok(project, 'projection not found');

// 4. The built page loads only its own files, and every one exists.
for (const [, file] of page.matchAll(/<(?:script|link)[^>]*(?:src|href)="([^"]+)"/g)) {
  assert.ok(!/^https?:/.test(file) && fs.existsSync(`${out}/${file}`), file);
}
assert.ok(!page.includes('<!--'), 'a slot in the page was left empty');
assert.match(page, /Not for operational flight planning/);
assert.match(fs.readFileSync(`${out}/_headers`, 'utf8'), /default-src 'none'/);
console.log(`national planner: ${questions.length} answers match the native program, ${airports.length} airports, map and files fine`);
