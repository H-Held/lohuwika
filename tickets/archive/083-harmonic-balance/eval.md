# 083 - Periodic steady state by harmonic balance - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | linear RC driven by 1 kHz sine, `.hb 1k 5` | fundamental equals AC/formula within 0.01 %, harmonics ≈ 0 |
| C2 | R1, R4 | positive | diode clipper 1 kHz, `.hb 1k 20` | fundamental and 3rd harmonic within 0.5 % of long transient |
| C3 | R2 | positive | `--hb-time t.csv` | one period, matches transient last period within 1 % |
| C4 | R3 | negative | `.hb` on circuit where OP fails | exit 1 with OP error, not HB error |
| C5 | R4 | negative | `.hb 1k 2` on clipper (too few harmonics) | difference to transient > 0.5 % (detected by test) |
| C6 | - | negative | hard-switching circuit | exit 1, `E1150` with hint |
| C7 | - | negative | `.hb 1k 0` | exit 1, `E1151` |
| C8 | - | negative | source at 1.5 kHz with `.hb 1k` | exit 1, `E1152` |
| C9 | R5 | positive | link check docs | valid |
| C10 | R5 | negative | temp copy with broken link | check fails |

## Required tests

- `all`

## Done when

- All checks pass.
