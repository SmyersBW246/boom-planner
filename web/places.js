// Airports and cities: what someone typed, and what lies under the route.
import { distance, int } from './util.js';
import { WORLD, AIRPORTS, ROUTES } from 'data';

export const airports = AIRPORTS.map(([code, name, city, state, lat, lon, feet]) => ({ code, name, city, state, lat, lon, feet, label: `${city}, ${state} (${code})` }));
const byCode = new Map(airports.map(a => [a.code, a]));
export const airport = code => byCode.get(code);

/** Ready-made routes for the menu, by kind. */
export const readyRoutes = () => ROUTES.map(([kind, list]) => `<optgroup label="${kind}">${list.map(r => {
  const [a, ...rest] = r.split('-').map(airport), b = rest.pop();
  return `<option value="${r}">${a.city} to ${b.city}${rest.length ? ` over ${rest.map(x => x.city).join(' and ')}` : ''}</option>`;
}).join('')}</optgroup>`).join('');

/** Finds the airport for "DEN", "Denver, CO (DEN)" or a city with one airport. Throws a message to show. */
export function find(words) {
  const w = words.trim().toLowerCase();
  if (!w) throw new Error('Enter an airport');
  const code = /\(([a-z0-9]{3})\)$/.exec(w)?.[1] ?? w;
  const hit = byCode.get(code.toUpperCase());
  if (hit) return hit;
  const same = airports.filter(a => a.city.toLowerCase() === w || `${a.city}, ${a.state}`.toLowerCase() === w || a.name.toLowerCase() === w);
  if (same.length === 1) return same[0];
  if (same.length) throw new Error(`“${words.trim()}” matches ${same.map(a => a.label).join(', ')}. Choose one from the list.`);
  const named = airports.filter(a => a.name.toLowerCase().includes(w) || a.city.toLowerCase().startsWith(w));
  if (named.length === 1) return named[0];
  if (named.length > 1 && named.length < 7) throw new Error(`“${words.trim()}” could be ${named.map(a => a.label).join(', ')}. Choose one from the list.`);
  throw new Error(`No airport here matches “${words.trim()}”. Pick one from the list or type its three-letter code.`);
}

/** The biggest city within 60 km, or else the nearest within 150 km. */
export function cityNear(lat, lon) {
  let near = null, below = null;
  for (const [name, a, b, people] of WORLD.cities) {
    const km = distance(lat, lon, a, b);
    if (km < 60 && (!below || people > below.people)) below = { name, people, km };
    if (km < 150 && (!near || km < near.km)) near = { name, people, km };
  }
  return below ? { ...below, over: true } : near;
}
export const placeWords = (c, p) => c ? `${c.over ? 'Over' : 'Near'} ${c.name}` : `${int(p.km / 1.852)} nautical miles from departure`;
