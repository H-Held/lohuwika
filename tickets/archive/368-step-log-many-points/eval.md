# 368 - Bug: `.step dec` with very many points runs for minutes before E1050 - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `.step dec param r 1 10 1000000000`, time limit 5 s in the test | E1050 with the number of runs and the limit |
| C2 | R2 | positive | `dec` with 1, 10 and 3333 points, `oct` with 3 | same bits as before |
| C3 | R3 | negative | `.step dec param r 1 1.0000001 1000000000`, time limit 5 s | ends, exact text or values |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
