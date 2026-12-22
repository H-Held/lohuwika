# 085 - Progress

Updated: 2026-12-22 18:35 UTC

## State

Tool, config, docs and tests are complete.

## Next step

Full test run after the merge of `dev`, then merge.

## Decisions and assumptions

- 2026-12-22: `results` is a list, as R9 says. The text report prints it under `results:`.
- 2026-12-22: shared copper (R7): a branch of the way to a pad outside of `sense` and `meas`, or a zone over
  the way. The ticket does not define it.
- 2026-12-22: `sense` missing: `meas` or the net tie on the shunt pad gives the sense net. `offset_pct` in JSON
  has no sign; the message of `kelvin_asymmetric` shows the side.
- 2026-12-22: 4 pads without `sense` and `meas`: the two smaller pads are the taps; four equal pads: `kelvin_no_tap`.
- 2026-12-22: no way of tracks to `meas`: warning, no finding, because the board may not be routed yet.
- 2026-12-22: `--suggest` leaves out references with C, L, D, F: `0.1` is also a value in uF or uH.
- 2026-12-22: copper graph in its own module `copper.rs`; 033 needs the same.
- 2026-12-22: the pair starts at the tap, not at the second pad of the net tie: `gap_mm` 0.8048 (0.772 +- 0.05).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-layout -p lohuwika-route` | all passed except the 4 browser tests (no Chromium here) |
| `cargo test -p lohuwika-cli --test layout_cli --test test_pairs` | 11 and 3 passed |

## Test changes

TC-085-1: tool list in `unknown_tool_is_an_error`. `tests/dc.rs` builds a `Footprint` and got the two new fields.

## Open problems

The fixtures were not opened in KiCad (not available here).
