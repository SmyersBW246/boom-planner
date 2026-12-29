# Reviews

Each stage was checked before the next began. "Self" means the author of the stage did the check. The independent review is at the end.

| Stage | Checked by | What was checked | Found and fixed |
|---|---|---|---|
| Physics core | Self | Five hand checks from docs/HANDOFF.md, ray tracing against the formula, wind symmetry | Test wind profile had a kink between samples; test fixed, physics unchanged |
| Loaders | Self | Real saved data and deliberately damaged copies | Forecast levels under the ground at Denver are dropped |
| Sources | Self | Each source marked opened or not read in SOURCES.md | "First" claims dropped, since DLR published a year study |
| Studies | Self | Counts, worst cases, NASA table read from the page images | Caption now says NASA's thresholds came from weather |
| Page | Self | Finished file's answers against the command line, 7 bad questions, desktop, tablet and phone, lost connection, keyboard | Height axis used the wrong feet constant; altitude label mixed two kinds of altitude; labels overlapped on phones |
| National planner | Self | 9 answers from the built page against the native program, 5 bad questions, 430 airports, the map projection both ways, the 0.5 degree grid against the full one, desktop, tablet and phone sizes, keyboard, exports, shared links and every source link | Speeds rounded two ways, the speed readout failed on first load, clipped airport names, a "download" label in the saved copy |

## Independent review

A separate reviewer, which had not worked on the code, read everything, wrote its own solver for the physics and used the finished page. Its Denver to New York limits matched to 0.0001 Mach. It confirmed the formulas, wind direction, altitude conversion, dropped underground levels, flight times and study figures. It did not check the contents of the two 1970s NASA reports, the balloon archive links, colour contrast or a screen reader.

| Found | Fixed |
|---|---|
| The headline ignored the lower limit for sound heading off to one side and could be up to 0.007 Mach too high | The quiet limit is now never above it, and the page has a message for that case |
| "Only a little shorter" was wrong for the time saved at Mach 1.10, and balloon launches were called days | Now says 23% less time, and "times" |
| Wrong statement about what a longer pressure wave changes | Corrected: it lowers the limits for the chosen flight, and the study sections stay as they are |
| "People below hear no boom" ignored the faint rumble | Now says no boom lands and a faint rumble may still carry down |
| README's New York to Denver example could not be reproduced | Now uses the saved forecast in the repository: Mach 1.23 and 83 knots |
| Too many elevation requests gave an unhelpful error | Heights are remembered and the message says to wait |
| Missing map key, faint route line, slider and headline rounded differently, year section opened on one station | All fixed |

While checking these fixes I used up the weather service's hourly allowance. The command line waited without saying anything; it now shows the reason and stops. The page now says whether to wait a minute or an hour.

After the change the studies were run again. In 13,188 balloon limits, due east and due west, the off-track limit was never the lower one, so the year figures did not move. The forecast comparison moved slightly and still rounds to the same figures. The NASA comparison uses the limit with no margin and did not change.

## Independent review of the national planner

A separate reviewer, which had not worked on the code, read the national planner and recomputed parts of it. Its great circle distances matched on five routes, its limits matched on four, and it confirmed the wind direction, units and grid decoding. It did not use the page in a browser, compare the weather files with NOAA's own, or check flight times, boom pressure, the ray drawing, outside links or a real deploy.

| Found | Fixed |
|---|---|
| A refused route left the old numbers under the new city names | The old results keep their own names and are greyed out until a new plan works |
| Exports and shared links could mix new choices with old results | They use the choices behind the results on screen, and are off while those are out of date |
| The method page said humidity was part of the calculation | It is left out, and the page now says so and that this lowers the limit slightly |
| "Margin on both sides" was wrong | The page was corrected first. The margin was then extended to every direction, as described in the next section |
| The 0.028 Mach forecast error was given without its conditions | The page now says it is for 45,000 ft and the next few hours |
| The table could round a flown Mach number up past its limit | It now rounds down |
| The latest departure left too few forecast hours for a strong headwind | It now allows for 650 km/h over the ground, and says when a departure was moved |

## The safety margin to the side, December 21, 2026

The website work noticed that the quiet limit kept its margin only for sound heading straight ahead. Sound spreading to the side was only held to the bare edge. The margin now applies in every direction. A new test traces the sound at each angle on 300 random days, and the old code fails it.

On the saved Denver to New York forecast, in twelve directions, the limit drops by 0.003 Mach in the middle case, 0.012 at the 95% mark and 0.023 at most. The balloon study was run again. Eastbound days at Mach 1.10 or faster went from 12.5% to 11.8%, and westbound from 98.1% to 97.9%. The NASA comparison does not use the margin, so it did not change.

