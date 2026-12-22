# Saved plans

Flights saved from the national planner. They are predictions made by this project, not measurements, so they are not evidence that the physics is right.

| File | What it is | Replay |
|---|---|---|
| `boom-planner-LAX-JFK-2026-12-22T0800Z-40000ft.json` | Concorde, Los Angeles to New York at 40,000 ft, leaving 2026-12-22 08:00 UTC, NOAA run of 2026-12-21 18:00 UTC, safer margin, path bent to suit the weather | `results/replay-LAX-JFK.json` |

To replay a plan in later weather:

```
boom-ingest DIR --run 2026122206 --hours 8
node tools/replay.mjs data/plans/PLAN.json DIR OUT.json
```
