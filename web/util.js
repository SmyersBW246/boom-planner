// Small helpers shared by the page.
export const $ = id => document.getElementById(id);
export const FT = 3.28084;
/** Limits are always rounded down, so the page never shows a faster speed than the physics allows. */
export const down = m => (Math.floor(m * 100 + 1e-6) / 100).toFixed(2);
export const mach = m => `Mach ${down(m)}`;
export const int = n => Math.round(n).toLocaleString('en-US');
// "An 84 knot", "an 11 knot", "a 40 knot".
export const article = n => /^(8|11$|18$)/.test(String(Math.round(n))) ? 'An' : 'A';
export const feet = m => int(Math.round(m * FT / 100) * 100);
export const date = t => new Date(t + ':00Z');
export const clock = d => d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
export const pct = x => x > 0.995 && x < 1 ? "over 99%" : x > 0 && x < 0.005 ? "under 1%" : `${Math.round(x * 100)}%`;
export const span = min => {
  const m = Math.round(min);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
};
export const POINTS = ['north', 'northeast', 'east', 'southeast', 'south', 'southwest', 'west', 'northwest'];
export const compass = h => POINTS[Math.round(h / 45) % 8];

export function distance(a, b, c, d) {
  const r = Math.PI / 180;
  const h = Math.sin((c - a) * r / 2) ** 2 + Math.cos(a * r) * Math.cos(c * r) * Math.sin((d - b) * r / 2) ** 2;
  return 12742 * Math.asin(Math.sqrt(h));
}

/** Height of the sun above the horizon in degrees (good to about a degree). */
export function sun(when, lat, lon) {
  const r = Math.PI / 180;
  const n = when / 864e5 - 10957.5;
  const g = (357.528 + 0.9856003 * n) * r;
  const l = (280.46 + 0.9856474 * n + 1.915 * Math.sin(g) + 0.02 * Math.sin(2 * g)) * r;
  const tilt = 23.439 * r;
  const dec = Math.asin(Math.sin(tilt) * Math.sin(l));
  const ra = Math.atan2(Math.cos(tilt) * Math.sin(l), Math.cos(l));
  const hour = (280.46062 + 360.98564737 * n + lon) * r - ra;
  return Math.asin(Math.sin(lat * r) * Math.sin(dec) + Math.cos(lat * r) * Math.cos(dec) * Math.cos(hour)) / r;
}
