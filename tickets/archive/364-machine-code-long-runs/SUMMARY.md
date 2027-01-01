# 364 - Summary

- Result: long runs are faster with the same bytes: the coded loops around the solver are the default, also on several cores; linear circuits have no Newton
  start; numbers of a CSV table are formatted faster. `method=gear` and `--fixed-step` run on the compiled solver, 3 to 8 times faster.
- R5 (co-simulation on the compiled solver) is ticket 407: it waits for a decision of Henry about the bytes.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `2bc8e2cd`.

## Speed

`scripts/bench/long/bench.py`, 2 s simulated, median of 3 alternating runs, seconds, before / after. Same bytes in all four.

| Netlist | Solver | Exchange | Emulator | Output (to disk) | Wall |
|---|---|---|---|---|---|
| `linear` | 1.85 / 1.50 | - | - | 1.41 / 1.22 | 3.34 / 2.77 |
| `converter` | 12.06 / 10.68 | - | - | 3.95 / 3.98 | 16.10 / 14.74 |
| `cosim_small` | 1.14 / 1.13 | 1.25 / 1.25 | 2.23 / 2.50 | 0.05 / 0.04 | 4.82 / 5.06 |
| `cosim_board` | 123.1 / 125.3 | 11.2 / 10.9 | 41.2 / 41.9 | 6.5 / 7.2 | 182.1 / 186.7 |

- Goal reached: solver `linear` 1.24 times (goal 1.2), `converter` 1.13 times (1.1). Gear and fixed steps 3 to 8 times (3).
- Output: the disk is the limit in this table. Without it (`-o /dev/null`, one core, 0.2 s): 1.30 and 1.25 times faster (goal 1.2). Share of the wall
  time with the disk: `linear` 42 to 44 %, `converter` 25 to 27 %. It did not fall: the solver got faster and a file of 1.2 GB takes the time of the disk.
- Co-simulation: nothing gained. The 2 % of `cosim_board` are scatter: 9 alternating runs with 0.05 s give 1.549 / 1.526 s.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | R5 is ticket 407 | R5 and R7 contradict: the two solvers differ in the 16th digit. Only that part waits |
| 2026-12-31 | the goal of R8 for solver and output was written down after first measurements of the work, not before | forgotten; the ticket says so |
| 2026-12-31 | a BDF2 step is a backward Euler step from a bent past point | all programs serve it without a new one |
| 2026-12-31 | `--fast` with `method=gear`: normal mode with its own notice. Period cache with it: W0372 `method=gear has no cache` | both know only the trapezoid rule |
| 2026-12-31 | an infinite solution is refused by the residual check | `inf <= inf` held before |
| 2026-12-31 | rows are not written while the solver runs | needs the end of the run for windows, `--thin` and errors; little to gain without a faster disk |

## Limits

- An oscillator on the edge (`osc_s1_colpitts` of suite50) with fixed steps differs from the general solver by 2.5 times the limit of 163 R3 (with gear 3.5 times).
  The general solver differs from itself by 1.5 to 5.0 times when `reltol` changes by 1e-9 to 1e-7. All others are within the limit at common times.

## Tests

C1, C2: benchmark; without `--emulator` an error before the first run. C3: suite50 with one and all cores, 100 of 100 same. C4: a changed digit is reported.
C5: `t364_gear_and_fixed_steps_run_compiled_within_the_limit`, by hand 25 circuits of suite50. C6: `gear_in_fast_mode_runs_on_the_general_solver_...`, `t364_a_failed_fixed_step_keeps_its_error`.
C7, C8: tests of `lohuwika-cosim` and `tests/cosim.rs`. C9, C10: above. C11: `t364_an_infinite_solution_does_not_hold`. C12: `LOHUWIKA_CODE=table` and
`LOHUWIKA_STEP=loops` give the same bytes. Planted faults (no check for infinity, wrong weight of BDF2, wrong pair of digits) make 4 tests fail.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `2bc8e2cd` (Linux, local) | 4702 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser on the machine), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53036379224 at `2bc8e2cd` | Linux, Windows, cargo deny: success |

## Test changes

TC-364-1 to TC-364-3: tests that used `method=gear` to reach the general solver.
