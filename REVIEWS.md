# Reviews

Each stage was checked before the next began. "Self" means the author of the stage did the check. The independent review is at the end.

| Stage | Checked by | What was checked | Found and fixed |
|---|---|---|---|
| Physics core | Self | Five hand checks from HANDOFF.md, ray tracing against the formula, wind symmetry | Test wind profile had a kink between samples; test fixed, physics unchanged |
| Loaders | Self | Real saved data and deliberately damaged copies | Forecast levels under the ground at Denver are dropped |
| Sources | Self | Each source marked opened or not read in SOURCES.md | "First" claims dropped, since DLR published a year study |
| Studies | Self | Counts, worst cases, NASA table read from the page images | Caption now says NASA's thresholds came from weather |
| Page | Self | Finished file's answers against the command line, 7 bad questions, desktop, tablet and phone, lost connection, keyboard | Height axis used the wrong feet constant; altitude label mixed two kinds of altitude; labels overlapped on phones |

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

## The safety margin to the side, December 21, 2026

The website work noticed that the quiet limit kept its margin only for sound heading straight ahead. Sound spreading to the side was only held to the bare edge. The margin now applies in every direction. A new test traces the sound at each angle on 300 random days, and the old code fails it.

On the saved Denver to New York forecast, in twelve directions, the limit drops by 0.003 Mach in the middle case, 0.012 at the 95% mark and 0.023 at most. The balloon study was run again. Eastbound days at Mach 1.10 or faster went from 12.5% to 11.8%, and westbound from 98.1% to 97.9%. The NASA comparison does not use the margin, so it did not change.
