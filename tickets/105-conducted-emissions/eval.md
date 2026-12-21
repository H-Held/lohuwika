# 105 - Conducted emissions: LISN, receiver detectors, limit lines - Eval

## Setup

`cargo build --release --locked`; run `examples/emi-buck/` both variants.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | LISN impedance by `.ac` (065) or a sine sweep | 50 Ω ±5 % above 1 MHz |
| C2 | R2 | positive | `lohuwika emi` on a 1 MHz sine of 1 mV rms (amplitude 1.414 mV), `--period 1u` | peak detector 60 dBµV ±0.5 dB at 1 MHz |
| C3 | R3 | positive | pulse train 1 kHz repetition, `--period 1m` | QP below peak by the Band B pulse response value of CISPR 16-1-1 ±1.5 dB (verify against CISPR 16-1-1; write number and clause into the test) |
| C4 | R3 | negative | unmodulated sine, `--period` = one cycle | peak, QP, average equal ±0.5 dB |
| C5 | R4 | positive | `--limit cispr32-b` | plot and list use the class B values |
| C6 | R4 | negative | `--limit foo` | exit 2, `error E1352: unknown limit 'foo'; use cispr32-a, cispr32-b, cispr25-5 or a file` |
| C7 | R5 | positive | JSON output | 10 worst margins, verdict per detector |
| C8 | R6 | positive | example with and without filter | worst margin better by ≥ 20 dB with filter |
| C9 | R2 | negative | run of 10 µs | exit 1, `error E1350: run length ... too short for RBW 9 kHz; need at least ... s` |
| C10 | R2 | negative | `--probe nope` | exit 1, `error E1351: node 'nope' not in result '...'` |
| C11 | R1 | negative | LISN impedance at 10 kHz | below 50 Ω (filter part of the LISN), as CISPR 16 curve ±10 % |
| C12 | R5 | negative | signal 20 dB below the limit everywhere | verdict PASS for all detectors |
| C13 | R6 | negative | temp copy of the example with the filter shorted | improvement < 20 dB, example check FAIL |
| C14 | R1 | positive | `generic_lisn_5uh` impedance at 1 MHz | magnitude 26.6 Ω ± 10 % |
| C15 | R4, R5 | positive | `--limit cispr25-5` | class 5 values used; output has `limit cispr25-5 assumes generic_lisn_5uh` |
| C16 | R5 | negative | `--limit cispr32-b` | network line names `generic_lisn_50uh`, not the 5 µH part |
| C17 | R3 | negative | run shorter than 1 s without `--period` | QP `not available` with the notice of R3, no QP verdict; peak and average reported |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
