# 407 - Co-simulation on the compiled solver - Eval

## Setup

`cargo build --release --locked`. Speed: `scripts/bench/long/bench.py`, median of 3 runs, nothing else running.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `--timing` of both co-simulations of `scripts/bench/long/` | no `fallback` |
| C2 | R1 | negative | co-simulation with a circuit the compiled solver refuses | general solver runs, `fallback` names the reason |
| C3 | R2, R3 | positive | all co-simulation tests, traces against `dev` before | same order of events; values as decided |
| C4 | R3 | negative | comparison with one changed value | reported as different |
| C5 | edge | negative | emulator that stops in the middle of a window | same error as today |
| C6 | edge | positive | early stops with checkpoint | same rows as one run to that time |
| C7 | R4 | positive | benchmark before and after | table |

## Required tests

- `lohuwika-core`, `lohuwika-cosim`: all. `lohuwika-cli`: co-simulation tests.

## Done when

- All checks and required tests pass.
