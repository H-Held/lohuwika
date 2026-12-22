# 243 - Protocol: analog outputs (DAC) and touch inputs - Eval

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | fake endpoint sends `analog` 1.65 V at 10 us, load 1 MΩ, `r_out` 100 Ω | net voltage 1.65 V x 1e6 / (1e6 + 100) within 1e-6 relative after `t_edge` |
| C2 | R1, R2 | negative | `on` false at 20 us; net has 10 kΩ to ground | net voltage 0 within 1e-9 V; before the first `analog` too |
| C3 | R3 | positive | net rises over `threshold_high` at 5 us, falls under `threshold_low` at 9 us | endpoint gets `edge` 1 and 0 at the crossing times |
| C4 | R3 | negative | net stays between the thresholds | no `edge` |
| C5 | R4 | negative | `mode = "dac"` without `r_out`; `mode = "touch"` with `r_out` | `E1027` with file, line, column |
| C6 | R4 | positive | config with one pin of each mode | run starts, `pinmap` has modes `dac` and `touch` |
| C7 | R5 | positive | all existing cosim tests and vectors | unchanged and ok |
| C8 | R5 | negative | endpoint without `dac` sends `analog` | `P0009` |
| C9 | R6 | positive | events file of C1; both vector files | `analog` rows with time and volts; vectors pass |
| C10 | R1 | negative | `volts` missing with `on` true; present with `on` false; on an `out` pin | `P0004`, `P0004`, `P0010` |
| C11 | R6 | negative | vector with a wrong field name | `P0004` |
| C12 | edge | negative | pin mapped as `dac`, endpoint without the capability | error names pin and `dac`, no simulation step |

## Required tests

- all

## Done when

- All checks and required tests pass.
