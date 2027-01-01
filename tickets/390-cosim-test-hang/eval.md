# 390 - Test `t157_c2_c3_input_at_the_stop_time` hung once for 20 s - Eval

## Setup

`cargo build --release --locked`. Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | run that shows the hang | reason in `SUMMARY.md` |
| C2 | R2 | positive | 200 runs under load | all pass |
| C3 | R3 | negative | the new or changed test against the code before the fix | the test fails |

## Required tests

- All co-simulation tests.

## Done when

- All checks and required tests pass.
