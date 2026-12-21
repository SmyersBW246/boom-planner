# Mach Cutoff Planner: project handoff

Written 2026-12-21. Status: **nothing is built.** The structure and phases below are proposals to confirm at kickoff.

## 0. Start prompt (paste into a new session)

> Read `boom-planner/HANDOFF.md` in full. We are building the Mach Cutoff Planner tonight, starting with Level 1 only. Before any code: (1) restate the requirements in 5 bullets, (2) ask me the open decisions in section 12 in one batch, each with your recommendation, (3) give me the Level 1 plan and wait for my yes. Then build the physics core first and make every hand check in section 6 pass before any website work. Follow the GitHub rules in section 9 from the first commit. Explain each equation in plain words before you code it, and quiz me on it before we move on. Never invent a number, source or validation result; mark anything unverified as unverified.

Suggested model: Opus at high effort for the physics, Sonnet at medium for the site and data plumbing.

## 1. The project in one paragraph

Given today's weather, a route and a cruise altitude, compute the fastest a supersonic jet can fly without its primary sonic boom reaching the ground. Then run a year of weather balloon data to answer: **how often does boomless supersonic flight work, on which routes, at what speed, and how much time does it save?** The output is a public website plus a short, reproducible technical report.

**Why now.** In July 2026 the FAA proposed replacing the overland supersonic ban with a limit of 0.11 psf of boom pressure at the surface [1]. The proposal discusses Mach cutoff operations directly. It says operators must find the best speed and altitude from conditions along the route, account for uncertainty in terrain and weather, and validate the application that computes the maximum allowable speed against tools such as PCBoom or flight tests. This project is a student-scale version of that application.

**Not in scope.** Flight guidance, regulatory compliance, aircraft-specific loudness, or any claim that a flight would be legal.

## 2. Success criteria

| Level | Deliverable | Done when |
|---|---|---|
| **1 (tonight)** | One location, all headings: maximum boomless Mach | Section 6 checks pass, live weather loads, polar chart renders, pushed to GitHub |
| **2** | Real routes: allowed Mach per segment, time saved vs. Mach 0.85 | At least 3 routes, both directions, terrain included |
| **3** | One year of balloon soundings | Percent of usable days with uncertainty, by season, route and direction |
| **4** | Validation and report | Compared with published NASA cases, limitations written, every figure reproducible with one command |

Finish a level before starting the next. Level 1 alone should be presentable.

## 3. Physics background

**The idea.** Sound is slower in cold air. A boom leaving a jet in cold cruise air bends upward as it descends into warmer air. If the jet is slow enough, the rays turn around above the ground. The turnaround line is the **caustic**, and only a weak, decaying **evanescent wave** exists below it.

**Speed of sound**, with $\gamma = 1.4$, $R_{air} = 287.05$ J/(kg K), $T$ in kelvin:

$$a(z) = \sqrt{\gamma R_{air} T(z)}$$

**Propagation speed along the heading** (NASA FaINT, Eqs. 2 to 4 [2]). Here $\psi$ is heading, $\phi$ is the direction the wind blows **from**, and $u_n$ is therefore **positive for a headwind**:

$$u_n(z) = u(z)\cos(\psi - \phi(z)), \qquad V_P(z) = a(z) - u_n(z)$$

**Aircraft ground speed**, where 0 means at aircraft altitude:

$$V_G = M a_0 - u_{n,0}$$

**Cutoff Mach.** Rays turn around where $V_P = V_G$, so the limit uses the largest $V_P$ anywhere between the aircraft and the ground:

$$M_T = \frac{\max_z V_P(z) + u_{n,0}}{a_0}$$

The maximum is usually at the ground but **not always**. A temperature inversion or low-level tailwind moves it up, so search the full profile.

**Safety buffer.** The evanescent wave needs vertical room to fade. Haglund's buffer, as given in [2], Eqs. 10 to 12:

$$\Delta Z_S = R^{1/3} L^{2/3}, \qquad R = \frac{-a}{\partial V_P/\partial z}, \qquad Z_S = Z(V_{P,max}) + \Delta Z_S$$

$L$ is the signal length, which depends on aircraft size. Keep the caustic at or above $Z_S$. These exponents were checked against the page image; swapping them gives an answer about ten times too large.

**How touchy it is.** The same paper's empirical fit says that, with a 6,000 ft cutoff altitude, shrinking the Mach margin from 0.015 to 0.010 raises ground noise from 71 to 86 dB (PLSEL). Hundredths of Mach matter, so report margin and uncertainty, never a bare number.

**What the simple model leaves out**
- **Crosswind and off-track rays.** The formula above checks only the ray straight ahead. *Hypothesis to derive and verify, not yet sourced:* requiring $|\vec V_G - \vec w(z)| \le a(z)$ at some height below the aircraft covers all directions, and would make a crosswind reduce the limit slightly.
- **Secondary booms.** The FAA proposal also limits booms that go up and refract or reflect back down. Primary cutoff does not address them.
- **Maneuvers.** Acceleration, climbs and turns can focus a boom. The model assumes steady, level flight.
- **Turbulence** near the ground, and changes in weather along the ray path.
- **Loudness.** Cutoff is a geometry result. It does not prove the surface pressure is below 0.11 psf.

