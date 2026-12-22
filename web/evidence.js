// The studies page: ten years of balloons, NASA's flight tests and forecast error.
import { YEAR, FAINT, FORECAST } from 'data';
import { $, down, mach, int, pct } from './util.js';
import { put, line, scale, ticks, text, rule, width, closest } from './svg.js';

const INK = '#0d1b3e', GREY = '#4d5b7c', BLUE = '#1f6fd6';
const WAYS = [['east', 'Eastbound', '#b0468f'], ['west', 'Westbound', BLUE]];
const MONTHS = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ');
const SPAN = `${YEAR.first} to ${YEAR.last}`;
const limit = m => m < 0.95 ? 'no quiet speed' : mach(m);
const signed = m => Math.abs(m) < 0.0005 ? '0' : (m > 0 ? '+' : '\u2212') + Math.abs(m).toFixed(3);
const rows = (head, body) => `<table><thead><tr>${head.map(h => `<th>${h}</th>`).join('')}</tr></thead><tbody>${body.map(r => `<tr>${r.map(c => `<td>${c}</td>`).join('')}</tr>`).join('')}</tbody></table>`;
const cursor = (x, t, b) => rule(x, t, x, b, `stroke="${INK}"`);

/** Names at the right-hand ends of the two lines, kept apart. */
function ends(x, ys) {
  const gap = 16, [a, b] = ys, near = Math.abs(a - b) < gap, mid = (a + b) / 2, s = a <= b ? -1 : 1;
  return WAYS.map(([, name], i) => text(x, (near ? mid + (i ? -s : s) * gap / 2 : ys[i]) + 4, name, 'class="strong"')).join('');
}

function months(s) {
  const W = width('months'), H = W < 600 ? 300 : 360, L = 40, R = W - 88, T = 16, B = H - 30;
  const X = scale(0, 11, L + 12, R - 6), Y = scale(0.94, 1.36, B, T), y = v => Y(Math.max(0.94, Math.min(1.36, v)));
  let b = `<rect x="${L}" y="${T}" width="${R - L}" height="${Y(1.1) - T}" fill="#e3ecfa"/>`;
  for (const t of [1, 1.1, 1.2, 1.3]) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, t.toFixed(1), 'text-anchor="end"');
  MONTHS.forEach((m, i) => { if (W > 600 || i % 2 === 0) b += text(X(i), B + 20, m, 'text-anchor="middle"'); });
  const last = [];
  for (const [way, , colour] of WAYS) {
    const has = s[way].months.map((m, i) => [i, m]).filter(x => x[1]);
    const side = k => has.map(([i, m]) => [X(i), y(m[k])]);
    b += `<path d="${line([...side('high'), ...side('low').reverse()])}Z" fill="${colour}" opacity=".16"/><path d="${line(side('median'))}" fill="none" stroke="${colour}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>`;
    last.push(side('median').at(-1)[1]);
  }
  b += ends(R + 8, last) + text(L + 8, T + 16, 'Mach 1.10 or faster', 'class="strong"');
  const words = m => m ? `middle ${limit(m.median)}\n8 in 10 from ${limit(m.low)} to ${limit(m.high)}` : 'no data';
  put('months', W, H, b, `Quiet limit in each month, ${SPAN}, eastbound and westbound`, x => {
    const i = closest([...MONTHS.keys()], j => Math.abs(X(j) - x));
    return { say: [`${MONTHS[i]}, ${SPAN}`, ...WAYS.map(([w, name]) => `${name}, ${words(s[w].months[i])}`)].join('\n'), mark: cursor(X(i), T, B) };
  });
  const cells = m => m ? [m.median < 0.95 ? 'none' : down(m.median), pct(m.usable)] : ['no data', 'no data'];
  $('months-table').innerHTML = rows(['Month', 'Eastbound, middle limit', 'Mach 1.10 or faster', 'Westbound, middle limit', 'Mach 1.10 or faster'], MONTHS.map((m, i) => [m, ...WAYS.flatMap(([w]) => cells(s[w].months[i]))]));
}

