// The aircraft a flight can use: five with published figures, and one with your own.
import { AIRCRAFT } from 'data';
import { $, int } from './util.js';

/** Every figure that can be changed: name, words, smallest, largest, step. */
export const FIGURES = [
  ['top_mach', 'Top speed, Mach', 0.8, 3, 0.01], ['subsonic', 'Speed when not supersonic, Mach', 0.5, 0.98, 0.01],
  ['ceiling_ft', 'Highest altitude, ft', 30000, 70000, 1000], ['climb_fpm', 'Climb rate near the ground, ft per minute', 1000, 30000, 100],
  ['takeoff_kt', 'Takeoff speed, knots', 80, 250, 1], ['landing_kt', 'Landing speed, knots', 80, 250, 1],
];
export const aircraft = AIRCRAFT;
export const standard = id => AIRCRAFT.find(a => a.id === id);
export const custom = from => ({ ...from, id: 'custom', name: 'Your aircraft', note: '', assumed: [], source: null, range_nmi: null, fuel: null, fuel_note: undefined, fuel_source: undefined });
export const figures = c => Object.fromEntries(FIGURES.map(([k]) => [k, c[k]]));
/** The same with the weights, drag and engines the fuel estimate needs, where they are known. */
export const whole = c => ({ ...figures(c), fuel: c.fuel ?? null });

/** A short code for links, and back. Returns null when it cannot be read. */
export const toLink = c => c.id === 'custom' ? 'custom,' + FIGURES.map(([k]) => c[k]).join(',') : c.id;
export function fromLink(words) {
  const [id, ...v] = (words || '').split(',');
  if (id !== 'custom') return standard(id) ?? null;
  const ok = v.length === FIGURES.length && FIGURES.every(([, , lo, hi], i) => v[i] !== '' && +v[i] >= lo && +v[i] <= hi);
  return ok ? { ...custom(AIRCRAFT[0]), ...Object.fromEntries(FIGURES.map(([k], i) => [k, +v[i]])) } : null;
}

/** Fills the menu and the boxes. `change` gets the aircraft whenever one is chosen or edited. */
export function setup(change) {
  $('craft').innerHTML = AIRCRAFT.map(a => `<option value="${a.id}">${a.name}</option>`).join('') + '<option value="custom">Your own figures</option>';
  $('figures').innerHTML = FIGURES.map(([k, words, lo, hi, step]) => `<label for="f-${k}">${words}</label><input type="number" id="f-${k}" min="${lo}" max="${hi}" step="${step}" inputmode="decimal">`).join('');
  let now = AIRCRAFT[0];
  $('craft').onchange = e => {
    if (e.target.value === 'custom') $('craft-more').open = true;
    change(standard(e.target.value) ?? custom(now));
  };
  for (const [k, words, lo, hi] of FIGURES) $(`f-${k}`).onchange = e => {
    const v = +e.target.value, ok = e.target.value !== '' && v >= lo && v <= hi;
    e.target.toggleAttribute('aria-invalid', !ok);
    $('craft-error').hidden = ok;
    $('craft-error').textContent = ok ? '' : `${words.split(',')[0]} has to be from ${lo >= 1000 ? int(lo) : lo} to ${hi >= 1000 ? int(hi) : hi}.`;
    if (ok) change({ ...custom(now), [k]: v });
  };
  return c => {
    now = c;
    $('craft').value = c.id;
    for (const [k] of FIGURES) { $(`f-${k}`).value = c[k]; $(`f-${k}`).removeAttribute('aria-invalid'); }
    $('craft-error').hidden = true;
    const guess = FIGURES.filter(([k]) => c.assumed.includes(k)).map(([, w]) => w.split(',')[0].toLowerCase());
    $('craft-note').innerHTML = c.source ? `${c.note} Figures from <a href="${c.source[1]}">${c.source[0]}</a>.${guess.length ? ` This site had to assume its ${guess.length > 1 ? `${guess.slice(0, -1).join(', ')} and ${guess.at(-1)}` : guess[0]}.` : ''}` : 'These are your own figures. Choose an aircraft above to go back to published ones.';
  };
}
