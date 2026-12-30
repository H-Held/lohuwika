# 325 - Bug: silent wrong voltage behind diodes with a small `rs`; fixed steps stop there - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | netlist of B3 with `rs` 0, 1m, 10m, 0.1, 1, 10, 100 | minimum of `v(b)` as with `rs=0`, reference by calculation |
| C2 | R2 | positive | the same with `--fixed-step` | runs, same values |
| C3 | R3 | negative | golden data and oracle tests | unchanged and green |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
