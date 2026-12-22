# Work log

## Next
Finish the forecast-error study (old forecasts are downloading into `data/raw/years/forecast`), put its ranges on the page, get an independent review. When NASA's PCBoom arrives, run the F-18 case and a few routes against it. Nothing goes public until Brewster says so.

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
