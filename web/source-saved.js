// Where files come from in the single-file copy: all inside the page.
import { WASM, TERRAIN, LAND, PEOPLE, WORKER, MANIFEST, HOURS } from 'saved';

const raw = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
const unpack = async s => new Uint8Array(await new Response(new Blob([raw(s)]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer());
export const saved = true;
export const wasm = async () => unpack(WASM);
export const terrain = async () => unpack(TERRAIN);
export const land = async () => unpack(LAND);
export const people = async () => unpack(PEOPLE);
export const manifest = async () => MANIFEST;
export const hour = file => unpack(HOURS[file]);
export const worker = () => new Worker(URL.createObjectURL(new Blob([WORKER], { type: 'text/javascript' })));
