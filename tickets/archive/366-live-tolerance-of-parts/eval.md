# 366 - Bug: `lohuwika live --mc` refuses tolerances of library parts - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the call of the goal | exit 0, `mc_stats` line after 2 runs |
| C2 | R2 | negative | the same without `--library`, netlist with a plain resistor and `.tol xr.resistance 10` | exit 1, E1062 text as before |
| C3 | R3 | positive | netlist with `V1 in 0 dc 1 ac 1` and `.tran` | the warning `ac specification ignored (transient only)` once on standard error |
| C4 | R3 | negative | netlist without a warning | no warning line |
| C5 | R4 | positive | read `docs/api/live.md` | the sentence fits the code |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