## Independent review of whole flights, December 21, 2026

A separate reviewer, which had not worked on the code, read the flight code and recomputed parts of it. It found no fault in the airspeed conversions, the 250 knot rule below 10,000 ft or the climb. The figures for Overture, the X-59 and the NASA study aircraft matched their sources.

| Found | Fixed |
|---|---|
| The page said it goes supersonic only when it can stay so for 200 km, but some supersonic stretches were shorter | The rule counts the distance spent speeding up and slowing down, and the page now says so |
| An aircraft with a top speed below its subsonic speed flew faster than its top speed | The lower of the two now counts, with a test |
| Concorde's range was the one for a full load | It is now 3,550 nautical miles with full tanks, and the note gives 2,760 with a full load |
| A highest altitude under 35,000 ft left the departure comparison empty | It now compares at that altitude |
| The comparison could say it saves a negative number of minutes | It now says how much longer the flight takes |
| One flight was 0.004 Mach over its limit for a moment | A new forecast hour brought colder air just before a route point. The plan now looks half a minute ahead |
| A slow aircraft could run out of forecast | The latest departure now depends on the aircraft's speed, and the page says when a departure was moved |

After the fixes, 1,053 flights were checked, which is 27 routes with every aircraft at up to four altitudes and three departure hours. Speeds were compared with the limit wherever the step and the route points on both sides fell in the same forecast hour. The old code went over by more than 0.001 Mach on 2 flights and the new code on none. Steps where the forecast hour changes between two points were left out, since the limit itself changes there.

## One site, 2026-12-22

Checked by me, with no outside reviewer yet. The studies page was opened from a direct link and from the menu at desktop and phone widths, with no console errors and nothing wider than the screen. The station picker, the tables and the three menu links worked. All Rust tests pass and the site still gives the same answers as the native program. A new test fails if a link inside the page leads nowhere or the studies script fills in a place that does not exist.

| Found | Fixed |
|---|---|
| Changing the plan would have rewritten the menu link to the new page | Only the planner links are rewritten |
| The station count in the forecast check was typed in by hand | It is read from the results |
| A direct link opened slightly below the top of the page, and a chart label sat on a bar | Both moved |

## Fuel and the faster path, 2026-12-22

Checked by me before the independent review below.

| Check | Result |
|---|---|
| Fuel against published figures | Within 5% for Concorde and the NASA study jet at cruise speed. Nothing published to compare at quiet speeds |
| 135 curved paths on seven route and hour pairs against the search | None faster by more than 0.4 minutes. Measured before the turn rule below was added and not repeated since |
| A bent path flown through the full calculation | Same time as the search gave, and never above the planned limit |
| In the browser on Los Angeles to New York | The search took 8 seconds. The dashed line, going back, changing the altitude, reopening a link and the message for no gain all worked, at desktop and 375 pixel widths, with no console errors |

### Bent paths on old forecasts

123 days from 2022 to 2026, six routes, Concorde at 40,000 ft, forecasts 24 hours ahead with the weather held still. The check is the start of the NOAA run made a day later, so it is the same model and no balloons are involved. Run with `boom-ingest bends DIR OUT.json`, saved in `results/bends.json`.

| | Safer margin | Faster margin |
|---|---|---|
| Flights that gain a minute or more | 18% of 738 | 14% of 738 |
| Typical and largest gain | 1.5 and 6.4 min | 1.6 and 7.8 min |
| Boom lands somewhere, shortest against bent | 0% and 0% | 0.9% and 2.8% |
| Over the quiet limit somewhere, shortest against bent | 0% and 0.8% | 3.8% and 15.1% |

The last two rows cover only the flights that were bent, 118 and 106 of them.

### Independent review

| Finding | What was done |
|---|---|
| At a turn the speed was checked only on the outgoing course. Los Angeles to Dallas over Denver reached Mach 1.054 where the incoming limit was 0.999 | Fixed with the lowest limit through the turn, and a test added |
| A damaged turning point in a link stopped the page | Fixed for any turning point the planner cannot use, including ones off the map. The page says so and shows the shortest path |
| A note gave Concorde 2,760 nautical miles for the wrong kind of flight | Fixed against the source |
| Turning points from an old link were called the fastest path found | Fixed |
| The fuel check ignored that the published figure was for air 15 °C colder than standard | Fixed. The estimate is now 1% high in place of a looser match |
| The airliner comparison and the 30 degree turn limit were described wrongly | Fixed |
| Keyboard focus was lost after a search | Fixed |
| Very long flights with several stops could run past the hours of forecast loaded | Left as it is. The three spare hours cover the flights this map allows |

