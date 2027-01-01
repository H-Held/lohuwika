# 411 - Capacitance: tracks that are not in the netlist do not shield - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | A, X, B side by side, X not in the netlist | no capacitor A to B; A to the plane as with X grounded, without the share of X; fails on the old code |
| C2 | R1 | positive | X on the neighbouring layer between a trace and the plane | A to the plane is smaller than without X; no capacitor to X |
| C3 | R2 | negative | boards of the tests with all nets known, before and after | same values, no expected value changed |
| C4 | R3 | positive | a cell in ring 1 farther away than a cell in ring 2 | the nearer one counts, or the record that no board shows it |

## Required tests

- all

## Done when

- All checks and required tests pass.
