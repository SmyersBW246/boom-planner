// The moving side view: an aircraft, the sound it sheds, and the ground.
// Everything is drawn from the traced ray, in the aircraft's own frame.
import { $, feet } from './util.js';

const SPAN = 84e3;      // metres across the picture
const PLANE = 0.8;      // where the aircraft sits, as a share of the width
const RUSH = 8;         // the picture runs this many times faster than life
const EVERY = 17;       // seconds of flight between drawn rays
const HOT = '#ff7038';
const still = matchMedia('(prefers-reduced-motion: reduce)');
const canvas = $('rays');
const g = canvas.getContext('2d');
let scene = null, clock = 0, last = 0, onscreen = true;

const mix = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
const SKIES = [ // sun height, then top, middle and bottom colours
  [-14, [5, 12, 40], [14, 32, 88], [44, 74, 140]],
  [-5, [16, 30, 84], [70, 76, 146], [226, 142, 120]],
  [3, [24, 66, 150], [96, 134, 196], [240, 190, 150]],
  [14, [20, 78, 176], [66, 132, 214], [150, 196, 236]],
];
function skyColours(h) {
  let i = SKIES.findIndex(s => s[0] > h);
  if (i < 0) return SKIES.at(-1).slice(1);
  if (i === 0) return SKIES[0].slice(1);
  const a = SKIES[i - 1], b = SKIES[i], t = (h - a[0]) / (b[0] - a[0]);
  return [1, 2, 3].map(k => mix(a[k], b[k], t));
}

// A made-up skyline, the same every time. Taller in the middle.
const towers = [];
for (let i = 0, x = -1, s = 7; x < 1; i++) {
  s = (s * 16807) % 2147483647;
  const r = s / 2147483647;
  const w = 0.035 + 0.05 * r;
  towers.push([x, w, (0.2 + 0.8 * ((s >> 7) % 100) / 100) * Math.exp(-5 * x * x) + 0.08, s]);
  x += w + (r > 0.7 ? 0.03 : 0.004);
}

/**
 * next: { ray, title, groundM, cruiseM, safeM, city, sunHeight }
 * ray: { points: [[x, z, t]..], reaches_ground }
 */
export function show(next) {
  const p = next.ray.points;
  let path = p;
  if (!next.ray.reaches_ground) {
    // The way up mirrors the way down.
    const [xe, , te] = p.at(-1);
    path = p.concat(p.slice(0, -1).reverse().map(([x, z, t]) => [2 * xe - x, z, 2 * te - t]));
  }
  scene = { ...next, path, v: next.ray.ground_speed_kt * 0.514444 };
  draw();
}

