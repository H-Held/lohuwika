# 082 - Summary

- Result: nine linear circuits are compared with their closed inverse Laplace transform. Tests:
  `crates/lohuwika-cli/tests/analytic.rs`, rule:
  [docs/TESTING.md](../../../docs/TESTING.md#exact-solutions)
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `86f556a`, `tickets/082-analytic-golden-tests/PROGRESS.md`

## Decisions

- 2026-12-22: the tolerance is an error bound, not an estimate: the state is scaled to energy, where
  the free response of a passive circuit never grows. So local errors only add up.
- 2026-12-22: tests in `lohuwika-cli`: a netlist as text, and the whole way from file to CSV is checked.
- 2026-12-22: steps with `uic` at t = 0, so the input is an ideal step and has no rise time.
- 2026-12-22: trapezoid only. The bound needs a method that never makes an error grow; BDF2 with
  changing steps has no such proof.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test analytic` (C1 to C9) | `14 passed; 0 failed`, all together 0.08 s |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1995 passed 0 failed 16 ignored |

Every case fails with the wrong sign in its exponents and with 1 % more resistance. By hand (C2): one
sign of `rc_ramp` changed, the test names case, time, expected, got and tolerance.

## Test changes

None: only new tests.
