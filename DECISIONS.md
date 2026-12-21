# Decisions

| Date | Decision | Why |
|---|---|---|
| 2026-12-21 | Rust core, one shared question-and-answer layer used by both the command line and the page | Numbers cannot drift apart |
| 2026-12-21 | Plain WebAssembly interface with one text-in, text-out function, no wasm-bindgen | Fewer tools, works inside a single file |
| 2026-12-21 | Buffer uses the V_P-peak form of NASA CR-2417: dV x dZ^2 = a L^2 | Same formula with the average slope written out, so no iteration; still works with inversions |
| 2026-12-21 | Headline is the buffered limit, theory shown beside it | The theoretical limit has no margin; 0.005 Mach can matter |
| 2026-12-21 | Off-track check is shown as a warning, not the headline | My own derivation, tested but not published anywhere I found |
| 2026-12-21 | Open-Meteo GFS, one weather point about every 105 km | Free, no key, allows browser use; well under the daily limit |
| 2026-12-21 | Drop forecast levels at or below the ground, add the surface reading | Over Denver the service reports levels that are underground |
| 2026-12-21 | Fly Mach 0.95 where the limit is not supersonic | Matches the DLR study's comparison speed |
| 2026-12-21 | Nothing public until Brewster says so | His instruction |
