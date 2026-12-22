// Makes web/data/airports.json: larger airports with scheduled flights all over
// the world, as [code, name, city, state or country, latitude, longitude, height in feet].
// Usage: node tools/airports.mjs airports.csv   (from ourairports.com, public domain)
import fs from 'node:fs';

const cells = r => (r.match(/("([^"]|"")*"|[^,]*)(,|$)/g) || []).map(c => c.replace(/,$/, '').replace(/^"|"$/g, '').replaceAll('""', '"'));
const [head, ...rows] = fs.readFileSync(process.argv[2], 'utf8').split('\n').map(cells);
const col = n => { const i = head.indexOf(n); if (i < 0) throw new Error(`no column ${n}`); return i; };
const [code, name, city, region, country, lat, lon, kind, flights, feet] =
  ['iata_code', 'name', 'municipality', 'iso_region', 'iso_country', 'latitude_deg', 'longitude_deg', 'type', 'scheduled_service', 'elevation_ft'].map(col);
const lands = new Intl.DisplayNames('en', { type: 'region' });
// States and provinces for the United States and Canada, countries for the rest.
const where = r => ['US', 'CA'].includes(r[country]) ? r[region].slice(3) : lands.of(r[country]);
// Some cities come as "Ingliston, Edinburgh". The part that is in the airport's name is the useful one.
const town = r => {
  const parts = r[city].replace(/\s*\(.*\)/, '').split(',').map(p => p.trim()).filter(Boolean);
  return parts.find(p => r[name].includes(p)) || parts[0] || r[name].replace(/ (International )?Airport$/, '');
};
const all = rows.filter(r => r[flights] === 'yes' && ['large_airport', 'medium_airport'].includes(r[kind]) && /^[A-Z]{3}$/.test(r[code]));
const out = all.filter(r => r[feet] !== '')
  .map(r => [r[code], r[name], town(r).replace(/ (De|Do|Da|Dos|Del) /g, m => m.toLowerCase()), where(r), +(+r[lat]).toFixed(4), +(+r[lon]).toFixed(4), Number(r[feet])])
  .sort((a, b) => a[0] < b[0] ? -1 : 1);
if (new Set(out.map(r => r[0])).size !== out.length) throw new Error('repeated code');
if (out.some(r => !(Math.abs(r[4]) < 90 && Math.abs(r[5]) <= 180))) throw new Error('airport off the map');
if (out.some(r => !(r[6] > -1300 && r[6] < 15000))) throw new Error('airport height missing or wrong');
fs.writeFileSync('web/data/airports.json', '[\n' + out.map(r => JSON.stringify(r)).join(',\n') + '\n]\n');
console.log(out.length, 'airports,', all.length - out.length, 'left out because their height is not given');
