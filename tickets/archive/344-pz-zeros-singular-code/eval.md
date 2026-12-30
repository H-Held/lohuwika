# 344 - Bug: `.pz ... zer` on a singular circuit gives E1184 instead of E1183 - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the singular netlist of the goal with `vol zer` | exit 1, E1183 text as with `vol pz` |
| C2 | R2 | negative | a solvable netlist whose output does not depend on the input, `vol zer` | E1184 as before |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
