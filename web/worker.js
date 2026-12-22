// Answers slow questions (the map and the comparison) off the page's thread.
import { wrap } from './wasm.js';

let ready;
onmessage = async ({ data: d }) => {
  if (d.wasm) {
    ready = wrap(d.wasm).then(x => { x.ask(d.begin); x.add(0, d.terrain); x.add(3, d.land); x.add(4, d.people); return x; });
    return;
  }
  try {
    const x = await ready;
    if (d.hour) x.add(1, d.hour);
    else if (d.upper) x.add(2, d.upper);
    else postMessage({ id: d.id, answer: x.ask(d.q) });
  } catch (e) {
    if (d.id) postMessage({ id: d.id, error: e.message });
  }
};
