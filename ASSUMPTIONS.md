# Assumptions

Things the results depend on that are not measured here.

1. **Signal length 91.4 m (300 ft).** Sets the safety buffer. It is the longest length charted in NASA CR-2417. The same report measured 47.85 m near caustics for an F-104. No measured value for an airliner turned up, so it is adjustable.
2. **Layered air.** Weather changes only with height around each point. No turbulence and no sideways change in wind inside a point's area.
3. **Rays.** Sound follows geometric rays. The buffer stands in for what rays miss near the turning height.
4. **Steady level flight.** Every quiet limit shown is for level flight. The command line leaves out climb, turns and speeding up. The national planner estimates climb and descent (items 19 to 21) and leaves out turns. Descending lowers the limit and climbing raises it (NASA TN D-235, equation 2). At a level limit of Mach 1.15, 3 degrees down makes it 1.12 and 3 degrees up makes it 1.19. Speeding up or turning above the limit can focus the boom and make it louder. The safety margin was derived for level flight.
5. **Altitude means pressure altitude**, which is what pilots fly.
6. **Dry air.** Humidity raises the sound speed by up to about half a percent in hot, wet air near the ground. Leaving it out lowers the limit, so it errs on the safe side.
7. **Ground is the highest of nine terrain samples** within half a route leg. A sharper peak between samples could be missed. The buffer is hundreds of metres deep.
8. **Flights on the command line are cruise only.** The clock starts and stops at cruise speed. Aircraft drag, fuel and engine limits are ignored, and drag is worst just above Mach 1.
9. **Forecast hour is the nearest whole hour** to the time of passage.
10. **The aircraft behind every pressure is Concorde**, 61.7 m long at a weight of 1.4 MN (143 t). Its shape comes from a chart in NASA TP-1122. A jet shaped for a quiet boom would press less. The quiet limit does not depend on this.
11. **The ground doubles the pressure.** Flight tests measured 1.8 to 2.0 times, so this errs high.
12. **No pressure is given for a boom that meets the ground at less than 2 degrees.** The theory runs off to infinity there, and NASA TP-1122 stops at the same angle.
13. **Turbulence is left out of the pressure too.** On a real day it makes some booms sharper and louder than the figure shown and others softer.
14. **Balloon station heights** missing from some older files are filled in from the station's other flights.
15. **Old forecasts are kept with 13 of the 21 height levels.** Dropping the same levels from full forecasts moves the limit by 0.004 Mach rms at 35,000 and 45,000 ft and 0.005 at 55,000 ft.
16. **Forecast allowance.** The site and the command line take 0.0207 Mach plus 0.00019 for each hour ahead off the limit. 95% of forecast limits were no further above the balloon's limit than that. The command line adds 10 hours to the time ahead, because it is not told when the weather run started, and a run is up to about 10 hours old when it can be downloaded. The national planner knows the start time and counts from there. The allowance covers the forecast only. The signal length and the 0.006 Mach gap to NASA's limits are separate. The national planner flies at the limit with the allowance taken off.
17. **National planner weather** is read between points 0.5 degrees apart, which smooths narrow jet stream edges. The colours on the map are for one heading at a time.
18. **National planner terrain** is the highest ground in each 0.1 degree square.
19. **Climb, speeding up and descent are estimates.** One climb rate near the ground shrinks in a straight line to 500 ft/min at the highest altitude. That spare power lifts the aircraft or speeds it up. Weight, engine settings and the extra drag near Mach 1 are left out.
20. **Airspeeds** are 250 knots below 10,000 ft and 300 knots above it, until the subsonic cruise Mach number is reached.
21. **Descent** drops 1,000 ft for every 3 nautical miles, and slowing down takes about one second per knot.
22. **The ordinary airliner** cruises at Mach 0.85 and 37,000 ft, takes off at 155 knots, lands at 140 and climbs at 3,000 ft/min near the ground. These are round numbers.
23. **Aircraft figures** marked as assumed in `web/data/aircraft.json` are my estimates. That is every takeoff, landing and climb figure except Concorde's.
24. **Whole-route chance.** The national planner treats a route as a point every 20 km. Misses are drawn from the balloon checks in the first hours of a forecast for the local part, and the link between two places fades as exp(-distance / 125 km). The spacing matters most. A day ahead with only the allowance off, the chance of no boom is 87% with points 80 km apart, 76% at 20 km and 69% at 5 km. The 20 km comes from how far the sound skims within a few hundred metres of its turning height.
25. **Speed margin.** The national planner takes another 0.015 Mach off by default. That raises the average whole-route chance a day ahead from 76% to 95%.
26. **Fuel** uses one lift-to-drag ratio below Mach 0.95 and one above 1.05, a straight line between, and a best height that rises as weight falls. Air is the standard atmosphere. Taxi is 20 minutes at idle, and the reserve is a 200 nautical mile diversion plus 45 minutes. The 200 miles is my choice.
27. **Fuel figures I assumed:** a 10 tonne Concorde load, its dry thrust at Mach 2 worked back from a cruise point, the NASA study jet's lift-to-drag ratio below Mach 1 and best heights, and everything for Overture except takeoff weight, takeoff thrust and range. Overture's were chosen to reach its target range.
28. **The faster path** is searched on points 100 km apart along each leg and 25 km apart to the side, up to 600 km or a fifth of the leg. It has at most eight turning points on each leg, turns of 30 degrees or less, and a minute added in the search for each change through Mach 1. It stays at or below the planned limit, taking the lowest one on any course through a turn. Turning is assumed not to focus a boom that never reaches the ground.
29. **Rumble** is a straight-line theory. An N-shaped wave from TP-1122 is passed through the layers below the turn and the ground doubles it. Against 19 FaINT passes it reads high within half a buffer of the turn and low beyond one buffer, so the page shows the measured range beside it.
30. **Secondary boom strength** follows wave action along ray tubes with the same ageing as the direct boom, averaged over a 10 km strip. Sound heading up uses the shape factor for zero lift. The change of shape at a focus, absorption, hills and turbulence are left out. In the 1979 weather it gives more than the study measured, so it is a rough estimate that tends to read high.
31. **Air up to 65 km** comes from 13 GFS levels between 50 and 0.1 hPa on a 2 degree grid every 6 hours. Places past the edge of the grid use the air at the edge. Sound returning from above 65 km is left out, because Rogers and Maglieri put it near 0.1 Pa.
32. **The Earth's curve** is included for secondary booms, where the paths are hundreds of kilometres long. The quiet limit uses a flat Earth, which makes it about 0.002 Mach low at 12 km, on the safe side.
33. **Rumble and secondary booms do not change the planned limit.** They are checked at 12 places at most on each flight, so one between those places can be missed.
