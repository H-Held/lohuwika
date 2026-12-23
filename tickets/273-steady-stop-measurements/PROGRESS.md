# 273 - Progress

Updated: 2026-12-23 03:10 UTC

## State

Implemented, affected tests run. Not committed by the agent.

## Next step

Review, full run, merge.

## Decisions and assumptions

- 2026-12-23: the run itself says that it ended early (`PatternReport::ended_at_s`), by the rule of the time loops
  (`t < stop - 1e-14 s`). So a full run that ends a rounding error before the stop time stays complete.
- 2026-12-23: a window without `to` goes to the stop time, so it is undefined after an early end (R1). The user gives `to=`.
- 2026-12-23: `trig`/`targ` with both crossings before the end stays valid: it has the value of the full run, and it
  has no window to set. Not found: `targ not reached, run ended at t=<s> s`.
- 2026-12-23: the reason is printed as a warning also for a measurement with `.check`, only for the early end (R1).
  Other undefined measurements with `.check` print no reason, as before.
- 2026-12-23: `.meas ... thd` and the like after the early end are undefined like all others (exit code 3 with
  `.check`), before it was E1030 with few samples and an invented value with enough. `.fft` gives E1030, exit code 1.
- 2026-12-23: the early end comes before E0530 (division by zero): the last row is not the row of the measurement.
- 2026-12-23: with a start time of `.tran` the extra cycles count from it (`PatternSettings::stop_from`).
- 2026-12-23: `.step`, `--mc`, `--wc` refuse `--steady` (exit code 2), so R3 needs nothing there.

## Rejected approaches

- Compare the last sample with the stop time in the evaluation: needs a tolerance there.
- Merge the interpolation of `measure.rs` and `stream.rs`: the fix does not need it.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core -p lohuwika-spice -p lohuwika-cli`, fast tests | 1764 passed; 0 failed; 5 ignored |
| `cargo test --release -p lohuwika-cli --test steady` | 24 passed; 0 failed |
| the same without the fix | 4 failed: C1, C3, crossings, spectrum |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

None.

## Open problems

- `--window` after the early end still gives a file with only the header.
