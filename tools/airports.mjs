// Makes web/data/airports.json: airports with scheduled flights in the
// contiguous United States, as [code, name, city, state, latitude, longitude, height in feet].
// Usage: node tools/airports.mjs airports.csv   (from ourairports.com, public domain)
import fs from 'node:fs';

const cells = r => (r.match(/("([^"]|"")*"|[^,]*)(,|$)/g) || []).map(c => c.replace(/,$/, '').replace(/^"|"$/g, '').replaceAll('""', '"'));
const [head, ...rows] = fs.readFileSync(process.argv[2], 'utf8').split('\n').map(cells);
const col = n => { const i = head.indexOf(n); if (i < 0) throw new Error(`no column ${n}`); return i; };
const [code, name, city, region, country, lat, lon, kind, flights, feet] =
  ['iata_code', 'name', 'municipality', 'iso_region', 'iso_country', 'latitude_deg', 'longitude_deg', 'type', 'scheduled_service', 'elevation_ft'].map(col);
const out = rows
  .filter(r => r[country] === 'US' && !['US-AK', 'US-HI'].includes(r[region]) && r[flights] === 'yes')
  .filter(r => ['large_airport', 'medium_airport'].includes(r[kind]) && /^[A-Z]{3}$/.test(r[code]))
  .map(r => [r[code], r[name], r[city], r[region].slice(3), +(+r[lat]).toFixed(4), +(+r[lon]).toFixed(4), Number(r[feet])])
  .sort((a, b) => a[0] < b[0] ? -1 : 1);
if (new Set(out.map(r => r[0])).size !== out.length) throw new Error('repeated code');
if (out.some(r => !(r[4] > 24 && r[4] < 50 && r[5] > -125.5 && r[5] < -66))) throw new Error('airport outside the area');
if (rows.length && out.some(r => !(r[6] > -250 && r[6] < 10000))) throw new Error('airport height missing or wrong');
fs.writeFileSync('web/data/airports.json', '[\n' + out.map(r => JSON.stringify(r)).join(',\n') + '\n]\n');
console.log(out.length, 'airports');
