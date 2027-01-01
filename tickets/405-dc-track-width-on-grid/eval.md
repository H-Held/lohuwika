# 405 - `layout dc` and `coil`: width of a track on a coarse grid - Eval

## Setup

`cargo build --release --locked`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | tracks of 0.2, 0.3, 0.5 and 1.2 mm, 0, 30 and 45 degrees, default grid | within 2 % of `rho l / (w t)` |
| C2 | R1 | negative | without the correction | 0.5 mm is 17 % off |
| C3 | R2 | positive | sum of the heat of the cells | equal to `I^2 R` within 0.1 % |

## Required tests

- all tests of `lohuwika-layout`, `lohuwika-cli`

## Done when

- All checks and required tests pass.
