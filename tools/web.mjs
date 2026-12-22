// Builds the planner: dist/web/ for hosting, or with --saved <folder>
// a single file, dist/boom-planner.html, with those forecast hours inside.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { gzipSync } from 'node:zlib';
import { build } from 'esbuild';

const at = process.argv.indexOf('--saved'), folder = at > 0 ? process.argv[at + 1] : null;
const json = p => JSON.parse(fs.readFileSync(p, 'utf8'));
const wasm = fs.readFileSync('target/wasm32-unknown-unknown/release/boom_web.wasm');
const [terrain, land, people] = ['world-terrain', 'land', 'people'].map(n => fs.readFileSync(`web/data/${n}.bin`));
const code = fs.readFileSync('Cargo.toml', 'utf8').match(/^version\s*=\s*"(.+?)"/m)?.[1] ?? '0.1.0';
// The margin was measured on a half-degree hourly forecast. The world forecast is on a one-degree
// grid every three hours, which adds a little error (see ASSUMPTIONS.md).
const COARSER = 0.0012, margin = json('results/forecast.json').margin;
const data = { WORLD: json('web/data/world.json'), AIRPORTS: json('web/data/airports.json'), AIRCRAFT: json('web/data/aircraft.json'), ROUTES: json('web/data/routes.json'), MARGIN: { ...margin, base: margin.base + COARSER }, YEAR: json('results/years.json'), FAINT: json('results/faint.json'), FORECAST: json('results/forecast.json'),
  // The chance of a boom somewhere on a flight, as [hours ahead, start, rate per 1,000 km above Mach 1], by extra margin.
  RATES: Object.groupBy(json('results/past.json').flights.map(f => ({ extra: f.extra, row: [f.hours_ahead, f.rule.start, f.rule.per_1000_km] })), f => f.extra), BUILT: code };

const js = modules => ({
  name: 'virtual',
  setup(b) {
    b.onResolve({ filter: /^(data|names|saved)$/ }, a => ({ path: a.path, namespace: 'virtual' }));
    b.onResolve({ filter: /^source$/ }, () => ({ path: path.resolve(folder ? 'web/source-saved.js' : 'web/source-hosted.js') }));
    b.onLoad({ filter: /.*/, namespace: 'virtual' }, a => ({ contents: Object.entries(modules[a.path]).map(([k, v]) => `export const ${k} = ${JSON.stringify(v)};`).join('\n') }));
  },
});
const bundle = async (entry, modules = {}) => (await build({ entryPoints: [entry], bundle: true, minify: true, write: false, format: 'esm', target: 'es2022', plugins: [js(modules)] })).outputFiles[0].text;
const KEYS = [['top_mach', 'Top Mach'], ['subsonic', 'Subsonic Mach'], ['ceiling_ft', 'Highest altitude, ft'], ['climb_fpm', 'Climb, ft per minute'], ['takeoff_kt', 'Takeoff, knots'], ['landing_kt', 'Landing, knots'], ['range_nmi', 'Range, nautical miles']];
const planesTable = `<div class="scroll"><table><thead><tr><th>Aircraft</th>${KEYS.map(k => `<th>${k[1]}</th>`).join('')}<th>Source</th></tr></thead><tbody>${data.AIRCRAFT.map(a =>
  `<tr><td>${a.name}</td>${KEYS.map(([k]) => `<td>${a[k] === null ? 'Not published' : a[k].toLocaleString('en-US') + (a.assumed.includes(k) ? '*' : '')}</td>`).join('')}<td><a href="${a.source[1]}">${a.source[0]}</a></td></tr>`).join('')}</tbody></table></div>`;
const page = (head, script) => fs.readFileSync('web/index.html', 'utf8').replace('<!--HEAD-->', () => head)
  .replace('<!--METHODS-->', () => fs.readFileSync('web/methods.html', 'utf8').replace('<!--AIRCRAFT-->', () => planesTable)).replace('<!--EVIDENCE-->', () => fs.readFileSync('web/evidence.html', 'utf8')).replace('<!--SCRIPT-->', () => script);
const fontFile = w => fs.readFileSync(`node_modules/@fontsource/b612/files/b612-latin-${w}-normal.woff2`);
const face = (w, url) => `@font-face{font-family:B612;font-weight:${w};font-display:swap;src:url(${url}) format("woff2")}`;
const style = fs.readFileSync('web/style.css', 'utf8');
const worker = await bundle('web/worker.js');

if (folder) {
  const manifest = json(path.join(folder, 'manifest.json')), b64 = b => b.toString('base64');
  const HOURS = Object.fromEntries([...manifest.hours, ...(manifest.upper ? [manifest.upper] : [])].map(h => [h.file, b64(fs.readFileSync(path.join(folder, h.file)))]));
  const app = await bundle('web/app.js', { data, saved: { WASM: b64(gzipSync(wasm, { level: 9 })), TERRAIN: b64(gzipSync(terrain, { level: 9 })), LAND: b64(gzipSync(land, { level: 9 })), PEOPLE: b64(gzipSync(people, { level: 9 })), WORKER: worker, MANIFEST: manifest, HOURS } });
  const css = [400, 700].map(w => face(w, `data:font/woff2;base64,${b64(fontFile(w))}`)).join('') + style;
  const html = page(`<style>${css}</style>`, `<script type="module">${app.replaceAll('</script', '<\\/script')}</script>`);
  fs.mkdirSync('dist', { recursive: true });
  fs.writeFileSync('dist/boom-planner.html', html);
  console.log('dist/boom-planner.html', (html.length / 1e6).toFixed(2), 'MB');
} else {
  // Everything but the page and the forecast has its contents in its name, so browsers can keep it.
  const out = 'dist/web';
  fs.rmSync(`${out}/a`, { recursive: true, force: true });
  fs.mkdirSync(`${out}/a`, { recursive: true });
  const put = (name, body) => {
    const [stem, end] = name.split('.'), file = `a/${stem}-${crypto.createHash('sha256').update(body).digest('hex').slice(0, 10)}.${end}`;
    fs.writeFileSync(`${out}/${file}`, body);
    return file;
  };
  const names = { WASM: put('physics.wasm', wasm), TERRAIN: put('terrain.bin', terrain), LAND: put('land.bin', land), PEOPLE: put('people.bin', people), WORKER: put('worker.js', worker) };
  const fonts = [400, 700].map(w => [w, put(`b612${w}.woff2`, fontFile(w))]);
  const css = put('style.css', fonts.map(([w, f]) => face(w, f.slice(2))).join('') + style);
  const app = put('app.js', await bundle('web/app.js', { data, names }));
  fs.writeFileSync(`${out}/index.html`, page(`<link rel="stylesheet" href="${css}">\n<link rel="preload" href="${names.WASM}" as="fetch" crossorigin>`, `<script type="module" src="${app}"></script>`));
  fs.copyFileSync('web/_headers', `${out}/_headers`);
  console.log(out, fs.readdirSync(`${out}/a`).join(' '));
}
