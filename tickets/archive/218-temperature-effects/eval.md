# 218 - Temperature - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | R with `tc1=1e-3 tc2=1e-6`, `.temp 100`, `.op` | R = R0·(1+0.073+0.005329) ≤ 1e-9 relative |
| C2 | R1 | negative | `.temp -300` | exit 1, `E0510 temperature below absolute zero: -300` , no CSV |
| C3 | R1 | negative | two `.temp` lines | exit 1, `E0511 .temp given twice (line <a>, line <b>)` |
| C4 | R3 | positive | diode `is=1e-6`, 5 V reverse, at 25 and 100 °C, Rust test on the unrounded result; subtract GMIN·V (1e-12 S) from the current | ratio matches the formula ≤ 1e-9 |
| C5 | R3 | negative | checker fed ratio with `xti` ignored | rejected |
| C6 | R4 | positive | NMOS Id at 27 and 125 °C vs documented formula, GMIN·Vds (1e-12 S) subtracted, Rust test | ≤ 1e-9 relative |
| C7 | R4 | negative | same with temperature rule switched off in checker input | rejected |
| C8 | R5 | positive | part using `temp` in expression at `.temp 50` | value uses 50 |
| C9 | R6 | positive | `cargo test --workspace --release` | all pass, golden 73/73 unchanged |
| C10 | R6 | negative | `git diff origin/dev -- engine-golden` | empty |
| C11 | R7 | positive | docs | "Limits" no longer says temperature has no effect |
| C12 | R7 | negative | docs link test with broken link in temp copy | fails |
| C13 | R2 | negative | checker fed R with `tc2` ignored | rejected |
| C14 | R5 | negative | part using `temp` without `.temp` | value is 27, not 50 |

## Required tests

- all

## Done when

- All checks pass.
