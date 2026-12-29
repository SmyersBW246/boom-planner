# Work log

## Next
When NASA's PCBoom arrives, run the F-18 case and a few routes against it, with the rumble and secondary booms too. Nothing goes public until Brewster says so.

## 2026-12-21
- Plan approved. Milestones 1 to 4 and issues 1 to 10 opened (repo is private).
- Physics core: 20 tests pass, including the five hand checks from HANDOFF.md, ray tracing against the cutoff formula, and wind symmetry.
- One hand check failed at first (headwind 19.98 instead of 20). The cause was the test's profile, whose wind ramp had a kink between two sample heights. The ramp now runs straight through the cruise height. The physics did not change.
- Forecast and balloon loaders: 9 tests pass, on real saved data and on deliberately damaged copies.
- First live route, Denver to New York, 45,000 ft: 123 min at the limit against 149 min at Mach 0.85. Return: 133 against 210.
- Year study, NASA comparison and forecast check done; results in `results/`.
- Page built and checked at desktop, tablet and phone sizes. README, open issues, quiz and automatic checks added.
- Independent review done, 7 points fixed, studies run again. Details in REVIEWS.md.
- Balloon study extended to 2016 to 2026, with a range on every share.
- National planner built on the `site-national` branch: any of 430 airports, a national speed map, a departure comparison and NOAA weather. Hosting is set up and switched off.
- Boom pressure added and checked against NASA TP-1122's equations and worked examples and one published PCBoom result. All Rust tests pass.
- Limit for climbing and descending paths added to the physics core. It matches equation 2 of NASA TN D-235 and ray tracing of the whole shock cone. Level results did not change. Wording that said climbing lowers the limit was corrected.
- Forecast study finished: 32 forecasts from 2026 out to 72 hours, and the first hours of archived forecasts from 2021 to 2026, against 9,246 balloon flights. The allowance was set on the 32 and covered 94.5 to 95.5% in each year of the archive.
- Whole flights added to the national planner on the `full-flight` branch: takeoff, climb, speeding up, descent and landing, four aircraft or your own figures, up to four places to fly over and 26 ready-made routes. Bugs fixed on the way: flown speed up to 0.012 Mach over the limit when the air got colder within a step or the forecast hour changed, 254 knots just under 10,000 ft on the way down, and airport heights taken from nearby peaks.
- `full-flight` merged into main. The national planner now takes the forecast allowance off by hours into the forecast instead of one fixed figure. All Rust tests and both page checks pass.
- Independent review of the joined product. No quiet limit was exceeded on about 5,300 random flights. Fixed wording that credited the forecast allowance to six years of data when it was set on April to December 2026, and added a check by season. January to March came out at 93%.

## 2026-12-22
- Planned speeds in the national planner now have the forecast allowance taken off. The route page still times its cruise at the quiet limit and shows the lower speed to hold beside it.
- Winter forecasts tested out to 72 hours with 861 NOAA forecast files from 2022 to 2026. The allowance held for 95% of limits half a day or more ahead, so it stays as it was.
- Chance of no boom anywhere on a route worked out from about 8,800 simulated flights for each forecast age. It is 76% a day ahead with the allowance and 95% with another 0.015 Mach off, which is now the default in the national planner. Results are in `results/past.json`.
- Independent review of this work found the route points were too far apart and misses were linked over too long a distance, which flattered the chance. Both were changed and the study was run again.
- Fixed a sentence on the planner that added the extra margin to the figure measured against balloons.
- One site, on the `one-site` branch. The balloon study, the NASA comparison and the forecast error chart moved into the national planner as "Studies and checks", and the older page and its build were removed. Checked in a browser at desktop and phone widths with no errors.
- Fuel and engine estimate on the `one-site` branch for Concorde, Overture and a new NASA study business jet. It lands within 5% of published fuel and range at cruise speed. At quiet speeds the flight burns about 15 to 50% more than staying subsonic, and Concorde needs reheat or cannot hold the speed above about 40,000 ft on long routes.
- Faster path search on the `one-site` branch. On request it bends the route to suit the wind and temperature while staying at or below the planned limit.
- Faster paths tested on 123 days of old forecasts from 2022 to 2026, six routes and both speed margins (`results/bends.json`). With the safer margin 18% of flights gained a minute or more, 1.5 minutes typically and 6.4 at most, and no boom landed on a bent path. With the faster margin bent paths missed their limit more often than the shortest ones, and the page now says so.
- Independent review of the fuel and path work. The planned speed was checked only on the outgoing course at a turn, so a sharp turn at a stop could put the plan over the limit coming in. It now keeps to the lowest limit on any course through the turn. Six smaller points were fixed too. Details in REVIEWS.md.
- Rumble below the turning height and secondary booms added to the national planner, with the air up to 65 km as one more forecast file. The rumble was compared with 25 FaINT passes and the secondary booms with a 1979 FAA study. On December 22's weather, New York to Los Angeles and Miami to Seattle at 45,000 ft had at most 0.006 psf of rumble by theory, which reads low there, and no secondary boom at the places checked.
- A plan Brewster saved, Los Angeles to New York at 40,000 ft, is filed in `data/plans/` and was replayed in NOAA's run from 12 hours later. The planned speeds stayed under the quiet limit at all 21 supersonic points, with 0.015 Mach to spare at the closest. `tools/replay.mjs` does this for any saved plan between two airports.
- The planner now covers the whole world on the `global` branch, with a world forecast, 3,206 airports, coastlines, full speed over open sea and three choices for flying over land. New York to London in Overture takes 4 h 12 min on December 22's forecast, 1 h 35 min less than an ordinary airliner. A Mach 2 aircraft was starting to slow down too late before the coast, which a new test now covers.
- Checked the speed slider for Concorde in a browser. The boom strip read 182 miles wide at Mach 2.04 because its edge followed a ray that skims the ground with almost no pressure. The strip now ends where the boom drops below 0.11 psf, as the land check already did, and reads 80 miles. The README figure from the old method (48 miles) is replaced with 40 miles from the saved US forecast.
- Copy link checked: a plan with a stop, a bent path and changed aircraft numbers comes back the same in a new tab. The button now has a second way to copy for browsers that refuse the first.
- The fixed 200 km from land was replaced, because Brewster found it too cautious and it was only a round number. The planner now follows each boom to the ground at every speed the aircraft passes through and keeps it 30 km from land. On the saved forecast New York to London in Overture takes 4 h 5 min, 8 minutes less than before. Methods, assumptions and sources are updated, and secondary booms are shown as information only.
