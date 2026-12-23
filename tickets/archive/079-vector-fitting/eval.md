# 079 - Vector fitting - Eval

## Setup

`cargo build --release --locked`. Synthetic data from known rational functions.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | data of known 4-pole function, `--order 4` | poles within 0.1 % of true poles |
| C2 | R1 | positive | same data as `mag_db,phase_deg` | same result within 0.1 % |
| C3 | R2 | negative | start poles in right half plane | all final poles stable |
| C4 | R3 | positive | `-o model.cir`, run `.ac` (if 065) or transient step | matches source data, RMS < 0.1 dB |
| C5 | R3 | positive | `--form rlc` | netlist runs, same response within 0.5 dB |
| C6 | R4 | positive | capacitor impedance data with ESR/ESL, `--passive` | `passive: yes`, Re ≥ 0 on grid |
| C7 | R4 | negative | same without `--passive`, noisy data | report states `passive: no` when Re < 0 somewhere |
| C8 | - | negative | 5 points, order 4 | exit 1, `E1130` |
| C9 | - | negative | frequencies out of order | exit 1, `E1131` with line |
| C10 | R5 | positive | link check docs | valid |
| C11 | R5 | negative | temp copy with broken link | check fails |

## Required tests

- `all`

## Done when

- All checks pass.
