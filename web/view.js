// The map's window on the globe: a Lambert azimuthal equal-area projection,
// centred on the middle of a route and scaled so the whole route fits.
// Areas stay true and nothing is cut at the dateline or the poles.
const R = Math.PI / 180, EARTH = 6371; // km

export function globe(centre, scale = 1, shift = [0, 0]) {
  const [lat0, lon0] = centre, s0 = Math.sin(lat0 * R), c0 = Math.cos(lat0 * R);
  const project = (lat, lon) => {
    const s = Math.sin(lat * R), c = Math.cos(lat * R), d = (lon - lon0) * R;
    const k = scale * Math.sqrt(2 / Math.max(1e-9, 1 + s0 * s + c0 * c * Math.cos(d)));
    return [shift[0] + k * c * Math.sin(d), shift[1] - k * (c0 * s - s0 * c * Math.cos(d))];
  };
  /** Latitude and longitude, or null off the edge of the globe. */
  const unproject = (x, y) => {
    const u = (x - shift[0]) / scale, v = (shift[1] - y) / scale, r = Math.hypot(u, v);
    if (r >= 2) return null;
    if (r < 1e-12) return [lat0, lon0];
    const a = 2 * Math.asin(r / 2), sa = Math.sin(a), ca = Math.cos(a);
    const lon = lon0 + Math.atan2(u * sa, r * c0 * ca - v * s0 * sa) / R;
    return [Math.asin(Math.max(-1, Math.min(1, ca * s0 + v * sa * c0 / r))) / R, (lon + 540) % 360 - 180];
  };
  return { centre, scale, shift, project, unproject };
}

/** Kilometres from the centre of a window to a point on the map. */
export const reach = (w, x, y) => 2 * EARTH * Math.asin(Math.min(1, Math.hypot(x - w.shift[0], y - w.shift[1]) / w.scale / 2));

/** Fits places given as [lat, lon] in a W by H map, at least `least` km across. */
export function fit(places, W, H, least = 2600) {
  const centre = places[Math.floor(places.length / 2)], rough = globe(centre);
  const xy = places.map(p => rough.project(...p)), xs = xy.map(p => p[0]), ys = xy.map(p => p[1]);
  const [l, r, t, b] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const scale = Math.min(W * 0.84 / Math.max(1e-6, r - l), H * 0.74 / Math.max(1e-6, b - t), W * EARTH / least);
  return globe(centre, scale, [W / 2 - scale * (l + r) / 2, H / 2 - scale * (t + b) / 2]);
}
