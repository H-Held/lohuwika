# 217 - Summary

- Result: `generic_opamp` 0.2.0 has the features `slew_limit` (`slew_rate`) and `current_limit`
  (`i_out_max`), both off by default. Docs:
  [docs/api/library.md](../../../docs/api/library.md#operational-amplifier)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `8c9d454`, `tickets/217-opamp-slew-output-current/PROGRESS.md`

## Decisions

- 2026-12-22: the output stage of the model stays as it is; the features add currents at `out`. So
  the results without them are the same bytes (R4).
- 2026-12-22: third feature `output_drive`, required by both: a helper without an effect of its own.
  The format has no other way to share an element between two features.
- 2026-12-22: smallest values 1 V/s and 1 nA instead of "above 0": `min` of the format includes the
  limit itself.
- 2026-12-22: both features refuse `r_out = 0` with E0211. An ideal voltage source cannot be limited
  by a current beside it.
- 2026-12-22: with a supply below `2 * v_headroom` the output of the features is in the middle of the
  supply. With the limits of the old stage, which then cross, no operating point was found.
- 2026-12-22: with `slew_limit` the state stops at the supply limits, so the output leaves saturation
  without the delay of the old model. 150 can use the same for the model without features.

## Tests

| Command | Result (summary line) |
|---|---|
| `lohuwika library-test library/ --part generic_opamp` (C1, C3) | `5 passed, 0 failed` |
| `cargo test --release -p lohuwika-cli --test opamp_limits` (C1 to C4, C7, C8) | `7 passed; 0 failed` |
| `cargo test --release -p lohuwika-libcheck --test cli` (C6, C9) | all passed |
| C5, C10: CSV of a buffer with the part of `dev` before and after | same bytes; `gbw=2meg`: different |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2091 passed 0 failed 16 ignored |

## Test changes

- TC-217-1: `opamp_gain_test_detects_a_limit_before_the_pole` lists the three new reference tests.
