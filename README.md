# Boom planner

How fast can a supersonic jet fly today without its sonic boom reaching the ground?

Pick two cities, an aircraft and a cruise altitude. The page reads NOAA's weather forecast and works out the fastest quiet speed at every point on the way.

![The planner showing New York to Denver, with the speed limit coloured across the map and plotted along the route](docs/img/planner.png)

*A saved example from the December 22, 2026 forecast. The planned Boom Overture takes 2 h 32 min from New York to Denver, 50 minutes less than an ordinary airliner.*

## What I found

| Question | Answer |
|---|---|
| How often Mach 1.10 or faster works at all five balloon stations between Denver and New York at once, 2016 to 2026, eastbound | 11.8% of the time, with a 95% range of 9.2 to 14.4% |
| Same, westbound | 97.9%, with a range of 97.3 to 98.5% |
| New York to London in the planned Boom Overture at 38,000 ft, leaving at 00:00 UTC on December 23, 2026, takeoff to landing | 4 h 6 min, 1 h 44 min faster than an ordinary airliner. Full speed for 51% of the way, and booms of 0.11 lb/ft² or more stay at least 17 nautical miles from land where the page checked |
| Difference from the threshold NASA worked out for 31 test passes in 2012 | 0.006 Mach typical, 0.015 at worst |
| Boom pressure here against two worked examples from NASA | within 5% below an SR-71, 10% lower off to the side of a B-58 |

The balloon study is the one I'd look at first. Going west, the headwind slows the jet over the ground, so the quiet limit is much higher than it is going east.

<details><summary>More results</summary>

| Question | Answer |
|---|---|
| Denver to New York on December 21, cruise only | 123 min at the quiet limit, 149 min at Mach 0.85 |
| New York to Denver, same evening | 134 min against 210 min |
| Boom from a jet like Concorde at Mach 1.25 and 45,000 ft, heading east over New York in the first hour of the saved US forecast | 2.15 lb/ft², and 0.11 or more along a strip 40 miles wide |
| Limit from a forecast against the limit from a balloon, 32 forecasts from April to December 2026 | 95% of limits are less than 0.025 Mach too fast a day ahead, and 0.034 three days ahead |
| Same allowance on the first hours of forecasts from 2021 to 2026 | Holds for 94.5 to 95.5% of limits in each year, and 93% in January to March |
| Same allowance on 861 forecast files from 2022 to 2026, out to three days ahead | Holds for 95% of limits in every season half a day or more ahead |
| How often the boom would still land at one place | 5% at the quiet limit in the first 12 hours and 14% at 60 to 72 hours. About 1% or less after taking off the forecast allowance |
| Chance that no boom lands anywhere on a whole route a day ahead, estimated from simulated flights | 76% with the forecast allowance and 95% with another 0.015 Mach taken off |

NASA's threshold in that comparison was also calculated from weather, so it checks the formula and does not prove what people on the ground would hear.

The way the boom fades to either side of the flight path matches a published result from PCBoom, NASA's own boom program, within 2% of the peak pressure. That result is for one F-18 case in a standard atmosphere, read off a graph. I have asked NASA for PCBoom but have not run it.

</details>

## How it works

Air is colder at cruise altitude than near the ground, and sound travels faster in warm air. A boom heading down speeds up as the air warms, bends, and turns back up before it lands if the jet is slow enough. The limit is set by the fastest layer of air below the jet, counting wind along the flight path. The method comes from two NASA reports from the 1970s, listed in [SOURCES.md](SOURCES.md), and the page keeps a safety distance between the turning height and the ground.

Most supersonic flight happens over the ocean, so the site plans the whole world. Over the sea it flies at full speed wherever the boom lands on the water at least 30 km from any coast, worked out for each flight. Nearer land it slows to the quiet limit, or below Mach 1 if you choose that. The United States and Canada ban supersonic civil flight over land today.

## How I used AI

I chose the question and the requirements, and made the calls on things like how far a boom has to stay from the coast. Claude wrote most of the code and did much of the research and writing. The work was checked in several ways.

- The physics had to match hand calculations before any of the website was built.
- Results are compared with published NASA flight tests and worked examples, and with weather balloons.
- Separate AI reviewers read the work and looked for mistakes. What they found and what changed is in [REVIEWS.md](REVIEWS.md).
- The tests run on every push, and one of them compares the finished website with the native program.

[DECISIONS.md](DECISIONS.md) has each choice with its reason, and [docs](docs) has the original plan, the work log and seven questions I should be able to answer without notes.

## What it leaves out

The command line keeps the jet straight and level. The site adds an estimated climb and descent, flown below the speed of sound. Descending lowers the limit, and speeding up or turning above it can focus a boom onto the ground. Turbulence is ignored. The site estimates the faint rumble below the turning height and any secondary boom that comes back from high in the air. Both are rough, so "quiet" here does not show that a flight meets the FAA's proposed limit. The pressures are for a jet shaped like Concorde, and a jet built to be quiet would do better. The full list is in [ASSUMPTIONS.md](ASSUMPTIONS.md) and [OPEN_ISSUES.md](OPEN_ISSUES.md). This is a student project and is not for flight planning.

## What the site does

The site plans flights between any two of 3,206 airports around the world, with up to four places to fly over on the way. Each flight is estimated from takeoff to landing for Concorde, Boom Overture, NASA's X-59, a NASA study airliner or an aircraft with your own figures. It climbs below the speed of sound, speeds up in level flight where a quiet limit exists and slows down before the descent. Planned speeds have the forecast allowance taken off, plus another 0.015 Mach to protect the whole route unless the reader turns that off, and the page gives the chance that no boom lands anywhere on the way. The site also colours the whole map by the fastest planned speed, compares departures and altitudes, looks for a faster path around poor weather, estimates fuel for three of the aircraft, and exports the route as CSV or JSON. "Studies and checks" has the balloon study and the comparisons with NASA's flights and with balloons. Its weather comes straight from NOAA's GFS model, and all the physics runs in the reader's browser, so hosting it only takes a place to put files.

## Run it

Build it, fetch a forecast (about 37 MB for a day) and open it at http://localhost:8790.

```
rustup target add wasm32-unknown-unknown
npm ci
npm run web
cargo run --release -p boom-ingest -- dist/web/forecast --world --hours 24
npm run serve
```

`node tools/web.mjs --saved <forecast folder>` makes a single file with the forecast inside, for showing it privately.

The same physics runs from the command line, for level cruise on one route.

```
cargo run --release -p boom-cli -- route 39.86,-104.67 40.64,-73.78 --alt 45000
```

Run the tests with `cargo test --release`, then `cargo build --release` and `npm test`, which compares the finished site with the native program.

The site is not hosted anywhere yet. Putting it online takes a Cloudflare account, its token and account number saved as repository secrets, a repository variable `PUBLISH` set to `yes`, a web address switched on in `wrangler.jsonc`, and a run of the "publish" workflow. The timer that would refresh the forecast four times a day is commented out in `.github/workflows/publish.yml`.

## Layout

`crates/core` has the physics, `crates/data` reads forecasts and balloon files, `crates/cli` is the command line, `crates/web` puts the same code in the browser, `crates/ingest` fetches NOAA forecasts, and `web` is the site.

## Credits

Built by Brewster Smyers, a mechanical engineering student at Bucknell University, with AI assistance from Claude. Weather on the site is from NOAA. The command line uses Open-Meteo (CC BY 4.0). Terrain on the site is from USGS GMTED2010. Outlines and places are from us-atlas, Natural Earth and OurAirports. The typeface is B612.
