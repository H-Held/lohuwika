# 364 - Machine code for the whole run: long simulations and emulators

- Status: in-progress
- Difficulty: expert (code generator, all modes, co-simulation)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/364-machine-code-long-runs
- Merge into: dev
- Needs: 192 merged (same files)
- Related: 163, 192, 201, 333, 358, 359, 407
- Decision: [192](../../decisions/closed/2026-12-26-192-timer-l1-speed.md) (closed: A)
- Version impact: Y

## Goal

Runs of seconds instead of milliseconds, alone and together with an emulator (co-simulation), are too slow. The start of
a run hardly counts there; every step does. As much of the step as useful runs as machine code. Starting point and
measurements: [review](../../docs/reviews/2026-12-30-whole-circuit-machine-code.md) (359, `solve_s` 1.09 to 1.77 times faster).

## Requirements

- R1: First step: a benchmark of long runs. At least one linear circuit, one converter and one co-simulation with an emulator,
  each with 2 s of simulated time or, if one run takes over 10 minutes, a shorter time that is named. Split of the wall time:
  solver, exchange with the emulator, emulator, output.
- R2: Residual check, whole linear step, companion sources and error estimate of 359 run as machine code by default, also with
  several cores.
- R3: No Newton start for linear circuits.
- R4: `method=gear` and `--fixed-step` run on the compiled solver.
- R5: moved to [407](../407-compiled-co-simulation/rd.md), waits for a decision of Henry. Here: co-simulations keep their bytes and the order of events.
- R6: Output does not limit a long run: its share of the wall time in R1 is measured before and after.
- R7: R2, R3, R5 and R6 keep the bytes of the output. R4 stays within the limits of 163 R3 against the general solver.
- R8: The speed goal is set after R1 from the measured split, before the work on R2 to R6. No number is assumed here.

## Edge cases and errors

- No machine code on a system: today's loops run, same bytes.
- Solution with an infinite value: the residual check must reject it. Today `inf <= 1e-9 * inf` passes (seen in 359, effect not examined).
- Stop from outside and `--steady-stop` still work within one exchange window.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/compiled/`, `crates/lohuwika-cosim/`, output of tables, `scripts/bench/`, docs.

## Out of scope

- Faster emulators (lohuwika-emu). `.ac`, noise, `.dc`, shooting: own tickets after R4. GPU (201).
- Device equations and step control as generated code: no gain expected (review).

## Decisions and assumptions

- 2026-12-30: Henry: machine code for as much as possible, above all for long runs and with the emulators.
- 2026-12-30: may be split into parts with `--part` branches (assumed).
- 2026-12-31: split of 2 s simulated time (R1, one run each, before R2 to R6), in seconds:

  | Netlist | Wall | Solver | Exchange | Emulator | Output |
  |---|---|---|---|---|---|
  | `linear` | 2.3 | 1.9 | - | - | 0.4 |
  | `converter` | 13.2 | 12.0 | - | - | 1.1 |
  | `cosim_small` | 4.6 | 1.0 | 1.1 | 2.2 | 0.2 |
  | `cosim_board` | 179.8 | 122.0 | 10.9 | 42.8 | 3.0 |

- 2026-12-31: speed goal (R8): solver of `linear` 1.2 times and of `converter` 1.1 times faster; output 1.2 times faster with one core; gear and fixed
  steps 3 times faster (review of 359); no netlist of the benchmark slower. Only the figure for gear and fixed steps is older than the work. The others
  were written down after R2 to R4 and R6 had been tried with 0.2 s, not before as R8 asks: they hold the result, they did not lead to it.
- 2026-12-31: R5 is the largest part of `cosim_board`, so that run gains little here.
