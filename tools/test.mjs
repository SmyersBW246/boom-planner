// The page and the command line must give the same answers on the saved forecast.
import fs from 'node:fs';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';

const file = 'data/sample/den-jfk.json';
const boom = process.platform === 'win32' ? 'target/release/boom.exe' : 'target/release/boom';
const html = fs.readFileSync('dist/boom-planner.html', 'utf8');
// Take the physics out of the finished page, not out of the build folder.
const wasm = html.match(/"(AGFzbQ[A-Za-z0-9+/=]+)"/)[1];
const { exports: x } = new WebAssembly.Instance(new WebAssembly.Module(Buffer.from(wasm, 'base64')), {});
function call(text) {
  const q = Buffer.from(text);
  const p = x.alloc(q.length);
  new Uint8Array(x.memory.buffer, p, q.length).set(q);
  const r = x.call(p, q.length);
  const n = new DataView(x.memory.buffer).getUint32(r, true);
  const out = Buffer.from(new Uint8Array(x.memory.buffer, r + 4, n)).toString();
  x.release(r, n + 4);
  return JSON.parse(out);
}
function same(a, b, path = '') {
  if (typeof a === 'number' && typeof b === 'number') {
    assert.ok(Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(a)), `${path}: ${a} and ${b}`);
  } else if (a && typeof a === 'object') {
    assert.deepEqual(Object.keys(a), Object.keys(b), path);
    for (const k in a) same(a[k], b[k], `${path}.${k}`);
  } else assert.equal(a, b, path);
}

assert.equal(call(fs.readFileSync(file, 'utf8')).points, 26);
const base = { hour: 0, alt_ft: 45000, signal_m: 91.4 };
const questions = [
  { op: 'route', ...base, reverse: false },
  { op: 'route', ...base, hour: 9, alt_ft: 52000, reverse: true },
  { op: 'spot', ...base, i: 25, heading: 97 },
  { op: 'spot', ...base, i: 0, heading: 270, signal_m: 150 },
  { op: 'ray', ...base, i: 25, heading: 97, mach: 1.05 },
  { op: 'ray', ...base, i: 25, heading: 97, mach: 1.3 },
];
for (const q of questions) {
  const text = JSON.stringify(q);
  const page = call(text);
  assert.ok(!page.error, page.error);
  same(page, JSON.parse(execFileSync(boom, ['ask', file, text], { maxBuffer: 1e8 })), q.op);
}
for (const bad of ['', '{', '[]', '{"op":"nope"}', '{"op":"spot","i":999,"hour":0,"alt_ft":45000,"signal_m":91.4,"heading":0}', '{"op":"route","hour":0,"alt_ft":1e9,"signal_m":91.4,"reverse":false}', '{"op":"load","from":[0,0],"to":[1,1],"terrain":[],"weather":"<html>"}']) {
  assert.ok(call(bad).error, `should refuse ${bad}`);
}
assert.ok(!/src="http|href="http[^"]*\.(css|js)"/.test(html), 'page must not load outside files');
console.log(`${questions.length} answers match the command line; 7 bad questions refused`);
