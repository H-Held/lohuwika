# 408 - `parasitics`: touching pads of two parts stop the run - Eval

## Setup

`cargo build --release --locked`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | two parts, pads 0.45 and 0.5 mm apart, grid 0.1 and 0.05 mm | exit 0, net ideal with the reason |
| C2 | R1 | negative | pads 0.55 mm apart, grid 0.05 mm | `no copper from pad ...`, as today |
| C3 | R2 | positive | two touching pads and a third part 25 mm away, all orders of the parts | same values, within 1 % of `rho l / (w t)` |
| C4 | R3 | positive | trees of three terminals, first distance 1e-9 to 1e-3 of the largest, all orders | no branch of 0, way sums within 1e-3 of the largest |
| C5 | R3 | negative | the code before | C1, C3 and C4 fail |

## Required tests

- all tests of `lohuwika-layout`, `lohuwika-spice`, `lohuwika-cli`

## Done when

- All checks and required tests pass.
