# 369 - Bug: `import asc` drops `.hb` and `K` and `F` lines that `run` takes - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | import a schematic with `.hb 1k 9`, then `run` | the line is there, `run` ends with exit 0 |
| C2 | R1 | negative | `.hb` and `.meas` in one schematic | `.meas` is a comment, exact warning |
| C3 | R2 | positive | `K1 L1 L2 0.99` and an `F` element | both lines are there, `run` uses them |
| C4 | R2 | negative | `K1 L1 L2 1` | comment, exact warning |
| C5 | R3 | negative | `.dc V1 list 1 2 3` | comment, exact warning |
| C6 | R4 | positive | read the page | fits the code |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
