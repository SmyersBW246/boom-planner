// Makes site/data/map.json: state outlines, cities and airports.
// Usage: node tools/map.mjs places.geojson airports.csv
import fs from 'node:fs';
import { mesh } from 'topojson-client';
import { project } from '../site/project.js';

const [places, airports] = process.argv.slice(2);
const us = JSON.parse(fs.readFileSync('node_modules/us-atlas/states-albers-10m.json'));
const away = new Set(['02', '15', '60', '66', '69', '72', '78']);
const states = { type: 'GeometryCollection', geometries: us.objects.states.geometries.filter(g => !away.has(g.id)) };
const path = lines => lines.map(line => {
  let last = [-9, -9];
  const keep = line.filter((p, i) => {
    const far = Math.hypot(p[0] - last[0], p[1] - last[1]) > 0.9;
    if (far || i === line.length - 1) { last = p; return true; }
    return false;
  });
  return keep.length < 3 ? '' : 'M' + keep.map(p => p.map(v => +v.toFixed(1)).join(' ')).join('L');
}).join('');
const outline = path(mesh(us, states, (a, b) => a === b).coordinates);
const borders = path(mesh(us, states, (a, b) => a !== b).coordinates);

const cities = JSON.parse(fs.readFileSync(places)).features.map(f => f.properties)
  .filter(p => p.adm0_a3 === 'USA' && p.pop_max >= 200000 && project(p.latitude, p.longitude))
  .filter(p => !['Alaska', 'Hawaii'].includes(p.adm1name))
  .sort((a, b) => b.pop_max - a.pop_max)
  .map(p => [p.name, +p.latitude.toFixed(3), +p.longitude.toFixed(3), Math.round(p.pop_max / 1000)]);

const want = { ATL: 'Atlanta', BOS: 'Boston', ORD: 'Chicago', DFW: 'Dallas', DEN: 'Denver', DTW: 'Detroit', IAH: 'Houston', MCI: 'Kansas City', LAS: 'Las Vegas', LAX: 'Los Angeles', MIA: 'Miami', MSP: 'Minneapolis', JFK: 'New York', PHX: 'Phoenix', PDX: 'Portland', SLC: 'Salt Lake City', SAN: 'San Diego', SFO: 'San Francisco', SEA: 'Seattle', IAD: 'Washington' };
const rows = fs.readFileSync(airports, 'utf8').split('\n').map(r => (r.match(/("([^"]|"")*"|[^,]*)(,|$)/g) || []).map(c => c.replace(/,$/, '').replace(/^"|"$/g, '')));
const col = Object.fromEntries(rows[0].map((c, i) => [c, i]));
const ports = Object.entries(want).map(([code, name]) => {
  const r = rows.find(r => r[col.iata_code] === code && r[col.iso_country] === 'US');
  return [code, name, +(+r[col.latitude_deg]).toFixed(4), +(+r[col.longitude_deg]).toFixed(4)];
});
fs.writeFileSync('site/data/map.json', JSON.stringify({ outline, borders, cities, ports }));
console.log(outline.length, borders.length, cities.length, ports.map(p => p.join(' ')).join('\n'));