The review did not open the NASA jet's report or run the page in a browser.

### Rumble and secondary booms

| Check | Result |
|---|---|
| Rumble against 25 FaINT passes | Too low on all 19 with one buffer of room or more. Between a quarter and 1.6 times the measurement on the 6 with less |
| Secondary boom ray in the 1979 FAA study | Time and turning height within 3%, distance within 4% |
| Secondary boom pressure in the same weather | 0.2 to 0.4 psf from zero to peak. The study measured 0.11 to 0.20 on average from lowest to highest, so the estimate reads high |

An independent review of the code, sources and wording followed.

| Finding | What was done |
|---|---|
| The FaINT distances were read as height above the ground. They start one buffer up | Checked in the paper and fixed. The text had said the theory read high near the turn and matched halfway, which was wrong |
| The page led with the theory where it is known to be too low | Fixed. The measured range comes first and the page says the theory reads low |
| The whole-flight check used the ground track, and the panel for one place used the heading | Fixed. Both use the heading |
| Only sound going straight down was used for the rumble, though sound to the side can turn back lower in a crosswind | Fixed. The strongest value within 60 degrees is used |
| Without the upper air file the rumble was lost too | Fixed, with a test |
| Sound that bounced off the ground and bent back in the jet stream was described as coming from the upper air | Fixed on the page and in the methods |

The review did not check the FAA proposal, the 1979 study's numbers or the page in a browser.

## Saved plan replayed, 2026-12-22

One flight, Los Angeles to New York at 40,000 ft, planned on NOAA's run of 21 December 18:00 UTC and replayed in the run of 22 December 06:00 UTC. Results are in `results/replay-LAX-JFK.json`.

- Quiet limits moved by -0.014 to +0.016 Mach, and by -0.002 on average, over the 32 points that had a limit in both.
- None of the 21 supersonic points went over the quiet limit. The least room was 0.015 Mach, 1,280 nautical miles out.
- The later run is still a forecast, 2 to 5 hours old over the flight, from the same model. No balloons are involved, and one flight says little about how often this holds.
- Only the points in the file are checked, about 40 nautical miles apart.
- In its own forecast the plan comes back within 0.002 Mach. The two points that differ are turning points. The code from before the turn fix (`0a79372`) repeats the file exactly, so it was saved from a page built before that fix.

## Worldwide planner, 2026-12-22

A separate AI reviewer read the `global` branch against `main`. It found no serious error in the physics, the dateline or the poles, and five places where the words said too much.

| Finding | Result |
|---|---|
| "Always stop short of land" covered only booms of 0.11 psf or more, checked every 40 km | Fixed on the page and in the methods |
| Grey areas were blamed on weather even when "Stay below Mach 1" caused them | Fixed |
| The distance a boom reaches was called "to the side" but includes the distance ahead | Fixed |
| The 200 km rule is checked at points up to 80 km apart, so the sure distance is about 160 km | Stated in the methods |
| Two assumptions still described the older grid and left out the 8 full speed checks | Fixed |

My own checks before it found that a Mach 2 aircraft slowed too late before the coast, that the replay tool read world hours wrongly, and that the publish workflow still fetched the US forecast. All three are fixed.

The review did not cover the engine tests, the page in a browser, the DLR papers or the README figures.

## Distance from the coast, 2026-12-22

My own check of the change from a fixed 200 km to the boom's real reach plus 30 km. No separate reviewer has read it.

- All Rust tests and `npm test` pass, with a new test that the footprint covers the reach.
- 46 flights, 23 routes in two aircraft, on the saved forecast. No boom of 0.11 psf or more landed on land. The least gap was 32.5 km, and the aircraft came within 43 to 111 km of land while making a boom.
- The 30 km was tested by comparing a forecast with one made 24 hours later, 126,400 times over sea (`results/margin-check.json`). The boom landed less than 17 km closer to land than planned in 95% and less than 30 km closer in 98%. In the worst case it was 202 km closer, so the margin does not cover every day.
- Both are forecasts from the same model. No measured boom at sea was used.
- Concorde's 30 nautical miles comes from page 3 of the DLR paper at https://elib.dlr.de/215589/ and the 5 km example from https://elib.dlr.de/205747/.
- Times on the same forecast, new against old: New York to London 245 and 253 minutes in Overture, 238 and 247 in Concorde. Los Angeles to Tokyo 344 and 354. London to Singapore 570 and 583.
- The page was checked in a browser at desktop and phone widths with no errors.
