# Build plan (approved by Brewster 2026-12-21)

Written and approved 2026-12-21.

## Requirements

1. Given a weather profile, a location and an altitude, compute the fastest Mach number for every heading at which the primary boom should not reach the ground.
2. Level 1 covers one location only. Routes, a year of balloon data and validation are Levels 2 to 4.
3. The physics is tested first. Every section 6 hand check and property test passes before any website work.
4. Live weather, a command, and a page with a heading dial, the wind-and-sound-speed profile, the assumptions, and "not for flight use". No server and no keys.
5. Nothing is invented. Numbers, sources and validation results are traceable, and unverified items say so. Brewster gets each equation explained and is quizzed before it is coded.

## Decisions

| # | Question | Recommendation |
|---|---|---|
| 1 | Name | Mach Cutoff Planner, no Boom branding |
| 2 | First location | JFK, then Denver, whose high ground tests the terrain handling |
| 3 | Altitude | Selectable, default 45,000 ft |
| 4 | Headline number | Buffered limit, with the theoretical limit beside it |
| 5 | Usable day | Define before Level 3; working idea is a buffered limit of at least Mach 1.10 on every segment |
| 6 | Public or private | Private until Level 1 passes and Brewster approves |
| 7 | Signal length L in the buffer | Adjustable input. Keep the 60 m placeholder, labelled unverified, unless S1 finds a source |
| 8 | Crosswind change with height | Show as a labelled check, not the headline, until S1 finds a source |
| 9 | Novelty wording | Drop any claim to be first on routes, time saved or yearly statistics (see below) |

## Permissions the plan needs

- Commit and push to `main` of the private boom-planner repository, and create its issues, milestones and the Level 1 tag.
- Install the Rust WebAssembly target and wasm-bindgen.
- Use one fresh Sonnet reviewer at the end of each stage.

## Stages

One stage at a time. Each has the gate described in the next section.

| Stage | Work | Passes when |
|---|---|---|
| S0 Setup | Issues, Level 1 milestone, LOG, DECISIONS, ASSUMPTIONS, SOURCES, REVIEWS, OPEN_ISSUES, automatic tests | Every Level 1 action has an issue; the test workflow runs |
| S1 Research | Open every source; add DLR, Plotkin and Haglund; look for a source for L and for the crosswind term | Each citation was opened and supports its claim, or is marked unverified |
| S2 Design basis | Each equation in plain words, sign conventions, units, test cases. Quiz Brewster | Hand checks agree by a second method; Brewster has answered the quiz |
| S3 Physics core | Rust core, 5 hand checks, 5 property tests | All tests pass. No website work before this |
| S4 Weather loader | Open-Meteo profile; drop levels below ground; handle missing levels; interpolate wind as components | JFK and Denver load; saved bad-data cases are handled |
| S5 Command | Location and altitude in, limit per heading out | Output matches the core and a hand calculation for one heading |
| S6 Page | Dial, profile, assumptions, warning. WebAssembly, with a chart from saved JSON as the fallback | Page numbers equal command numbers |
| S7 Finish | Desktop and phone check, full review, push, tag `v0.1-level1` | Every "done" item in the handoff is shown working |

## Review gate after every stage

1. I check the work myself: code, decisions, research, citations, numbers and units.
2. A fresh reviewer sees only the outputs and the pass criteria, not my reasoning, and returns PASS, FIX or REDO.
3. The verdict and fixes go in REVIEWS.md. After two rework rounds, what remains goes in OPEN_ISSUES.md and to Brewster.
4. Later stages re-run all earlier tests. S7 also re-checks every citation and traces every displayed number to its source.

Levels 2 to 4 each get their own plan and approval, with the same gate.

## Review of this planning step

Reviewed by me only. The independent reviewer starts once the plan is approved.

- **Hand checks:** all 5 recomputed and agree to the digits given. The buffer comes out at 683 m against the handoff's 682 m, which does not change Mach 1.144.
- **NASA FaINT paper:** opened. Equation structure and the 71 to 86 dB example match. The paper also says a margin error of 0.005 Mach can change the noise by about 15 dB either way, so results need uncertainty shown. The text extraction lost symbols, so S1 must check the equations against the page images.
- **FAA proposal (FAA-2026-6935):** confirmed in the Federal Register. Comments closed 17 August 2026.
- **Legislation:** the handoff is out of date. News reports say S.1759 passed the Senate on 10 December and the House on 14 December 2026. I found no report of a signature. Primary source not checked.
- **Prior work:** Liebhardt, Linke and Knaack (DLR) simulated 8 city pairs in both directions over 365 days of 2015 with 3-D weather and terrain. Mean cutoff was Mach 1.111 and 1.115 for two aircraft, with a mean saving of 38 minutes over the same aircraft at Mach 0.95. They also sampled 1,000 random land locations per day. Possible remaining angles are observed balloon data, uncertainty, and an open reproducible tool; none is confirmed as new.
- **Weather trap:** Open-Meteo returned Denver levels at -49 m and 1,322 m, below the 1,633 m ground. Used as they are, these would corrupt the answer.
- **Balloon data:** station 72469 (Denver) ends in 2022, so Level 3 needs another station or year there. Edwards AFB (72381) runs to 2026 and may help Level 4.
- **Crosswind:** my own derivation suggests the handoff's equation can read high by about 0.002 Mach for a 20 m/s crosswind difference and 0.008 for 40 m/s. Unsourced and not independently checked.
- **Not checked:** the Boom page, the ASCENT annual report and the IGRA product page load, but I have not read them for content. Haglund and Plotkin have not been opened.

## Brewster's part

- Read the NASA paper up to Eq. 6 and do the first three hand checks by calculator.
- Answer the S2 quiz. S3 does not start until then.
- Approve anything that goes public.
