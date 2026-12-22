// Talks to the Rust physics and the weather service.
import { WASM } from 'data';

const bytes = Uint8Array.from(atob(WASM), c => c.charCodeAt(0));
const { exports: x } = new WebAssembly.Instance(new WebAssembly.Module(bytes), {});

export function ask(question) {
  const q = new TextEncoder().encode(JSON.stringify(question));
  const p = x.alloc(q.length);
  new Uint8Array(x.memory.buffer, p, q.length).set(q);
  const r = x.call(p, q.length);
  const n = new DataView(x.memory.buffer).getUint32(r, true);
  const text = new TextDecoder().decode(new Uint8Array(x.memory.buffer, r + 4, n));
  x.release(r, n + 4);
  const a = JSON.parse(text);
  if (a.error) throw new Error(a.error);
  return a;
}

async function get(url) {
  const r = await fetch(url, { signal: AbortSignal.timeout(25000) });
  const text = await r.text();
  if (!r.ok) {
    let why = 'the weather service did not answer';
    try { why = JSON.parse(text).reason || why; } catch { /* not JSON */ }
    throw Object.assign(new Error(why), { busy: r.status === 429 && (/minute/i.test(why) ? 'in a minute' : /hour/i.test(why) ? 'in an hour' : 'later') });
  }
  return text;
}

const kept = new Map();
const ground = new Map();   // terrain never changes, so ask for it once per route
const HALF_HOUR = 18e5;

/** Downloads weather and terrain for a route, as a "load" question. */
export async function download(from, to) {
  const key = [from, to].join();
  const old = kept.get(key);
  if (old && Date.now() - old.at < HALF_HOUR) return old;
  const s = ask({ op: 'sample', from, to });
  const list = (a, k) => a.map(p => p[k].toFixed(4)).join();
  const flat = s.terrain.flat();
  const parts = [];
  for (let i = 0; i < flat.length; i += 100) parts.push(flat.slice(i, i + 100));
  const [weather, ...heights] = await Promise.all([
    get(`https://api.open-meteo.com/v1/gfs?latitude=${list(s.points, 0)}&longitude=${list(s.points, 1)}&models=gfs_global&wind_speed_unit=ms&forecast_hours=30&hourly=${s.variables}`),
    ...(ground.has(key) ? [] : parts).map(p => get(`https://api.open-meteo.com/v1/elevation?latitude=${list(p, 0)}&longitude=${list(p, 1)}`)),
  ]);
  if (!ground.has(key)) ground.set(key, heights.flatMap(t => JSON.parse(t).elevation));
  const h = ground.get(key);
  const terrain = s.terrain.map((t, i) => h.slice(i * t.length, (i + 1) * t.length));
  const got = { at: Date.now(), q: { op: 'load', from, to, terrain, weather } };
  kept.set(key, got);
  return got;
}