/** Hollow dots are years with gaps in the data. */
function years(s) {
  const W = width('years'), H = 230, L = 40, R = W - 88, T = 14, B = H - 30;
  const list = s.east.years.map(y => y.year), of = (w, year) => s[w].years.find(y => y.year === year);
  const X = scale(list[0], list.at(-1), L + 12, R - 6), Y = scale(0, 1, B, T);
  let b = '';
  for (const t of [0, 0.5, 1]) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, `${t * 100}%`, 'text-anchor="end"');
  for (const y of list) if (W > 600 || (y - list[0]) % 2 === 0) b += text(X(y), B + 20, y, 'text-anchor="middle"');
  for (const [way, , colour] of WAYS) {
    b += `<path d="${line(s[way].years.map(y => [X(y.year), Y(y.share)]))}" fill="none" stroke="${colour}" stroke-width="2" opacity=".5"/>`;
    for (const y of s[way].years) b += `<circle cx="${X(y.year)}" cy="${Y(y.share)}" r="5" fill="${y.full ? colour : '#fff'}" stroke="${y.full ? '#fff' : colour}" stroke-width="2"/>`;
  }
  b += ends(R + 8, WAYS.map(([w]) => Y(s[w].years.at(-1).share)));
  put('years', W, H, b, 'Share of times with a limit of Mach 1.10 or faster in each year, eastbound and westbound', x => {
    const y = closest(list, v => Math.abs(X(v) - x)), e = of('east', y);
    return { say: [`${y}, ${int(e.n)} times`, ...(e.full ? [] : ['Some months have few or no balloons']), ...WAYS.map(([w, name]) => `${name} ${pct(of(w, y).share)}`)].join('\n'), mark: cursor(X(y), T, B) };
  });
  $('years-table').innerHTML = rows(['Year', 'Times measured', 'Eastbound', 'Westbound', 'Gaps'], list.map(y => [y, int(of('east', y).n), pct(of('east', y).share), pct(of('west', y).share), of('east', y).full ? '' : 'Some months']));
}

function often() {
  const id = $('station').value, all = id === 'all', s = all ? YEAR.corridor : YEAR.stations.find(x => x.id === id);
  const share = w => { const g = s[w].shares.find(x => x.mach === 1.1); return `${pct(g.share)} of the time (${pct(g.low)} to ${pct(g.high)})`; };
  $('often-say').textContent = `${all ? 'All the way from Nebraska to New York' : `Over ${s.name}`}, the quiet limit was Mach 1.10 or faster ${share('east')} flying east and ${share('west')} flying west.`;
  const gaps = s.east.years.filter(y => !y.full).map(y => y.year);
  $('often-from').textContent = `${all ? `This takes the lowest limit of five balloon stations, for the ${int(s.east.n)} times all five reported.` : `From ${int(s.east.n)} balloon flights.`} The brackets give the 95% range for the long-run share, based on how much one year differs from the next.${gaps.length ? ` Hollow dots mark years with few or no balloons in some months, which were ${new Intl.ListFormat('en').format(gaps.map(String))}.` : ''}`;
  months(s);
  years(s);
  $('speeds-table').innerHTML = rows(['Limit at least', 'Eastbound', '95% range', 'Westbound', '95% range'], s.east.shares.map((g, i) => [mach(g.mach), ...WAYS.flatMap(([w]) => { const v = s[w].shares[i]; return [pct(v.share), `${pct(v.low)} to ${pct(v.high)}`]; })]));
}

function nasa() {
  const W = Math.min(520, width('nasa')), H = 320, L = 48, R = W - 14, T = 24, B = H - 38, P = FAINT.passes;
  const all = P.flatMap(p => [p.published, p.ours]), lo = Math.min(...all) - 0.01, hi = Math.max(...all) + 0.01;
  const X = scale(lo, hi, L, R), Y = scale(lo, hi, B, T);
  let b = '';
  for (const t of ticks(lo, hi, 0.02)) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, t.toFixed(2), 'text-anchor="end"') + (Math.round(t * 50) % 2 && W < 420 ? '' : text(X(t), B + 18, t.toFixed(2), 'text-anchor="middle"'));
  b += `<path d="M${L} ${B}L${R} ${T}" stroke="${GREY}" stroke-width="1.5" stroke-dasharray="2 4"/>`;
  b += text(0, 12, 'This site, Mach') + text(R, H - 3, 'NASA, Mach', 'text-anchor="end"') + text(X(hi - 0.008), Y(hi - 0.008) + 34, 'Same answer');
  for (const p of P) b += `<circle cx="${X(p.published)}" cy="${Y(p.ours)}" r="5" fill="${BLUE}" stroke="#f2f6fc" stroke-width="2"/>`;
  put('nasa', W, H, b, `NASA's published limit against this site's for ${P.length} passes`, (x, y) => {
    const far = q => Math.hypot(X(q.published) - x, Y(q.ours) - y), p = closest(P, far);
    return far(p) > 24 ? null : { say: `Flight ${p.flight}\nNASA ${p.published.toFixed(3)}\nThis site ${p.ours.toFixed(3)}`, mark: `<circle cx="${X(p.published)}" cy="${Y(p.ours)}" r="7" fill="none" stroke="${INK}" stroke-width="2"/>` };
  });
}

