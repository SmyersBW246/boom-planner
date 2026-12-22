// Where files come from on the hosted site.
import { WASM, TERRAIN, LAND, PEOPLE, WORKER } from 'names';

const LIMIT = 30000;
async function get(url, options) {
  const r = await fetch(url, { signal: AbortSignal.timeout(LIMIT), ...options });
  if (r.status === 404 && url.startsWith('forecast/')) throw new Error('A newer forecast has replaced this one. Reload the page to use it');
  if (!r.ok) throw new Error(`${url} did not load (${r.status})`);
  return r;
}
/** Unpacks gzip, unless the server already did. */
async function unpack(r) {
  const b = new Uint8Array(await r.arrayBuffer());
  if (b[0] !== 0x1f || b[1] !== 0x8b) return b;
  const s = new Blob([b]).stream().pipeThrough(new DecompressionStream('gzip'));
  return new Uint8Array(await new Response(s).arrayBuffer());
}
export const saved = false;
export const wasm = async () => new Uint8Array(await (await get(WASM)).arrayBuffer());
const bytes = async name => new Uint8Array(await (await get(name)).arrayBuffer());
export const terrain = () => bytes(TERRAIN);
export const land = () => bytes(LAND);
export const people = () => bytes(PEOPLE);
export const manifest = async () => (await get('forecast/manifest.json', { cache: 'no-cache' })).json();
export const hour = async file => unpack(await get(`forecast/${file}`));
export const worker = () => new Worker(WORKER);
