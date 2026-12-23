# 301 - Summary

- Result: `.ac` takes `time` just after 0 instead of 0. Parts with `time > 0 ? <law> : <start>` have the model of the running
  circuit: angle of `generic_motor_dc`, state of charge of the five batteries, speed of `generic_wind_turbine`.
  Docs: [ac-analysis.md](../../../docs/api/ac-analysis.md#time).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/301-ac-time-start-branch/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `time` = `f64::MIN_POSITIVE` for the slopes of expressions, one constant in `ac.rs` | every part works, also those of users; ramps stay at their start; no change of a part file |
| 2026-12-23 | the operating point stays at `time` = 0 | it needs the start branch, and its bits must stay (R2) |
| 2026-12-23 | docs: a battery at exactly 0 A has a kink, give a DC current | charge and discharge have different laws there, for example lead-acid |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-core`, fast tests | 534 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --test ac_analysis --test test_pairs --test motors --test sources --test wind --test servo --test op --test library_parts --test laplace`, fast tests | 183 passed; 0 failed |
| `--test ac_analysis t301` with `time` = 0 as before | 1 passed; 5 failed: the bug is shown by C1, C2 and the wind turbine; the test that passes checks R2 |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run | 3348 passed 0 failed 17 ignored (batch of 239 066 301 302 017) |

Checks: C1 passed: 19.867 dB, -141.04 deg; angle = speed / (j 2 pi f) to 1e-9; C2 passed with 0.1691 V per A, 0.24 % from the 0.1695 of the ticket; C3 passed: `.op` and `.tran` of motor, battery and wind turbine, output of the program without the fix (build of 298) and of the new one compared byte by byte, no difference; the new test finds a changed supply.

## Test changes

None, only new tests.

## Not verified, open points

- **Other bug, not fixed (in 065, `crates/lohuwika-cli/src/ac_cmd.rs`, `Table::row`):** the `.ac` CSV has the name of a net that a part shorts to ground (`when_disabled = "short"`, for example `x1.t_rise` of the motor), but no values for it. Every column behind it is shifted by one signal: `generic_motor_dc` has 55 names and 53 values, `generic_battery_li_nmc` 59 and 57. The program without the fix does the same. The filter `k > 0` drops the net. With `--save` of other signals the CSV is right, so the new tests use `--save`. It needs a ticket.
- C2: `.ac` gives 0.1691 V per A, the ticket says 0.1695. The transient at 0.05 A gives 0.1674 (half the peak-to-peak value, divided by the amplitude); self-discharge lets the state of charge drift there.
- The turn of `generic_servo_hobby` was run: its speed has no small signal from the supply, so its columns are the same as before.
- 239 and 066: the change of `ac.rs` applies to both worktrees without a conflict (`git apply --check`). `.loop` uses the same `Linear`. It was not built or run there.
- `speed_medium`, `speed_slow`, `cargo deny check` and Windows were not run by the agent of this ticket.
