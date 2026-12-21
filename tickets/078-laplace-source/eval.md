# 078 - Laplace controlled sources - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R4 | positive | `E1 out 0 in 0 laplace=1/(1+s*1m)`, 1 V step | v(out) = 1−e^(−t/1 ms) within 0.1 % |
| C2 | R1 | positive | `G` form into 1 Ω | same curve as C1 |
| C3 | R2 | positive | 2nd order `w0^2/(s^2+2*z*w0*s+w0^2)` with `.param` | overshoot matches formula for ζ = 0.3 within 0.5 % |
| C4 | R2 | negative | `laplace=1/(1+s^1.5)` | exit 1, `E1120` names `s^1.5` |
| C5 | R3 | positive | `exp(-s*1m)/(1+s*1m)` | C1 curve shifted by 1.000 ms |
| C6 | R3 | negative | two `exp` factors | exit 1, `E1120` |
| C7 | R4 | positive | `.op` with `laplace=5/(1+s)` and 1 V in | v(out) 5 V |
| C8 | R4 | positive | (if 065 merged) `.ac` of C1 | −3.01 dB at 159.15 Hz |
| C9 | - | negative | `laplace=s^2/(1+s)` | exit 1, `E1121` |
| C10 | - | negative | `laplace=1/(s-s)` | exit 1, `E1122` |
| C11 | - | negative | `laplace=1/(1-s)` | warning `unstable pole at 1 rad/s`, exit 0 |
| C12 | - | negative | order 25 | exit 1, `E1123` |
| C13 | R5 | positive | link check docs | valid |
| C14 | R5 | negative | temp copy with broken link | check fails |
| C15 | R4 | positive | `laplace=1/(1+s*1u)^20`, 1 V step, max step 10 ns | v(out) at 20 µs = 1 − e^(−20)·Σ_{k<20} 20^k/k! = 0.530 ±0.5 % |
| C16 | R4 | negative | curve check of C1 fed the solution with τ = 1.01 ms | rejected |
| C17 | R1 | negative | `E1 out 0 laplace=1/(1+s)` (no control nodes, no input expression) | exit 1, parse error names `E1`, no CSV |

## Required tests

- `all`

## Done when

- All checks pass, golden transient results unchanged.
