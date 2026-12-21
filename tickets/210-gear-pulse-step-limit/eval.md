# 210 - `method=gear` with a `pulse` source: step limit on a plain RC - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika run` on the netlist of Findings | exit 0; fails before the fix with `maximum step count 3000000 exceeded` |
| C2 | R2 | positive | same netlist, gear against trapezoidal | `v(out)` within the existing transient tolerance |
| C3 | R1 | negative | circuit that needs more steps than the limit | same step limit error text as before |
| C4 | R3 | positive | suite50 `same` against base | `same: 50 of 50 equal` |

## Required tests

- all

## Done when

- All checks and required tests pass.
