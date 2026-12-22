# Reviews

Each stage was checked before the next began. "Self" means the author of the stage did the check. The independent review is at the end.

| Stage | Checked by | What was checked | Found and fixed |
|---|---|---|---|
| Physics core | Self | Five hand checks from HANDOFF.md, ray tracing against the formula, wind symmetry | Test wind profile had a kink between samples; test fixed, physics unchanged |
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
| The method page said leaving out humidity was on the safe side | Humidity raises the limit slightly, so the page now says leaving it out lowers the limit |
| "Margin on both sides" was wrong | The added margin covers sound heading straight ahead only, and the page says so |
| The 0.028 Mach forecast error was given without its conditions | The page now says it is for 45,000 ft and the next few hours |
| The table could round a flown Mach number up past its limit | It now rounds down |
| The latest departure left too few forecast hours for a strong headwind | It now allows for 650 km/h over the ground, and says when a departure was moved |
