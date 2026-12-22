// Runs the physics here and in a worker, and fetches forecast hours when a
// question needs them.
import * as source from 'source';
import { wrap } from './wasm.js';

const PARALLEL = 4;

export class Engine {
  files = new Map();      // file number -> promise that it is loaded
  loaded = 0;             // bytes downloaded so far
  onload = () => {};

  async start() {
    const [wasm, terrain, land, people, manifest] = await Promise.all([source.wasm(), source.terrain(), source.land(), source.people(), source.manifest()]);
    if (manifest.format !== 1 || !manifest.hours?.length) throw new Error('The forecast list could not be read');
    // Forecast files can be a few hours apart. The physics fills in the hours between them.
    const every = this.every = manifest.every ?? 1, at = manifest.hours.map(h => Date.parse(h.time + ':00Z'));
    if (at.some((t, i) => t !== at[0] + i * every * 36e5)) throw new Error('The forecast has missing hours');
    this.times = Array.from({ length: (at.length - 1) * every + 1 }, (_, i) => at[0] + i * 36e5);
    this.land = land;
    this.people = people;
    this.manifest = manifest;
    this.run = Date.parse(manifest.run + ':00Z');
    this.begin = { op: 'forecast', first: this.times[0] / 1000, count: this.times.length, every };
    this.here = await wrap(wasm);
    this.here.ask(this.begin);
    this.here.add(0, terrain);
    this.here.add(3, land);
    this.here.add(4, people);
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
    this.worker.postMessage({ wasm, terrain, land, people, begin: this.begin });
  }

  /** Bytes still to download for these hours. */
  missing(list) {
    return [...new Set(list.flatMap(k => this.around(k)))].reduce((n, f) => n + (this.files.has(f) ? 0 : this.manifest.hours[f].bytes), 0);
  }

  /** The files on both sides of an hour. */
  around(k) {
    const f = k / this.every;
    return [...new Set([Math.floor(f), Math.ceil(f)])].filter(i => i < this.manifest.hours.length);
  }

  /** An hour by its number, or 'upper' for the air from 20 to 65 km. */
  load(k) {
    if (k === 'upper') return this.file(k);
    if (!(k >= 0 && k < this.times.length)) return Promise.reject(new Error('The forecast does not reach that hour'));
    return Promise.all(this.around(k).map(f => this.file(f)));
  }

  file(k) {
    const high = k === 'upper', h = high ? this.manifest.upper : this.manifest.hours[k];
    if (!h) return Promise.reject(new Error(high ? 'This forecast has no upper air' : 'The forecast does not reach that hour'));
    if (!this.files.has(k)) {
      const got = source.hour(h.file).then(b => {
        this.here.add(high ? 2 : 1, b);
        this.worker.postMessage(high ? { upper: b } : { hour: b });
        this.loaded += h.bytes;
        if (!high) this.onload(k);
      });
      got.catch(() => this.files.delete(k)); // so the next question tries again
      this.files.set(k, got);
    }
    return this.files.get(k);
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
