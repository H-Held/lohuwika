# 325 - Summary

- Result: the voltage of a net between blocked diodes no longer depends on a small `rs`, in both solvers and with fixed steps.
  Before, two diodes in series gave -150.46 V to -163.44 V instead of -162.58 V without a message, and fixed steps stopped.
- Merged into: dev. Version impact: Z.
- Last complete progress: `tickets/325-diode-series-resistance-leakage/PROGRESS.md` at commit `a3f792b4` (cause with numbers, fix, relation to 330).

Cause: rounding while the matrix is filled. The net is held by 1e-12 S per diode; the last bit of `1 / rs` = 1000 S is
1.1e-13 S. Newton converges to the right solution of the rounded matrix, or jumps between two of them.
Fix: `leakage.rs` finds groups of nodes that only leakage can hold. When a step loses it, the step is repeated with the
unknowns of 281 (`basis.rs`), and the run goes on with them. The compiled solver knows them now too.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | The matrix is asked, not the result | a right run converges in the same way as a wrong one |
| 2026-12-23 | Limit: `eps / rs` above a tenth of `reltol` of the holding conductance | part of the tolerance, not a new one |
| 2026-12-23 | Circuits without such a group keep their unknowns and their bits | R3 |
| 2026-12-23 | Not in the operating point | every node has a helper conductance of 1e-12 S to ground there |
| 2026-12-23 | The way up to 0.4 V is free for Newton, only in the restart step after the last attempt with these unknowns | the damping allows 60 V in 200 iterations, a pause ends from -93 V |
| 2026-12-23 | The fix of 330 stays | another cause: it checks the start, 325 the matrix |

## Rejected approaches

- The other unknowns from the start in every circuit with a small resistor: changes the bits of all of them.
- A smaller `reltol`, more iterations or a second try of the fixed step: the rounded matrix stays wrong.
- The free way already in the last trapezoid attempt: keeps a ringing of 2.3 V at the inductor (`regress_281`).

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `34a73ded` (`dev` merged; Linux, local) | 4136 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52730079560 at `34a73ded` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, clippy of the workspace, `cargo deny check` | pass (local clippy and fmt, CI) |
| C1, C2: circuit of B3, `rs` 0, 1m, 10m, 0.1, 1, 10, 100, adaptive and `--fixed-step`, `dev` before | -150.46 to -163.44 V; fixed steps fail for 1m to 1 |
| the same, now | -162.582 V in all 14 runs |

New tests: `regress_325.rs` (reference by bisection of the diode law, no engine value), unit tests in `leakage.rs`.

## Results that move

`dev` before and after, 167 netlists x 3 step modes: 474 runs byte-identical, 21 did not end within 6 s in both and are not
compared, 6 differ: `examples/esp32-demo` by at most 1e-9, `leak_diode_string.cir` (169) by at most 0.0164 V. There the new
values are right: six equal diodes share 1.000003 V, now 0.166667 V each, before 0.161 to 0.176 V.

## Test changes

- TC-325-1: `a_snapshot_keeps_the_changed_unknowns` (281) runs without the new search; assertions unchanged. The new test
  `a_snapshot_keeps_the_unknowns_of_a_lost_leakage` checks the way of 325. Both fail when a snapshot loses the unknowns.

## Not verified, open points

- The compiled solver goes on with one core after the change of the unknowns.
