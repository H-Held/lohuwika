# 170 - Summary

- Result: both netlists run with default settings, also with half the maximum step.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `84276f2`, `tickets/170-newton-fail-hard-short-inductive-line/PROGRESS.md`

## Cause

Two causes, one after the other:

1. At t = 94.0 us 10 Newton iterations are not enough at any step size (as ticket 169). Its fix, 200
   iterations in the last attempt, lets both netlists run.
2. With another maximum step (1 ns) the run still stopped at t = 171.4 us, dt = 6.1e-16 s. All node
   voltages had converged, only the current of `V24` jumped between 0 and 1.95 mA for ever. The
   charge of the diode D01 at 233 A is a capacitance of about 1e-4 F; divided by the step this is about
   1e11 S, and the last bit of 24 V times that is milliamperes. Every step cut makes it worse.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | In the last attempt an update that has not shrunk for 10 iterations counts as converged if the rounding of the equations explains it. The rounding per unknown comes from four extra solves with the same factors | no fixed limit fits: the noise depends on the step and on the capacitances |
| 2026-12-22 | Not while damping holds the update back; node voltages at most 0.1 mV | first version without this accepted `v(d)` = 23.88 V instead of 23.90 V in the test of 169 |
| 2026-12-22 | Only in the last attempt, where the run stopped before | runs that worked keep their bits |
| 2026-12-22 | C1 of `eval.md`: 73.6 V is `v(ds)`, not `v(drain)`. Value and limit unchanged | the run gives max `v(ds)` 73.56 V. `v(drain)` cannot reach 73.6 V: D01 clamps it to 24 V + 1.1 V + 0.06 Ohm * 233 A = 39 V (run: 38.1 V) |
| 2026-12-22 | The branch contains the branch of 169 | both need the last attempt |

## Checks

- C1: `v(ds)` 73.56 V, `i(vsh)` 234.2 A (reference 73.6 V, 233 A). Old engine: stops at t = 94.0 us.
- C2: `v(drain)` 25.99 V, `i(vsh)` 0.397 A (reference 26.2 V, 0.39 A). This netlist ran before too.
- C3: exit 1, `maximum step count 10 exceeded at t = ...`.
- C4: values 10 % higher are rejected in the test.
- C5: `a_circuit_without_a_solution_still_fails` (test of 169), error line unchanged.
- Up to 90 us the output of old and new engine is byte-identical.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core` | 400 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cli --test short_on_line --test newton_last_attempt` | 4 passed, 3 passed; 0 failed |
| `cargo clippy -p lohuwika-core -p lohuwika-cli --all-targets -- -D warnings` | no findings |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests, which CI runs) | 1875 passed 0 failed 16 ignored |

## Test changes

None. New tests only.

## Open points

- At 69.1 us `v(drain)` goes to -564 V for 0.1 ns, in the old engine too (byte-identical): the diode model
  drops its stored charge at once and 25 A go through the 22 Ohm across `Lstr`. Not part of this ticket.
- 223: Newton no longer stops, but the error estimate has the same rounding problem and the step stays at 1e-16 s.
- `--fixed-step` was not part of the requirements and is unchanged.
