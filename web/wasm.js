/** Wraps the Rust physics: `ask` a question, or `add` a data file. */
export async function wrap(bytes) {
  const { instance: { exports: x } } = await WebAssembly.instantiate(bytes, {});
  const put = b => {
    const p = x.alloc(b.length);
    new Uint8Array(x.memory.buffer, p, b.length).set(b);
    return p;
  };
  const take = r => {
    const n = new DataView(x.memory.buffer).getUint32(r, true);
    const text = new TextDecoder().decode(new Uint8Array(x.memory.buffer, r + 4, n));
    x.release(r, n + 4);
    const a = JSON.parse(text);
    if (a.error) throw new Error(a.error);
    return a;
  };
  return {
    ask: q => { const b = new TextEncoder().encode(JSON.stringify(q)); return take(x.plan(put(b), b.length)); },
    add: (kind, b) => take(x.add(kind, put(b), b.length)),
  };
}
