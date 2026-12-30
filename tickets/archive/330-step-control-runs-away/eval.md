# 330 - Bug: `run` reports 2e10 V behind a diode with a B load, exit code 0 - Eval

## Setup

`cargo build --release`. Save `runaway.cir` from `rd.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika run runaway.cir -o x.csv` | `bak1` 3.632 to 3.706 V, `bakm` 4.75 to 4.85 V |
| C2 | R1 | negative | on the commit before the fix, the same command | `bakm` above 1e6 V: the check finds the bug |
| C3 | R2 | positive | highest value of `v(bak)` in `x.csv` | below 5.15 V |
| C4 | R2 | negative | `runaway.cir` with a B load that has no solution | exit code 1 and a message, no table with values |
| C5 | R3 | positive | `runaway.cir` without the line `R14` | exit code 0, `bakm` 4.75 to 4.85 V |
| C6 | R3 | negative | the same with `Cb` and `Bl` connected to a node without a path to ground | exit code 1 and a message |
| C7 | R4 | positive | `cargo test --workspace` | all pass, no changed golden data |
| C8 | R4 | negative | `git diff --stat` on the golden data | empty |

## Required tests

- New regression test with `runaway.cir`, and one without `R14`.
- `cargo test -p lohuwika-core`

## Done when

- All checks and required tests pass.
