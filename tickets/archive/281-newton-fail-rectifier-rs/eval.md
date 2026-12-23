# 281 - Bug: Newton fails in the mains rectifier with `rs=10m` or `--fixed-step` - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | both netlists of 252 with `.model D D(rs=10m)` | exit code 0, current within 1 % of the run without `rs` |
| C2 | R2 | positive | both netlists with `--fixed-step` | exit code 0, same limits |
| C3 | R4 | negative | golden tests, all tests of 169, 170, 224 and 252 | unchanged |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