function draw() {
  if (!scene) return;
  const W = canvas.clientWidth, H = canvas.clientHeight, d = Math.min(devicePixelRatio || 1, 2);
  if (canvas.width !== Math.round(W * d) || canvas.height !== Math.round(H * d)) {
    canvas.width = Math.round(W * d);
    canvas.height = Math.round(H * d);
  }
  g.setTransform(d, 0, 0, d, 0, 0);
  const floor = H - canvas.parentElement.querySelector('figcaption').offsetHeight - 14;
  const top = Math.max(W < 600 ? 88 : 64, floor * 0.16);
  const { groundM, cruiseM, path, v, ray } = scene;
  const span = W < 600 ? SPAN * 0.72 : SPAN;
  const X = m => W * PLANE + m * W / span;
  const Y = z => floor - (z - groundM) * (floor - top) / (cruiseM - groundM);
  const loud = ray.reaches_ground;

  const c = skyColours(scene.sunHeight);
  const sky = g.createLinearGradient(0, 0, 0, floor);
  c.forEach((k, i) => sky.addColorStop(i / 2, `rgb(${k})`));
  g.fillStyle = sky;
  g.fillRect(0, 0, W, H);
  if (scene.sunHeight < -7) {
    g.fillStyle = '#fff';
    for (let i = 0, s = 11; i < 70; i++) {
      s = (s * 16807) % 2147483647;
      g.globalAlpha = 0.15 + (s % 50) / 100;
      g.fillRect(s % 9973 / 9973 * W, (s >> 9) % 997 / 997 * floor * 0.7, 1.4, 1.4);
    }
    g.globalAlpha = 1;
  }

  // Ground and city slide past at the aircraft's ground speed.
  const ground = scene.sunHeight < -3 ? '#081533' : '#17305f';
  g.fillStyle = ground;
  g.fillRect(0, floor, W, H);
  if (scene.city) {
    const wide = Math.min(W * 0.3, 210), loop = W + 2 * wide;
    const at = (((W * PLANE - clock * v * W / span) + wide) % loop + loop) % loop - wide;
    for (const [x, w, h, s] of towers) {
      const l = at + x * wide, tall = h * Math.min(76, floor * 0.17);
      g.fillStyle = ground;
      g.fillRect(l, floor - tall, w * wide, tall + 1);
      if (scene.sunHeight < 2) {
        g.fillStyle = 'rgb(255 214 140 / .75)';
        for (let k = 0; k < tall / 7 - 1; k++) if ((s >> k) & 1) g.fillRect(l + 2 + ((s >> (k + 9)) & 3), floor - tall + 4 + k * 7, 1.6, 2.2);
      }
    }
  }

  // Height the sound has to stay above.
  if (scene.safeM) {
    g.setLineDash([3, 5]);
    g.lineWidth = 1.5;
    g.strokeStyle = 'rgb(255 255 255 / .8)';
    g.beginPath(); g.moveTo(0, Y(scene.safeM)); g.lineTo(W, Y(scene.safeM)); g.stroke();
    g.setLineDash([]);
  }

  // Sound leaving the aircraft every few seconds.
  g.lineJoin = g.lineCap = 'round';
  const end = path.at(-1)[2], turn = ray.points.length - 1;
  const first = (clock % EVERY + EVERY) % EVERY;
  for (let age = first; age < end + (W * PLANE * span / W) / v; age += EVERY) {
    const from = -v * age;
    let hit = null;
    const leg = (a, b, colour) => {
      g.beginPath();
      for (let i = a; i < b && path[i][2] <= age; i++) {
        hit = path[i];
        g.lineTo(X(from + hit[0]), Y(hit[1]));
      }
      g.strokeStyle = colour;
      g.stroke();
    };
    g.lineWidth = 1.4;
    leg(0, turn + 1, loud ? 'rgb(255 190 160 / .6)' : 'rgb(255 255 255 / .5)');
    leg(turn, path.length, 'rgb(255 255 255 / .2)');
    if (loud && hit && hit[2] === end && age - end < 26) {
      const k = (age - end) / 26;
      g.strokeStyle = HOT;
      g.globalAlpha = 1 - k;
      g.lineWidth = 2.5;
      g.beginPath();
      g.ellipse(X(from + hit[0]), floor, 6 + 46 * k, 2 + 10 * k, 0, Math.PI, 2 * Math.PI);
      g.stroke();
      g.globalAlpha = 1;
    }
  }

  // The shock itself: where all that sound is right now.
  g.beginPath();
  for (const [x, z, t] of path) g.lineTo(X(x - v * t), Y(z));
  g.strokeStyle = loud ? HOT : '#fff';
  g.lineWidth = 3;
  g.stroke();

  const s = W < 600 ? 0.8 : 1;
  g.save();
  g.translate(X(0), Y(cruiseM));
  g.scale(s, s);
  g.fillStyle = '#fff';
  g.fill(new Path2D('M34 1C22-3 8-5-10-5L-34-6-44-17-49-17-45-3-46 1C-24 5 14 5 34 1Z'));
  g.fillStyle = '#b9cbea';
  g.fill(new Path2D('M8 1-30 8-36 8-20 1Z'));
  g.restore();

  const labels = [[scene.title, Math.min(X(0) - 60, W - 170), top - 46]];
  if (scene.safeM) labels.push([W < 600 ? 'Sound must turn back above here' : 'The sound must turn back above this line', 14, Y(scene.safeM) - 24]);
  if (!loud) {
    const m = path[ray.points.length - 1];
    const x = X(m[0] - v * m[2]);
    if (x > 40) labels.push([`Turns back ${feet(m[1] - groundM)} ft up`, Math.max(14, Math.min(W - 160, x - 60)), Math.abs(Y(m[1]) + 16 - Y(scene.safeM ?? -1e6)) < 16 ? Y(scene.safeM) + 6 : Y(m[1]) + 8]);
  }
  const box = $('sky-labels');
  while (box.children.length < labels.length) box.append(document.createElement('span'));
  [...box.children].forEach((n, i) => {
    n.hidden = !labels[i];
    if (!labels[i]) return;
    if (n.textContent !== labels[i][0]) n.textContent = labels[i][0];
    n.style.transform = `translate(${labels[i][1].toFixed(1)}px,${labels[i][2].toFixed(1)}px)`;
  });
}

function frame(now) {
  if (onscreen && !document.hidden && !still.matches) {
    clock += Math.min(now - last, 100) / 1000 * RUSH;
    draw();
  }
  last = now;
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
new IntersectionObserver(e => { onscreen = e.at(-1).isIntersecting; }).observe(canvas);
new ResizeObserver(draw).observe(canvas);
