// Serves dist/web on this computer only, with the headers the real host will send.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const root = path.resolve('dist/web'), port = +process.argv[2] || 8790;
const types = { html: 'text/html; charset=utf-8', js: 'text/javascript', css: 'text/css', wasm: 'application/wasm', json: 'application/json', woff2: 'font/woff2' };
const rules = [];
for (const line of fs.readFileSync('web/_headers', 'utf8').split('\n')) {
  if (/^\//.test(line)) rules.push({ on: line.trim(), set: [] });
  else if (/^\s+[\w-]+:/.test(line)) rules.at(-1).set.push(line.trim().split(/:\s(.*)/s).slice(0, 2));
}
http.createServer((q, r) => {
  const url = decodeURIComponent(new URL(q.url, 'http://x').pathname), file = path.join(root, url === '/' ? 'index.html' : url);
  for (const { on, set } of rules) if (on === url || (on.endsWith('*') && url.startsWith(on.slice(0, -1)))) for (const [k, v] of set) if (k !== 'Strict-Transport-Security') r.setHeader(k, v);
  if (!file.startsWith(root + path.sep) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { r.writeHead(404); return r.end('Not found'); }
  r.setHeader('Content-Type', types[path.extname(file).slice(1)] ?? 'application/octet-stream');
  fs.createReadStream(file).pipe(r);
}).listen(port, '127.0.0.1', () => console.log(`http://localhost:${port}`));
