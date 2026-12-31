# 371 - Bug: fuse parts with a rating that is no number, thermal tables with a comma in a pad number - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | a part with `rating_a` as `enum`, default `"10"` | exact code and text |
| C2 | R1 | positive | the fuses of the library | no error, same values |
| C3 | R2 | positive | a table with the column `"T(U1.1,2)"` | the other columns and this one are read |
| C4 | R2 | negative | a table whose row has a field too many | E0262 as before |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
