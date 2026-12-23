# 274 - Burst noise: wrong rate and duty when the rise time is long - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `duration=0.2u rate=100k`, rise time 1 us | right duty and rate, or the exact error |
| C2 | R1 | positive | rise time 1 ns | duty 0.02 within the statistic error |
| C3 | R2 | positive | tests of LoHuWiKa#230 | unchanged |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
