# Open issues

Things not settled, most important first.

1. **No comparison with booms people heard or did not hear.** The NASA check compares against thresholds NASA calculated from weather. The microphone data has not been used.
2. **The signal length (91.4 m) is not measured for an airliner.** It sets the safety buffer.
3. **The off-track limit is my own derivation**, and so is its extension to climbing and descending. Straight ahead in still air the climb result is the same as equation 2 of NASA TN D-235. It is tested against ray tracing in this repository, but no published version was found. It can only lower the quiet limit, never raise it.
4. **Loudness of the faint rumble below the turning height is not predicted**, so a quiet flight cannot be shown to meet the FAA's proposed 0.11 psf. Pressure is only worked out for booms that land.
5. **PCBoom has not been run.** The FAA proposal says an operator's tool would have to be checked against a validated one such as PCBoom, or by flight tests, and this has had neither. One published PCBoom result agrees (F-18, Mach 1.255, 36,750 ft, shape across the track only). NASA has the request for the program and expects to decide around January 4, 2027.
6. **The whole-route chance is an estimate.** It comes from simulated misses and has not been checked on a flight. It depends on how closely the route is sampled (assumption 24). NOAA's forecasts start from the same balloons they are checked against, so misses between stations may be larger than the ones used. Balloon errors count as forecast misses, which pushes the other way. It was worked out for a 300 ft pressure wave at 35,000, 45,000 and 55,000 ft and up to 48 hours ahead, and the page carries it on past that. The allowance also varies between forecasts. The worst of the 32 it was set on had 89% of its limits inside.
7. **Balloons go up twice a day**, so afternoons are thin in the 2016 to 2026 study. The corridor figure also needs all five stations at once, and 2022, 2025 and 2026 are incomplete. For much of 2025 and 2026 the western stations launched at 18 UTC, which the study does not use.
8. **Focused booms are not worked out.** Speeding up or turning above the limit can focus a boom and make it louder. The national planner now estimates climb, speeding up and descent, and keeps each one at or below the limit, but it gives no pressure for them.
9. **Pressure reads high for Concorde.** At Mach 1.97 and an assumed 130 t it gives 103 Pa, against 92 Pa from NASA's simplified method and about 78 Pa measured. Off to the side it is 10% below NASA's B-58 example, where the example's distances come from hand-drawn charts.
10. **Not read:** the IGRA product page and the Plotkin paper.
11. **The national planner has never run on a real host.** The hosting files are written and only tested on this computer. The free plan's limits should be checked again before launch.
12. **The national planner covers the lower 48 states only.** Routes near the edge can leave the forecast grid, and the page says so.
13. **The climb has not been compared with a real flight.** A hand sum with the same method gives Concorde about 18 minutes from Mach 0.95 to 1.7 at 45,000 ft. NASA's paper says its afterburners ran until Mach 1.7 or 15 minutes, while it was also climbing. That is the only check so far.
14. **The planner does not check drag or fuel.** Many quiet limits fall just above Mach 1, where drag is high, so an aircraft may burn more than its published range allows.
