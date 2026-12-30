# 364 - Machine code for the whole run - Eval

## Setup

`cargo build --release --locked`. Speed: median of 5 alternating runs, one machine, nothing else running.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | benchmark of long runs | table with the split per circuit, parts add up to the wall time within 5 % |
| C2 | R1 | negative | benchmark with a missing emulator | error names it, no numbers |
| C3 | R2, R3, R7 | positive | suite50, `--threads 1` and `auto`, against `dev` before 364 | same bytes |
| C4 | R2, R7 | negative | comparison with one changed digit | reported as different |
| C5 | R4, R7 | positive | golden circuits with `method=gear` and `--fixed-step` | within 163 R3 of the general solver |
| C6 | R4 | negative | circuit the compiled solver refuses | general solver runs, a note says it |
| C7 | R5, R7 | positive | all co-simulation tests, traces against `dev` before 364 | same bytes, same order of events |
| C8 | R5 | negative | emulator that stops in the middle of a window | same error as today |
| C9 | R6 | positive | share of the output before and after | table |
| C10 | R8 | positive | speed against the goal that was written down after R1 | goal reached |
| C11 | edge | negative | step with an infinite solution value | rejected, not accepted as converged |
| C12 | edge | positive | `LOHUWIKA_CODE=table` | same bytes |

## Required tests

- `lohuwika-core`, `lohuwika-cosim`: all. `lohuwika-cli`: co-simulation tests.

## Done when

- All checks and required tests pass.
