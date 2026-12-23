# 219 - Pin currents in the netlist - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | `cargo test -p lohuwika-cli --release --test pin_current same_as_zero_volt_source` | ≤ 1e-9 relative + 1e-12 A at all points |
| C2 | R1 | negative | `i(xnone.p)` | exit 1, `E0520 unknown instance in i(): xnone` |
| C3 | R1 | negative | `i(x1.nopin)` | exit 1, `E0521 instance x1 has no pin nopin` |
| C4 | R2 | positive | `.meas tran m max i(x1.p)` and `.check m max=1` | value printed, exit 0 |
| C5 | R2 | negative | same with `.check m max=1e-6` | exit 3, check line names `m` |
| C6 | R3 | positive | run with and without probe | all other columns same bytes |
| C7 | R4 | positive | `... --test pin_current kcl_per_instance` (instance without inner node `0`) | \|Σ\| ≤ 1e-12 A + 1e-9 · largest \|pin current\| |
| C8 | R4 | negative | checker fed one flipped pin current | rejected |
| C9 | edge | positive | `i(x1.x2.p)` nested | equals 0 V source method |
| C10 | R5 | positive | docs | `i(<instance>.<pin>)` documented |
| C11 | R5 | negative | docs link test with broken link in temp copy | fails |
| C12 | R3 | negative | checker fed probe value × 1.001 | rejected |

## Required tests

- All fast tests.

## Done when

- All checks pass.
