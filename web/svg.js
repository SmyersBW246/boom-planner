// Small helpers for charts drawn as SVG. No inline styles, so the page can
// keep a strict content security policy.
import { $ } from '../site/util.js';

const tip = document.body.appendChild(Object.assign(document.createElement('div'), { id: 'tip', hidden: true }));
function say(e, words) {
  tip.hidden = !words;
  if (!words) return;
  tip.innerText = words;
  const r = tip.getBoundingClientRect();
  tip.style.left = Math.max(8, Math.min(innerWidth - r.width - 8, e.clientX + 14)) + 'px';
  tip.style.top = Math.max(8, e.clientY - r.height - 12) + 'px';
}
export const line = pts => pts.map((p, i) => `${i ? 'L' : 'M'}${p[0].toFixed(1)} ${p[1].toFixed(1)}`).join('');
export const scale = (a, b, c, d) => v => c + (v - a) * (d - c) / (b - a);
export const ticks = (a, b, step) => {
  const t = [];
  for (let v = Math.ceil(a / step - 1e-9) * step; v <= b + 1e-9; v += step) t.push(v);
  return t;
};
export const text = (x, y, s, more = '') => `<text x="${x.toFixed(1)}" y="${y.toFixed(1)}" ${more}>${s}</text>`;
export const rule = (x1, y1, x2, y2, more = 'class="grid"') => `<line ${more} x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"/>`;
export const width = id => Math.max(260, $(id).clientWidth);
export const closest = (list, f) => {
  let best = null, d = Infinity;
  for (const p of list) { const e = f(p); if (e < d) { d = e; best = p; } }
  return best;
};

/** Puts an SVG in a box and shows a tooltip and marker for what is under the pointer. */
export function put(id, W, H, body, label, near) {
  const box = $(id);
  box.innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${label}">${body}<g class="mark"></g></svg>`;
  const svg = box.firstChild, mark = svg.querySelector('.mark');
  if (near) {
    svg.onpointermove = e => {
      const r = svg.getBoundingClientRect();
      const n = near((e.clientX - r.left) * W / r.width, (e.clientY - r.top) * H / r.height);
      mark.innerHTML = n ? n.mark : '';
      say(e, n && n.say);
    };
    svg.onpointerleave = () => { mark.innerHTML = ''; say(null, ''); };
  }
  return svg;
}