function miss() {
  const W = Math.min(520, width('miss')), H = 320, L = 48, R = W - 8, T = 30, B = H - 46;
  const D = FORECAST.leads, { base, per_hour } = FORECAST.margin, step = D[1].from_h - D[0].from_h, end = D.at(-1).from_h + step;
  const top = Math.ceil(Math.max(base + end * per_hour, ...D.flatMap(d => [-d.p5, d.p95])) * 50 + 0.1) / 50;
  const X = scale(0, end, L, R), Y = scale(-top, top, B, T);
  let b = '';
  for (const t of ticks(-top, top, 0.02)) b += rule(L, Y(t), R, Y(t)) + text(L - 8, Y(t) + 4, signed(t).replace(/0$/, '') || '0', 'text-anchor="end"');
  for (const d of D) {
    const x = X(d.from_h + step / 2), w = Math.min(24, X(step) - X(0) - 6);
    b += `<rect x="${x - w / 2}" y="${Y(d.p95)}" width="${w}" height="${Y(d.p5) - Y(d.p95)}" rx="4" fill="#9cc3f5"/><path d="M${x - w / 2} ${Y(d.p50)}h${w}" stroke="${BLUE}" stroke-width="2"/>`;
  }
  b += `<path d="M${X(0)} ${Y(base)}L${X(end)} ${Y(base + end * per_hour)}" stroke="${INK}" stroke-width="2"/>`;
  for (const h of ticks(0, end, 24)) b += text(X(h), B + 18, h, h === end ? 'text-anchor="end"' : 'text-anchor="middle"');
  b += text(0, 12, 'Forecast limit minus balloon limit, Mach') + text(R, H - 6, 'Hours ahead', 'text-anchor="end"') + text(X(1), Y(base + 24 * per_hour) - 10, 'Forecast allowance', 'class="strong"');
  put('miss', W, H, b, 'How far forecast limits were from balloon limits, by hours ahead', x => {
    const d = closest(D, q => Math.abs(X(q.from_h + step / 2) - x));
    return { say: `${d.from_h} to ${d.from_h + step} hours ahead\n90% between ${signed(d.p5)} and ${signed(d.p95)}\nMiddle ${signed(d.p50)}\n${int(d.n)} comparisons`, mark: '' };
  });
  $('miss-table').innerHTML = rows(['Hours ahead', 'Lowest 5% below', 'Middle', 'Highest 5% above', 'Comparisons'], D.map(d => [`${d.from_h} to ${d.from_h + step}`, signed(d.p5), signed(d.p50), signed(d.p95), int(d.n)]));
}

/** Fills in the page the first time it is opened, and redraws it after that. */
let ready = false;
export function show() {
  if (!ready) {
    ready = true;
    $('station').innerHTML = '<option value="all">Nebraska to New York, five stations at once</option>' + YEAR.stations.map(x => `<option value="${x.id}">${x.name}</option>`).join('');
    $('station').onchange = often;
    const at = h => (FORECAST.margin.base + h * FORECAST.margin.per_hour).toFixed(3);
    $('nasa-say').textContent = `In 2012 NASA flew an F-18 close to its own boom limit over California. For ${FAINT.passes.length} passes, the limit NASA published is compared with the one this site works out from that day's weather balloons. The typical difference is ${FAINT.rms.toFixed(3)} Mach and the largest is ${FAINT.largest.toFixed(3)}. NASA's limits hardly changed over those days and were worked out from weather too, so this checks the level and does not prove what people on the ground would hear.`;
    $('miss-say').textContent = `Limits from ${FORECAST.runs} forecasts are compared with limits from weather balloons at ${FORECAST.held_out.stations.groups} stations. Each bar holds 90% of the comparisons. A day ahead, 95% of forecast limits were less than ${at(24)} Mach too fast, and three days ahead less than ${at(72)}. The dark line is that allowance.`;
    $('nasa-table').innerHTML = rows(['Flight', 'NASA', 'This site', 'Difference'], FAINT.passes.map(p => [p.flight, p.published.toFixed(3), p.ours.toFixed(3), signed(p.ours - p.published)]));
  }
  often();
  nasa();
  miss();
}
