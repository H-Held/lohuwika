# 354 - Bug: `[[tests.expect]]` reference file gets E0091 next to its cell error - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | reference file with a wrong cell and a Latin-1 byte | only the cell error |
| C2 | R2 | positive | valid cells, a Latin-1 byte | E0091 |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
