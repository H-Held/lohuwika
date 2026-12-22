# 033 - Progress

Updated: 2026-12-22 21:00 UTC

## State

Tool `loops` done: `crates/lohuwika-layout/src/loops.rs`, zones in `copper.rs` (`Graph::with_zones`).
Boards by `make_loops.py`. Docs in `docs/api/layout.md`.

## Next step

Merge after 018. The branch contains 085 (graph of the copper).

## Decisions and assumptions

- 2026-12-22: `default_width_mm` is a key of `[[loop]]`; it also counts where the way has no track.
- 2026-12-22: `L_nH` is rounded to 2 decimals and written with 4 like every number of the JSON.
- 2026-12-22: the limit `max_area_mm2` applies to the routed area, without it to the placement.
- 2026-12-22: `L_nH` is null when the loop is smaller than its track: the formula does not apply.
- 2026-12-22: the slope counts between rows at least 1 ps apart, rounding noise else decides.
- 2026-12-22: new code E0712 for a result file that cannot be read.
- 2026-12-22: a pad with thermal spokes belongs to the zone although its centre is outside of the fill.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test loops` | 13 passed; 0 failed |
| C4: the formula with the full width | `c1_c3_c5_square_with_four_tracks` fails, as wanted |
| fast tests of layout, route, cli | 1049 passed; 4 browser tests failed (no Chromium here) |

## Test changes

- TC-033-1, TC-033-2, TC-033-3: message texts name the new tool.

## Open problems

- The boards were written by a script and not opened in KiCad.
