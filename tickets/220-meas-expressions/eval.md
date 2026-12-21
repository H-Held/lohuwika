# 220 - `.meas` on expressions - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | RC circuit, `.meas tran e integ {v(a,b)*i(v1)}`; Rust test compares with its own trapezoid over the samples of `SimResult` | ≤ 1e-12 relative |
| C2 | R1 | negative | `.meas tran m max {v(nonode)*2}` | `E1000` unknown signal naming `v(nonode)`, exit 1 |
| C3 | edge | negative | `.meas tran m max {1/v(gnd0)}` with v = 0 V | exit 1, `E0530 .meas m: division by zero at t=0` |
| C4 | edge | negative | `.meas tran m max {v(a)*}` | existing expression error with column |
| C5 | R1 | positive | each of `max min avg rms pp find` with `{2*v(a)}` | = 2 × plain result |
| C6 | R3 | positive | `cargo test -p lohuwika-cli --release --test measure` | all old tests pass, same output |
| C7 | R4 | positive | docs | example present |
| C8 | R4 | negative | docs link test with broken link in temp copy | fails |
| C9 | R2 | negative | checker fed integral of v·i with one sample dropped | rejected |
| C10 | R3 | negative | old `.meas` line with `{` but no `}` | existing syntax error, not silently read as plain signal |

## Required tests

- All fast tests.

## Done when

- All checks pass.
