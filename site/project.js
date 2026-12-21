// Albers equal-area conic, matching the state outlines from us-atlas
// (scale 1300, centred on 38.7 N 96.6 W, 975 x 610).
const R = Math.PI / 180;
const s0 = Math.sin(29.5 * R), n = (s0 + Math.sin(45.5 * R)) / 2;
const c = 1 + s0 * (2 * n - s0), r0 = Math.sqrt(c) / n;
const raw = (lon, lat) => {
  const r = Math.sqrt(c - 2 * n * Math.sin(lat * R)) / n, a = lon * R * n;
  return [r * Math.sin(a), r0 - r * Math.cos(a)];
};
const centre = raw(-0.6, 38.7);
export function project(lat, lon) {
  const p = raw(lon + 96, lat);
  return [487.5 + 1300 * (p[0] - centre[0]), 305 - 1300 * (p[1] - centre[1])];
}
