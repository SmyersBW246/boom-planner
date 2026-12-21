# Work log

## Next
1. Studies: `boom year`, `boom faint`, `boom forecast`; results in `results/`.
2. App: wasm crate, page in `site/`, single-file build, browser check on desktop and phone.
3. Review gates in REVIEWS.md, final independent review, fix findings.
4. Report to Brewster with the file. Nothing goes public.

## 2026-12-21
- Plan approved. Milestones 1 to 4 and issues 1 to 10 opened (repo is private).
- Physics core: 20 tests pass, including the five hand checks from HANDOFF.md, ray tracing against the cutoff formula, and wind symmetry.
- One hand check failed at first (headwind 19.98 instead of 20). The cause was the test's profile, whose wind ramp had a kink between two sample heights. The ramp now runs straight through the cruise height. The physics did not change.
- Forecast and balloon loaders: 9 tests pass, on real saved data and on deliberately damaged copies.
- First live route, Denver to New York, 45,000 ft: 123 min at the limit against 149 min at Mach 0.85. Return: 133 against 210.