## 4. What each discipline should insist on

**Aerospace engineer:** sweep cruise altitude (30,000 to 60,000 ft) as well as Mach; state the buffer and Mach margin separately; compute time saved from ground speed with wind; count the subsonic segments and the climb/acceleration penalty; do not claim fuel savings without a drag model.

**Meteorologist:** inversions, jet stream, fronts, tropopause height, time of day, season; distance and age of each sounding; observed balloon data vs. model forecast. US balloons mainly launch at 00 and 12 UTC, so the year study samples evening and morning, not midday.

**Data scientist:** define "usable day" before looking at results; report missing data; give confidence intervals that respect day-to-day correlation (block bootstrap by week); separate route-level from point-level results (a route is limited by its worst segment); test how conclusions change with buffer, margin and altitude; publish the null or disappointing results.

**Computer scientist:** one physics core shared by command line and website; SI units internally, converted only at the edges; typed errors for missing data; cached raw data; property tests; pinned dependencies; continuous integration; reproducible runs.

**Regulatory reader:** the rule is a proposal, not law. Cite the docket and date, and recheck status before publishing.

## 5. Data sources (tested 2026-12-21)

| Source | Use | Verified |
|---|---|---|
| Open-Meteo GFS API (`api.open-meteo.com/v1/gfs`) | Live profiles for the site | Works with no key from a browser (CORS open). Returned temperature, wind and geopotential height at 200 hPa |
| Open-Meteo Historical Forecast API | Backup for past dates | Returned 200 hPa temperature for 2025-07-01 |
| NOAA IGRA v2.2 [4] | Year of real balloon data | Download works, about 78 MB zipped for one station's full record |
| US Standard Atmosphere 1976 | Test cases | Formula only |
| Terrain elevation | Ground height on routes | **Not chosen.** Open-Meteo returned an elevation with each point, check whether that is enough |

**Open-Meteo limits:** non-commercial only, under 600 calls/min, 5,000/hour, 10,000/day, CC-BY 4.0 credit required. Request `wind_speed_unit=ms`.

**IGRA details**
- Use `data/data-y2d/<station>-data-beg2026.txt.zip` for 2026. Much smaller than the full record.
- Format file: `https://www.ncei.noaa.gov/pub/data/igra/data/igra2-data-format.txt`. Fixed-width columns, so do not split on spaces.
- Pressure is Pa, height is m above **sea level**, temperature is tenths of °C, wind direction is degrees from north, wind speed is **tenths of m/s**.
- -9999 is missing, -8888 was removed by quality control.
- Many levels have temperature without height or wind. Rebuild height from pressure and temperature (hypsometric equation); interpolate wind as components, never as an angle.

**Candidate New York to Los Angeles stations** (records reach 2026): Upton NY 72501, Pittsburgh 72520, Wilmington OH 72426, Lincoln IL 74560, Topeka 72456, Dodge City 72451, Grand Junction 72476, Flagstaff 72376, Las Vegas 72388, San Diego 72293. The Denver/Stapleton record (72469) stops in 2022, so do not use it for 2026.

## 6. Hand checks that must pass first

Standard atmosphere, aircraft in the isothermal layer (216.65 K, $a_0 = 295.07$ m/s), no buffer unless noted:

| Case | Expected $M_T$ |
|---|---|
| No wind, sea-level ground (288.15 K, $a = 340.29$ m/s) | **1.153** |
| 20 m/s headwind at cruise, calm at ground | **1.221** |
| 20 m/s tailwind at cruise, calm at ground | **1.085** |
| No wind, ground at 1,611 m (about Denver) | **1.132** |
| No wind, sea level, 682 m buffer | **1.144** |

The 682 m buffer is illustrative: $L = 60$ m with $R \approx 88$ km. **$L = 60$ m is a placeholder, not a sourced value.** Note that high terrain *lowers* the limit.

**Property tests:** a uniform wind at all heights leaves $M_T$ unchanged; reversing heading and wind together changes nothing; an added warm inversion never lowers $M_T$; a larger buffer never raises it; finer vertical spacing converges.

## 7. Background reading

- [1] FAA, *Enabling Supersonic Overland Flight*, proposed rule, 2 Jul 2026, docket FAA-2026-6935, comments closed 17 Aug 2026. <https://www.federalregister.gov/documents/2026/07/02/2026-13440/enabling-supersonic-overland-flight>
- [2] Cliatt, Hill and Haering, *Mach Cutoff Analysis and Results from NASA's FaINT*. **Read this first.** <https://ntrs.nasa.gov/citations/20160007348>
- [3] ASCENT Project 42, *Acoustical Model of Mach Cut-off* (Penn State and partners). <https://ascent.aero/documents/2018/06/ascent-042-2017-annual-report.pdf/>
- [4] NOAA Integrated Global Radiosonde Archive. <https://www.ncei.noaa.gov/products/weather-balloon/integrated-global-radiosonde-archive>
- [5] Boom Supersonic, Boomless Cruise (company claims). <https://boomsupersonic.com/boomless-cruise>
- [6] Open-Meteo GFS documentation. <https://open-meteo.com/en/docs/gfs-api>

