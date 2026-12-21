# 064 - DC sweep `.dc` - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | `.dc V1 0 10 1` on 1 kΩ / 1 kΩ divider | 11 rows, `v(mid)` = V1/2 exact to 1e-9 |
| C2 | R1 | positive | diode `.model d D(is=1e-14 n=1)` directly across V1, `.dc V1 0 0.8 0.01` | current at 0.7 V within 1 % of `is*(exp(0.7/0.02585)-1)` = 5.8 mA (engine thermal voltage 0.02585 V) |
| C3 | R1 | positive | nested `.dc V1 0 5 1 V2 0 2 1` | 18 rows, two value columns |
| C4 | R3 | positive | Schmitt trigger sweep up | switching point at upper threshold ±1 % |
| C5 | R4 | positive | `.meas dc vmax max v(mid)` | 5.000 V |
| C6 | - | negative | crafted non-convergent point | exit 1, `error E1041: .dc point ... did not converge`, CSV ends before it |
| C7 | - | negative | `.dc V1 0 10 1e-6` (10 M points) | exit 1, `E1042`, nothing run |
| C8 | R1 | negative | `.dc V9 0 1 0.1` | exit 1, `E1043` |
| C9 | R2 | negative | single sweep | exactly one value column |
| C10 | R3 | negative | Schmitt sweep down | switch at lower threshold ±1 %, not upper |
| C11 | R4 | negative | `.meas dc` on `v(nope)` | exit 1, `E1000` |
| C12 | R1 | positive | `.dc param rv 1k 3k 1k` on divider 1 kOhm (top) / `{rv}` (bottom) at 10 V | 3 rows; `v(mid)` = 5, 6.6667, 7.5 V within 1e-6 |
| C13 | R1 | positive | only if LoHuWiKa#218 is on `dev`: `.dc temp 27 127 100`, 1 V across a resistor with `tc1=1e-3` | current at 127 degC = current at 27 degC / 1.1, within 1e-9 relative |

## Required tests

- `all`

## Done when

- All checks pass.
