# 327 - Bug: `.loop` with few points gives a wrong margin, `.noise` gives nonsense for a gain of 0, both without a message - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | B6 with 2 points | right values or an exact warning |
| C2 | R1 | positive | B6 with `dec 10` | right values, no warning |
| C3 | R2 | negative | op-amp of B8 | 5 of 5 frequencies in the notice |
| C4 | R2 | positive | a gain of -200 dB | value stays |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
