# 080 - Model order reduction (PRIMA) - Eval

## Setup

`cargo build --release --locked`. Test boards of 049.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | board with 2 ports, `--reduce 20` | report shows sizes, error < 0.5 dB up to 1 GHz |
| C2 | R1 | negative | `--reduce` = network size | exit 2, `E1140` |
| C3 | R2 | positive | Re(Z) of reduced model on dense grid | ≥ 0 everywhere |
| C4 | R2 | negative | passivity check of C3 fed a hand-made model with Re(Z) < 0 (negative resistor) | rejected, names the frequency |
| C5 | R4 | positive | step into port 1, full vs reduced | max difference within reported error |
| C6 | R3, R4 | negative | `--reduce 2` (too small) | report error > 3 dB and C5 comparison fails as expected |
| C7 | - | negative | `--ports XYZ` | exit 1, `E1141` |

## Required tests

- `all`

## Done when

- All checks pass.
