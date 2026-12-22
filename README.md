# Boom planner

Pick two cities and a cruise altitude. The page loads the current weather forecast and tells you the fastest a supersonic jet could fly at each point on the way without its sonic boom reaching the ground.

On the evening of December 21, 2026, a jet at 45,000 ft going from Denver to New York could cross New York at Mach 1.09. Going the other way it could do Mach 1.23, because an 83 knot headwind slowed it over the ground.

## How it works

Air is colder at cruise altitude than near the ground, and sound travels faster in warm air. A boom heading down speeds up as the air warms, bends, and turns back up before it lands if the jet is slow enough. The limit is set by the fastest layer of air below the jet, counting wind along the flight path. The method comes from two NASA reports from the 1970s, listed in [SOURCES.md](SOURCES.md), and the page keeps a safety distance between the turning height and the ground.

## What I found

| Question | Answer |
|---|---|
| Denver to New York on December 21, cruise only | 123 min at the quiet limit, 149 min at Mach 0.85 |
| New York to Denver, same evening | 133 min against 210 min |
| How often Mach 1.10 or faster works in 2026, eastbound, worst of five stations along the corridor | 11% of 333 balloon launch times |
| Same, westbound | 99.4% |
| Difference from the threshold NASA worked out for 31 test passes in 2012 | 0.006 Mach typical, 0.015 at worst |
| Limit from a forecast against the limit from a balloon | within 0.03 Mach 95% of the time |

NASA's threshold in that comparison was also calculated from weather, so it checks the formula and does not prove what people on the ground would hear.

## Run it

Build the page, then open `dist/boom-planner.html` in a browser. It is one file. It needs the internet for a live forecast and shows a saved one without it.

```
rustup target add wasm32-unknown-unknown
npm ci
npm run build
```

The same physics runs from the command line.

```
cargo run --release -p boom-cli -- route 39.86,-104.67 40.64,-73.78 --alt 45000
```

Run the tests with `cargo test --release`, then `cargo build --release` and `npm test`, which compares the finished page with the command line.

## What it leaves out

The jet flies straight and level, and climbing, turning or speeding up can focus a boom onto the ground. Turbulence is ignored. Below the turning height a faint rumble can still arrive, and the page does not predict how loud it is, so "quiet" here does not show that a flight meets the FAA's proposed limit. The full list is in [ASSUMPTIONS.md](ASSUMPTIONS.md) and [OPEN_ISSUES.md](OPEN_ISSUES.md). This is a student project and is not for flight planning.

## Layout

`crates/core` has the physics, `crates/data` reads forecasts and balloon files, `crates/cli` is the command line, `crates/web` puts the same code in the page, and `site` is the page itself. [DECISIONS.md](DECISIONS.md) and [REVIEWS.md](REVIEWS.md) record what was chosen and checked.

## Credits

Built by Brewster Smyers with AI assistance (Claude) on the code, research and writing. Weather is from Open-Meteo (CC BY 4.0) and NOAA. Outlines and places are from us-atlas, Natural Earth and OurAirports. The typeface is B612.
