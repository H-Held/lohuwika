# 221 - Power MOSFET model (VDMOS) - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | netlist with full VDMOS model, `.op` | exit 0 |
| C2 | R1 | negative | unknown parameter `foo=1` | existing model-parameter error naming `foo`, exit 1 |
| C3 | R2 | positive | `cargo test -p lohuwika-cli --release --test vdmos dc_curves` | ≤ 1e-6 relative vs ngspice CSV |
| C4 | R2 | negative | checker fed curve with kp × 1.01 | rejected |
| C5 | R3 | positive | `... vdmos gate_charge` | Qg within 2 % of ngspice |
| C6 | R3 | negative | `cgdmin = cgdmax` (linear) | plateau length differs > 10 % from nonlinear case |
| C7 | R4 | positive | reverse current through body diode | diode equation with thermal voltage 0.02585 V and GMIN term ≤ 1e-9 |
| C8 | R5 | positive | Vgs = 0, Vds = 48 V, Rust test on the unrounded result | Id − body diode reverse current − GMIN·48 V = `idss` within 1e-9 relative |
| C9 | R6 | positive | `... vdmos switching_80khz` | finishes, exit 0, time limit 10 s |
| C10 | edge | negative | `cgdmin=2n cgdmax=1n` | exit 1, `E0540 VDMOS <model>: cgdmin > cgdmax` |
| C11 | edge | negative | `kp=0` | exit 1, `E0541 VDMOS <model>: kp must be > 0` |
| C12 | R7 | positive | docs | VDMOS listed |
| C13 | R7 | negative | docs link test with broken link in temp copy | fails |
| C14 | R4 | negative | body diode with `is` × 10 in checker input | rejected |
| C15 | R5 | negative | `idss` = 0 | Id at Vgs = 0 is only body diode reverse current and GMIN·48 V |
| C16 | R6 | negative | check of C9 fed a result that ends before the `.tran` stop time | rejected |

## Required tests

- all

## Done when

- All checks pass.
