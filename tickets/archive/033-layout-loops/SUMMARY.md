# 033 - Summary

- Result: `lohuwika layout loops <board>` gives area, length and estimated inductance of current loops,
  through the pad centres and along the copper; `--suggest --nets` lists the pads, `--sim` takes the slope
  of the current from a CSV. Docs: [layout.md](../../../docs/api/layout.md#tool-loops-current-loops-lohuwika033).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/033-layout-loops/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | zones are straight ways in `copper.rs` only for `loops` (`Graph::with_zones`) | results of `kelvin` stay |
| 2026-12-22 | a pad belongs to a zone also when only its thermal spokes reach the pad | its centre lies outside of the fill |
| 2026-12-22 | `default_width_mm` is a key of `[[loop]]`, also used where the way has no track | R3 names it without a place |
| 2026-12-22 | `max_area_mm2` applies to the routed area, without it to the placement | the check works before routing too |
| 2026-12-22 | `L_nH` is rounded to 2 decimals, null when the loop is smaller than its track | the formula does not apply there |
| 2026-12-22 | slope only between rows at least 1 ps apart | rounding noise else decides |
| 2026-12-22 | new code E0712 for a result file that cannot be read | the ticket names no code |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test loops` (C1 to C3, C5 to C14) | 13 passed; 0 failed |
| C4: formula with the full width | `c1_c3_c5_square_with_four_tracks` fails, as wanted |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs` | passed, part of the full run |
| clippy, whole workspace | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2327 passed 0 failed 16 ignored (batch of 018 033 041 072 078) |

## Test changes

TC-033-1, TC-033-2, TC-033-3: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Not verified, open points

- The test boards are written by a script and were not opened in KiCad. No board of a user was checked.
- The inductance ignores planes below the loop. It is for trends only.
- 034 can start.
