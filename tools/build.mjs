// Builds dist/boom-planner.html: one file with everything inside.
import fs from 'node:fs';
import { build } from 'esbuild';

const json = p => JSON.parse(fs.readFileSync(p, 'utf8'));
const b64 = p => fs.readFileSync(p).toString('base64');
const year = json('results/year-2026.json');
const fc = json('results/forecast.json');
const bins = {};
for (const [f, b] of fc.pairs) {
  const k = Math.max(-10, Math.min(10, Math.round((f - b) / 0.005)));
  bins[k] = (bins[k] || 0) + 1;
}
const SAVED_AT = '2026-12-21T23:45:00Z'; // when data/sample/den-jfk.json was downloaded
const saved = json('data/sample/den-jfk.json');
const data = {
  WASM: b64('target/wasm32-unknown-unknown/release/boom_web.wasm'),
  MAP: json('site/data/map.json'),
  YEAR: year,
  FAINT: { rms: json('results/faint.json').rms, passes: json('results/faint.json').passes.map(p => [p.flight, p.published, p.ours]) },
  FORECAST: { soundings: fc.soundings, ...fc.limit, bins },
  SAVED: saved,
  SAVED_AT: SAVED_AT,
};
const plugin = {
  name: 'data',
  setup(b) {
    b.onResolve({ filter: /^data$/ }, () => ({ path: 'data', namespace: 'data' }));
    b.onLoad({ filter: /.*/, namespace: 'data' }, () => ({
      contents: Object.entries(data).map(([k, v]) => `export const ${k} = ${JSON.stringify(v)};`).join('\n'),
    }));
  },
};
const out = await build({ entryPoints: ['site/app.js'], bundle: true, minify: true, write: false, format: 'esm', target: 'es2022', plugins: [plugin] });
const font = w => `@font-face{font-family:B612;font-weight:${w};font-display:swap;src:url(data:font/woff2;base64,${b64(`node_modules/@fontsource/b612/files/b612-latin-${w}-normal.woff2`)}) format("woff2")}`;
const css = font(400) + font(700) + fs.readFileSync('site/style.css', 'utf8');
const js = out.outputFiles[0].text.replaceAll('</script', '<\\/script');
const html = fs.readFileSync('site/index.html', 'utf8')
  .replace('<!--STYLE-->', () => `<style>${css}</style>`)
  .replace('<!--SCRIPT-->', () => `<script type="module">${js}</script>`);
fs.mkdirSync('dist', { recursive: true });
fs.writeFileSync('dist/boom-planner.html', html);
console.log('dist/boom-planner.html', (html.length / 1e6).toFixed(2), 'MB');
