// Flies a plan saved from the planner ("Save JSON") through another
// forecast, to see whether its speeds would still have been quiet.
//
//   boom-ingest DIR --run YYYYMMDDHH --hours N     fetch the weather first
//   node tools/replay.mjs PLAN.json DIR [OUT.json]
//
// Give it the plan's own forecast and it should repeat the plan. Give it a
// later one and it shows how far the plan's forecast missed.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';

const [file, dir, out] = process.argv.slice(2);
if (!dir) throw Error('usage: node tools/replay.mjs PLAN.json WEATHER_DIR [OUT.json]');
const json = p => JSON.parse(fs.readFileSync(p, 'utf8'));
const plan = json(file), { run, hours } = json(`${dir}/manifest.json`);
const airports = json('web/data/airports.json'), at = plan.airports.map(c => airports.find(a => a[0] === c));
const craft = json('web/data/aircraft.json').find(a => a.name === plan.aircraft);
if (at.length !== 2 || at.includes(undefined) || !craft) throw Error('only plans between two known airports with a listed aircraft can be replayed');

const time = t => Date.parse(t.slice(0, 16) + 'Z');
const hour = (time(plan.departure_utc) - time(hours[0].time)) / 36e5; // world files are three hours apart, the planner counts single hours
if (!(hour >= 0 && time(plan.departure_utc) <= time(hours.at(-1).time))) throw Error(`the weather in ${dir} does not hold ${plan.departure_utc}`);
const { top_mach, subsonic, ceiling_ft, takeoff_kt, landing_kt, climb_fpm, fuel = null } = craft;
// Plans from before the world version kept to the quiet limit everywhere.
const over = { 'quiet limit': { open: 'sea' }, 'below Mach 1': { open: 'sea', land: 'slow' }, 'quiet limit, and full speed over empty land': { open: 'empty' } }[plan.over_land] ?? {};
const ask = [
  { op: 'path', stops: at.map(a => [a[4], a[5]]), bends: [(plan.turning_points ?? []).map(p => p.split('/').map(Number))] },
  { op: 'flight', ...over, hour, alt_ft: plan.altitude_ft, signal_m: plan.pressure_wave_length_ft === 300 ? 91.4 : plan.pressure_wave_length_ft / 3.28084,
    allowance: { base: plan.mach_taken_off_at_forecast_start, per_hour: plan.mach_taken_off_per_hour, age_h: (time(hours[0].time) - time(run)) / 36e5 },
    craft: { top_mach, subsonic, ceiling_ft, takeoff_kt, landing_kt, climb_fpm, fuel }, fields_ft: at.map(a => a[6]) },
];
const bin = `target/release/boom-ingest${process.platform === 'win32' ? '.exe' : ''}`;
const [path, flight] = execFileSync(bin, ['ask', dir, ...ask.map(q => JSON.stringify(q))], { maxBuffer: 1e8 }).toString().trim().split('\n').map(JSON.parse);
for (const a of [path, flight]) if (a.error || 'need' in a) throw Error(a.error ?? `hour ${a.need} is missing`);
if (flight.points.length !== plan.points.length) throw Error('the replayed route has a different number of points');

// The plan's own speeds against the limit in this weather, where it was supersonic.
const cut = m => m > 1 ? Math.floor(m * 1000 + 1e-6) / 1000 : null;
const rows = plan.points.map((p, i) => {
  const now = flight.points[i];
  if (Math.abs(now.lat - p.latitude) > 1e-3 || Math.abs(now.lon - p.longitude) > 1e-3) throw Error(`point ${i} moved`);
  return { open: now.open === true, time_utc: p.time_utc, distance_nmi: p.distance_nmi, mach_flown: p.mach_flown, limit_in_plan: p.quiet_limit_mach_if_the_forecast_is_right, limit_now: cut(now.limit.buffered), edge_now: cut(now.limit.offtrack) };
});
// Over open sea the boom is meant to land, so only the quiet parts are held to the limit.
const fast = rows.filter(r => r.mach_flown > 1 && !r.open).map(({ open, ...r }) => r), sea = rows.filter(r => r.mach_flown > 1 && r.open).length, room = r => (r.limit_now ?? 1) - r.mach_flown;
const both = rows.filter(r => r.limit_in_plan && r.limit_now), miss = both.map(r => r.limit_now - r.limit_in_plan);
const round = x => +x.toFixed(4), least = fast.reduce((a, b) => room(b) < room(a) ? b : a, fast[0]);
const result = {
  plan: file.split(/[\\/]/).pop(), plan_run_utc: plan.forecast_run_utc, replay_run_utc: run.slice(0, 16),
  points: rows.length, supersonic_points: fast.length, full_speed_points: sea || undefined,
  over_the_quiet_limit: fast.filter(r => room(r) < -1e-9).length, over_the_edge: fast.filter(r => r.mach_flown > (r.edge_now ?? 1) + 1e-9).length,
  least_room_mach: least && round(room(least)), least_room_at_nmi: least?.distance_nmi,
  limit_change: { points: both.length, mean: round(miss.reduce((a, b) => a + b, 0) / miss.length), lowest: round(Math.min(...miss)), highest: round(Math.max(...miss)) },
  minutes_in_plan: plan.takeoff_to_landing_minutes, minutes_replanned: +flight.minutes.toFixed(1), supersonic: fast,
};
if (out) fs.writeFileSync(out, JSON.stringify(result, null, 1) + '\n');
console.log(JSON.stringify({ ...result, supersonic: undefined }, null, 1));
