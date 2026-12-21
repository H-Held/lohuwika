# 217 - `generic_opamp` slew and output current - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | `lohuwika library-test library/ --part generic_opamp` (new reference test `+slew_limit`, 0.5 V/µs, 10 V step) | max slope ≤ 0.505 V/µs, ramp slope 0.49–0.51 V/µs |
| C2 | R2 | negative | same test circuit without `slew_limit` | slope > 5 V/µs (limit really comes from the feature) |
| C3 | R3 | positive | reference test `+current_limit`, `i_out_max = 50 mA`, supply ±15 V, 0 Ω load | \|I(out)\| ≤ 50.5 mA |
| C4 | R3 | negative | same without `current_limit` | \|I(out)\| > 200 mA |
| C5 | R4 | positive | `cargo test --workspace --release` and examples | unchanged CSV bytes for all old cases |
| C6 | edge | negative | `slew_rate = 0` in a temp copy, `lohuwika-libcheck check` | existing range error names `slew_rate`, exit code as today |
| C7 | R5 | positive | read part description | slew and output current no longer in "Not modelled" |
| C8 | R5 | negative | docs link test with broken link in temp copy | fails |
| C9 | R1 | negative | unknown parameter `slewrate` (typo) in temp copy, `lohuwika-libcheck check` | existing unknown-parameter error names `slewrate` |
| C10 | R4 | negative | byte compare of an old example CSV with a deliberately changed `gbw` in temp copy | difference detected (compare is not blind) |

## Required tests

- all

## Done when

- All checks pass.
