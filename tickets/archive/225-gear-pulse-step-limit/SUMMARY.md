# 225 - Summary

- Result: done. `method=gear` with step control runs a plain RC with a `pulse` source (539 rows,
  0.08 s); before: `maximum step count 3000000 exceeded`. Cause: step doubling limited the full
  step, which only estimates the error, to the BDF2 ratio limit. So the accepted half steps
  could never grow after a corner of the source. Now the limit holds for the accepted half
  steps (`transient.rs`, `bdf2_ratio`).
- Merged into: `dev`
- Version impact: Z
- Last complete progress: `d108f57` (no `PROGRESS.md`, one session).

## Decisions

- 2026-12-21: the full estimate step uses twice the ratio limit and the same method as the half
  steps. Else it would run as backward Euler and the error estimate would compare two methods.

## Rejected approaches

- Higher step limit: hides the cause.

## Tests

| Check | Result |
|---|---|
| C1, C2 | `gear_runs_a_pulse_like_the_trapezoidal_method`, `gear_runs_a_pulse_with_zero_rise_and_fall`: ok; both fail without the fix. Limit 5e-3 V against trapezoidal and exact solution |
| C3 | `gear_keeps_the_step_limit_error`: ok |
| C4 | `suite50 same` against `67360f2`: `same: 50 of 50 equal` (before the merges of `dev`) |

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` on d108f57, Windows 11 | 1779 passed, 1 failed, 9 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | ok |
| CI on `b838943` (Linux, Windows, cargo deny) | green, run 50918133064 |

The failed test is `close_without_bye_is_a_lost_connection` (`cosim.rs`). It fails without this
ticket too: the German Windows text of error 10053 has two lines, the test allows one.

## Test changes

New file `crates/lohuwika-cli/tests/gear_pulse.rs`. No existing test changed.

## Not verified, open points

- `close_without_bye_is_a_lost_connection` on German Windows: no ticket yet.
- 224 is not solved by this fix (fails at t = 0).
