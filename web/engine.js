// Runs the physics here and in a worker, and fetches forecast hours when a
// question needs them.
import * as source from 'source';
import { wrap } from './wasm.js';

const PARALLEL = 4;

export class Engine {
  hours = new Map();      // hour number -> promise of its bytes
  loaded = 0;             // bytes downloaded so far
  onload = () => {};

  async start() {
    const [wasm, terrain, manifest] = await Promise.all([source.wasm(), source.terrain(), source.manifest()]);
    if (manifest.format !== 1 || !manifest.hours?.length) throw new Error('The forecast list could not be read');
    this.times = manifest.hours.map(h => Date.parse(h.time + ':00Z'));
    if (this.times.some((t, i) => t !== this.times[0] + i * 36e5)) throw new Error('The forecast has missing hours');
    this.manifest = manifest;
    this.run = Date.parse(manifest.run + ':00Z');
    this.begin = { op: 'forecast', first: this.times[0] / 1000, count: this.times.length };
    this.here = await wrap(wasm);
    this.here.ask(this.begin);
    this.here.add(0, terrain);
    this.worker = source.worker();
    this.waiting = new Map();
    this.next = 0;
    this.worker.onmessage = ({ data }) => {
      const w = this.waiting.get(data.id);
      this.waiting.delete(data.id);
      if (data.error) w?.bad(new Error(data.error)); else w?.ok(data.answer);
    };
    this.worker.onerror = () => {
      for (const w of this.waiting.values()) w.bad(new Error('The background calculation stopped'));
      this.waiting.clear();
    };
    this.worker.postMessage({ wasm, terrain, begin: this.begin });
  }

  /** Bytes still to download for these hours. */
  missing(list) {
    return list.reduce((n, k) => n + (this.hours.has(k) ? 0 : this.manifest.hours[k].bytes), 0);
  }

  /** An hour by its number, or 'upper' for the air from 20 to 65 km. */
  load(k) {
    const high = k === 'upper', h = high ? this.manifest.upper : this.manifest.hours[k];
    if (!h) return Promise.reject(new Error(high ? 'This forecast has no upper air' : 'The forecast does not reach that hour'));
    if (!this.hours.has(k)) {
      const got = source.hour(h.file).then(b => {
        this.here.add(high ? 2 : 1, b);
        this.worker.postMessage(high ? { upper: b } : { hour: b });
        this.loaded += h.bytes;
        if (!high) this.onload(k);
      });
      got.catch(() => this.hours.delete(k)); // so the next question tries again
      this.hours.set(k, got);
    }
    return this.hours.get(k);
  }

  async loadAll(list) {
    const left = [...list];
    await Promise.all(Array.from({ length: PARALLEL }, async () => { while (left.length) await this.load(left.shift()); }));
  }

  /** Asks here, downloading whatever the question needs. `alive` stops it early. */
  async answer(q, alive = () => true) {
    while (alive()) {
      const a = this.here.ask(q);
      if (a.need == null) return a;
      await this.load(a.need);
    }
    return null;
  }

  /** The same, in the background. */
  async slow(q, alive = () => true) {
    while (alive()) {
      const a = await new Promise((ok, bad) => {
        this.waiting.set(++this.next, { ok, bad });
        this.worker.postMessage({ id: this.next, q });
      });
      if (a.need == null) return a;
      await this.load(a.need);
    }
    return null;
  }
}