**Still to research**
- Prior work on Mach cutoff route statistics. ASCENT 42 already studied atmospheric sensitivity, so **do not claim novelty until this is checked.**
- A sourced signal length $L$ for an airliner-size aircraft.
- Whether PCBoom is available to a student, or whether published cases must stand in.
- Status of the FAA final rule and the Supersonic Aviation Modernization Act. Search results said the House passed it 14 Dec 2026; not confirmed at a primary source.

## 8. Proposed structure

```text
boom-planner/
  HANDOFF.md            this file
  README.md             what it is, screenshot, how to run, limits
  LOG.md                dated build log
  DECISIONS.md          each choice, reason, alternatives
  ASSUMPTIONS.md        every assumption, source, effect on the answer
  SOURCES.md            references and data licences
  crates/
    core/               physics only: atmosphere, wind, cutoff, buffer
    data/               IGRA and Open-Meteo parsing, quality control
    cli/                point, route and year commands
    web/                WebAssembly wrapper around core
  site/                 static page: map, heading dial, side view, results
  data/raw/             downloads (gitignored)
  data/sample/          small test files (committed)
  results/              year-study tables and figures
  report/               technical report
  .github/workflows/    tests, then site publishing
```

Proposed tools: Rust core compiled to WebAssembly so the site and the year study share the same physics, static site on GitHub Pages, no server, no API keys. Rust 1.100 is installed; the WebAssembly target and `wasm-bindgen`/`wasm-pack` were **not** found. Fallback if that stalls tonight: get the command line working and draw the chart from its JSON output.

## 9. GitHub: everything gets logged

- Repo: `SmyersBW246/boom-planner`, **private** until Brewster approves making it public.
- One issue per action item, one milestone per level. Commits reference their issue.
- Small commits, pushed at every passing checkpoint. Nothing stays local at the end of a session except gitignored files.
- Update `LOG.md` every session: what changed, what was tested, results, what failed, what is next.
- Record choices in `DECISIONS.md` and modeling assumptions in `ASSUMPTIONS.md` in the same commit as the code they affect.
- File bugs and wrong turns as issues too. The record should show real work, including mistakes.
- Tests run on every push. Tag each finished level (`v0.1-level1`, and so on).
- State AI assistance plainly in the README.
- **Never commit** raw data, keys, or personal and job-outreach notes. Those go in `private/`, which is gitignored, because the full history becomes visible if the repo goes public.

## 10. Action items

**Brewster**
- [ ] Answer section 12
- [ ] Read the first pages of [2], up to Eq. 6
- [ ] Work the first three hand checks in section 6 by calculator
- [ ] Explain section 3 aloud without notes (questions in section 11)
- [ ] Approve anything public: repo visibility, live site, any message to a company or professor

**Claude, Level 1, in order**
- [ ] Confirm requirements and plan
- [ ] Create issues, milestones and log files
- [ ] Physics core, then section 6 checks and property tests
- [ ] Live profile loader with missing-data and below-ground handling
- [ ] Command: location + altitude in, $M_T$ for every heading out
- [ ] Page: heading dial, propagation-speed profile, assumptions, "not for flight use" note
- [ ] Check in a browser at desktop and phone size, push, tag

**Later levels:** route sampling and terrain; IGRA parser; year study; comparison with FaINT flights; report; outreach.

## 11. Brewster should be able to explain

1. Why does colder air at altitude make cutoff possible?
2. Why does a headwind at cruise raise the allowed Mach number?
3. Why search the whole profile instead of using ground temperature?
4. What still reaches the ground below the caustic?
5. Why is Denver harder than New York on a standard day?
6. Why does "boomless" here not prove the 0.11 psf limit is met?
7. What would make the model wrong on a real day?

## 12. Open decisions

| Decision | Recommendation |
|---|---|
| Name | "Mach Cutoff Planner"; avoid using Boom's name or branding |
| First location | New York (JFK), then Denver to show the terrain effect |
| Cruise altitude | Selectable; default 45,000 ft, a round starting value |
| Headline number | Buffered limit, with the no-buffer theoretical limit beside it |
| Definition of a usable day | Set before Level 3, for example buffered limit of at least Mach 1.10 on every segment |
| Public or private | Private now, public once Level 1 passes and is reviewed |

## 13. Risks

| Risk | Response |
|---|---|
| Wind sign error, which gives believable wrong answers | Headwind and tailwind checks run in CI |
| Forecast levels below ground over mountains | Drop levels under terrain height |
| Coarse levels miss a shallow inversion | Compare forecast with a nearby balloon profile |
| Pretty site, unproven physics | No site work until section 6 passes |
| Overclaiming to experts | Limits stated beside results, sources linked |
| Scope creep tonight | Level 1 only |
