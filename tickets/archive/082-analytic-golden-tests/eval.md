# 082 - Golden tests from exact Laplace solutions - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | `cargo test --release --locked analytic` | all ≥ 9 cases pass |
| C2 | R2 | negative | temp change of one formula sign | that case fails with case, time, expected, got, tolerance |
| C3 | R3 | positive | halve max step in one case | tolerance shrinks per documented rule, still passes |
| C4 | R3 | negative | temp change of R in one netlist by 1 % | case fails |
| C5 | R4 | positive | test time | each case < 1 s |
| C6 | R4 | negative | grep module for `speed_medium`/`speed_slow` | none (fast class) |
| C7 | R5 | positive | `docs/TESTING.md` | module and rule listed, link valid |
| C8 | R5 | negative | temp copy with broken link | link check fails |
| C9 | R1 | negative | temp removal of one required case from the module; run the test that compares the case names with the R1 list | fails and names the missing case |

## Required tests

- `all`

## Done when

- All checks pass.
