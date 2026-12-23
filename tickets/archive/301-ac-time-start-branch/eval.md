# 301 - Bug: `.ac` takes the start branch of `time > 0 ? ... : ...` in parts - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `generic_motor_dc` with 12 V and `ac 1`, `s(x1.angle)` at 1 Hz | 19.867 dB, -141.04 deg, equal to speed / (j 2 pi f) |
| C2 | R1 | positive | `generic_battery_li_nmc` at 0.1 mHz | 0.1695 V per A as in a transient |
| C3 | R2 | negative | transient and `.op` of the same netlists before and after | no bit differs; the check finds a changed value |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
