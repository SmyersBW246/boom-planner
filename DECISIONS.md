# Decisions

| Date | Decision | Why |
|---|---|---|
| 2026-12-21 | Rust core, one shared question-and-answer layer used by both the command line and the page | Numbers cannot drift apart |
| 2026-12-21 | Plain WebAssembly interface with one text-in, text-out function, no wasm-bindgen | Fewer tools, works inside a single file |
| 2026-12-21 | Buffer uses the V_P-peak form of NASA CR-2417: dV x dZ^2 = a L^2 | Same formula with the average slope written out, so no iteration; still works with inversions |
| 2026-12-21 | Headline is the buffered limit, theory shown beside it | The theoretical limit has no margin; 0.005 Mach can matter |
| 2026-12-21 | The quiet limit is never above the off-track limit (changed after the independent review; it was only a warning before) | The headline could be up to 0.007 Mach too fast for sound heading off to one side. The off-track limit is my own derivation, so it is only ever used to lower the answer |
| 2026-12-21 | Open-Meteo GFS, one weather point about every 105 km | Free, no key, allows browser use; well under the daily limit |
| 2026-12-21 | Drop forecast levels at or below the ground, add the surface reading | Over Denver the service reports levels that are underground |
| 2026-12-21 | Fly Mach 0.95 where the limit is not supersonic | Matches the DLR study's comparison speed |
| 2026-12-21 | Nothing public until Brewster says so | His instruction |
| 2026-12-21 | Boom pressure is worked out for Concorde only | It is the only supersonic airliner with a published shape factor and measurements to check against |
| 2026-12-21 | Show no pressure within 2 degrees of grazing | The theory gives infinity at the cutoff, and nobody has measured that peak |
| 2026-12-21 | Ranges on the long-run shares come from leaving out one year at a time | Weather in neighbouring weeks is related, so counting every launch as independent would make the range too narrow |
| 2026-12-21 | In the national planner every calculation runs in the reader's browser, and the host only serves files | No server to pay for or keep running, and a route typed in never leaves the reader's computer |
| 2026-12-21 | National planner takes GFS from NOAA directly | Open-Meteo's free service is for non-commercial use, and companies may use this site |
| 2026-12-21 | Forecast kept every 0.5 degrees out of GFS's 0.25 | 0.45 MB per hour. On 3,394 checks the limit was within 0.009 Mach of the full grid 95% of the time, 0.038 at worst |
| 2026-12-21 | Ground is the highest point in each 0.1 degree square of GMTED2010 | Errs towards higher ground, which lowers the limit |
| 2026-12-21 | Publishing needs a person to start it and a switch set to yes | Nothing goes public until Brewster says so |
| 2026-12-21 | The physics can give a limit for a climbing or descending path, tested by tracing sound all round the shock cone | The flight scenario needs it, and the page was wrong to say climbing below the limit can put a boom on the ground |
| 2026-12-21 | The safety margin applies in every direction the sound spreads, not only straight ahead | Without it some limits were up to 0.023 Mach too high |
| 2026-12-21 | One forecast allowance for all heights and places, growing in a straight line with the hours ahead | The 95% mark was 0.027 to 0.028 Mach at 35,000, 45,000 and 55,000 ft. Set without one station and tried on it, the allowance covered 93% or more every time |
| 2026-12-21 | A planned flight climbs below the speed of sound and speeds up level at cruise altitude | The quiet limit is for level flight, so this keeps every supersonic part inside what was checked. Concorde sped up while climbing |
| 2026-12-21 | Speed up only when the quiet limit stays above Mach 1 for at least 200 km ahead, counting the distance spent speeding up and slowing down | Speeding up and slowing down for less gains almost nothing |
| 2026-12-21 | Time saved is takeoff to landing against an airliner at Mach 0.85 and 37,000 ft | A cruise-only comparison at the same altitude left out the climb and flattered both |
| 2026-12-21 | Aircraft with published figures only, and every assumed number is marked | A reader can check or change each one |
| 2026-12-21 | No boom pressure for climbing, speeding up or descending | The pressure method covers steady flight, and focusing is not worked out |
| 2026-12-22 | Planned speeds in the national planner use the limit with the forecast allowance taken off | At the quiet limit itself a boom would still land 5 to 14% of the time |
| 2026-12-22 | Keep the present allowance all year | On 861 forecast files from 2022 to 2026 it held for 95% of limits in January to March at 12 hours or more ahead, the same as the other seasons |
| 2026-12-22 | Take another 0.015 Mach off by default to protect the whole route, with a setting to turn it off | It raises the average chance of no boom anywhere from 76% to 95% a day ahead |
| 2026-12-22 | Count a route as a point every 20 km when working out that chance | The first version used 80 km, and the independent review showed that made the chance look too good |
| 2026-12-22 | One site. The older single-route page is gone, and its three studies are now "Studies and checks" in the national planner | Two pages with different weather and rules could give two answers for one flight. The command line still runs the single-route method |
| 2026-12-22 | Fuel and engine checks for three aircraft, and none for the X-59, the Mach 1.6 study airliner or your own figures | Those have no published weights, drag or engine figures to build on |
| 2026-12-22 | A speed the engines cannot hold is crossed out in the comparison, and its fuel is not shown | A fuel figure for a flight that cannot be flown would mislead |
| 2026-12-22 | The planner opens at 40,000 ft, down from 45,000 | Concorde often cannot hold quiet speeds higher up on long routes |
| 2026-12-22 | The faster path is searched only when asked, and the shortest path stays the default | The search takes about 8 seconds in the browser, and on 738 old forecast flights it saved a minute or more on 18%, 1.5 minutes typically |
| 2026-12-22 | At a turn the plan keeps to the lowest limit on any course between the old one and the new one | The review found a stop with a sharp turn where the plan was over the limit on the way in |
| 2026-12-22 | The chance of no boom is not lowered for bent paths, and the page warns when the faster margin is on | With the safer margin no boom landed on 118 bent flights. With the faster one 3 of 106 had a boom, too few to set a new figure |
| 2026-12-22 | Every path is scored by the same flight calculation the page shows, and gains under a minute are not offered | A rough search score could promise time the real flight does not save |
| 2026-12-22 | The altitude comparison and the ordinary airliner always use the shortest path | They stay the same whether or not the path is bent |
| 2026-12-22 | The page gives the rumble range measured under fighters first and linear theory second | The theory is too low with one buffer of room or more, and hiding either one would mislead |
| 2026-12-22 | Secondary booms are traced as rays through weather that changes in all three directions | In air that is the same everywhere a flight below its cutoff cannot send one back, so a layered model would always answer none |
| 2026-12-22 | Rumble and secondary booms are shown for information and do not lower the planned limit | Both are rough, and NASA's PCBoom may give a better check in January |
| 2026-12-22 | The upper air is one extra file of about 110 KB for a day | The winds that return the sound are smooth, so a 2 degree grid every 6 hours is enough |
| 2026-12-22 | The planner covers the whole world with one world forecast, and the US-only grid is gone | Brewster asked for the globe, because most supersonic flight is over the ocean. One grid keeps one set of rules everywhere |
| 2026-12-22 | Over open sea, 200 km or more from land, the plan flies at full speed and lets the boom land on water | That is how Concorde flew. My reading of the request, told to Brewster and not yet confirmed |
| 2026-12-22 | Over land the default stays the quiet limit. "Stay below Mach 1" and "Full speed where nobody lives" are choices, and the last starts switched off | The US and Canada ban supersonic civil flight over land, so the page says so beside the choice |
| 2026-12-22 | The forecast allowance grew by 0.0012 Mach | It covers the coarser world grid |
| 2026-12-22 | The planner looks ahead by the distance it needs to slow down | It looked 200 km ahead, and Concorde needs about 290 km, so it was still at Mach 1.106 where open sea ended |
| 2026-12-22 | Full speed starts where the flight's own booms land 30 km or more from the coast. This replaces the fixed 200 km | Brewster said 200 km was too cautious and asked for a modest margin. 200 km was my own round number. Concorde typically kept about 55 km (30 nautical miles) between the aircraft and shore |
| 2026-12-22 | "Full speed where nobody lives" stays switched off at the start | Brewster agreed |
| 2026-12-22 | Secondary booms are information and do not set the distance | They can land hundreds of kilometres away. The FAA proposal counts them above 0.11 psf, and the page says so |
