// Undoes site/project.js, giving latitude and longitude for a place on the map.
import { project } from '../site/project.js';

const R = Math.PI / 180, s0 = Math.sin(29.5 * R), n = (s0 + Math.sin(45.5 * R)) / 2, c = 1 + s0 * (2 * n - s0);
const [x0, y0] = project(38.7, -96.6), apex = Math.sqrt(c - 2 * n * Math.sin(38.7 * R)) / n;
export function unproject(x, y) {
  // Undo the shift and scale, then the cone. The centre sits 0.6 degrees west of the axis.
  const cx = apex * Math.sin(-0.6 * R * n), cy = apex * Math.cos(-0.6 * R * n);
  const u = cx + (x - x0) / 1300, v = cy + (y - y0) / 1300;
  const r2 = u * u + v * v;
  return [Math.asin((c - r2 * n * n) / (2 * n)) / R, Math.atan2(u, v) / n / R - 96];
}
