# 273 - Summary

- Result: after an early end by `--steady-stop`, a measurement that needs later times is undefined, its `.check` fails with
  exit code 3 and a warning names the end of the run. The run does not end before the start time of `.tran`. Docs:
  [steady.md](../../../docs/api/steady.md#measurements-after-an-early-end).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/273-steady-stop-measurements/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the run reports its early end (`PatternReport::ended_at_s`), by the rule of the time loops (1e-14 s) | a full run that ends a rounding error before the stop time stays complete |
| 2026-12-23 | a window without `to` is undefined after an early end | it goes to the stop time of `.tran` (R1) |
| 2026-12-23 | `trig`/`targ` stay valid when both crossings come before the end | same value as the full run; they have no window to set |
| 2026-12-23 | the warning with the end of the run comes also with a `.check` | R1; other reasons stay as before |
| 2026-12-23 | `.meas ... thd` and the like: undefined, exit code 3 with `.check`; `.fft`: E1030 with a new text | with 64 samples or more both gave invented figures |
| 2026-12-23 | `--steady-extra-cycles` count from the start time of `.tran` when the circuit settles before it | else they would not be in the output |
| 2026-12-23 | interpolation of `measure.rs` and `stream.rs` not merged | the fix does not need it |

New public names: `PatternSettings::stop_from`, `PatternReport::ended_at_s`, `Stream::finish_run`, `Outcome::cut_off`.
Code that writes out all fields of the two structs needs the new ones.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test steady` (C1 to C3) | 24 passed; 0 failed |
| same, without the fix | 4 of the 6 new tests fail: C1, C3, crossings, spectrum |
| `cargo test --release -p lohuwika-core -p lohuwika-spice -p lohuwika-cli`, fast tests | 1764 passed; 0 failed; 5 ignored |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2593 passed 0 failed 17 ignored (batch of 273 277 265 269 270) |

## Test changes

None.

## Not verified, open points

- R3 with `.step` and `--mc`: `--steady` is refused there (exit code 2), so no run can end early.
- With a start time after the settling and no extra cycles, the CSV holds about one row. Use `--steady-extra-cycles`.
- `--window` that begins after the early end still gives only the header.
- JUnit and JSON reports show the value as undefined, without the reason. The HTML page shows the warning.
