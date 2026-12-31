# 370 - Bug: `.hb` refuses circuits with a delayed `wifi` or `rfam` source - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the netlist of the goal with and without `delay=30m` | exit 0, same table |
| C2 | R2 | negative | the unstable circuit of the tests of 083 | E1157 as before |
| C3 | R3 | negative | `SIN(0 5)` and `.hb 1k 5` | exit 1, exact E1153 text |
| C4 | R4 | positive | `generic_ferrite_bead` with `.hb` | exact warning |
| C5 | R4 | negative | the same without the part | no warning |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
