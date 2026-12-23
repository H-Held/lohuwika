# 287 - Bug: `generic_inductor_coupled` ignores `coupling` in a netlist - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | 1 V sine at winding 1, winding 2 open or with 1 kOhm | V(b) has the amplitude and sign of the formula with k = -0.6, within 1 % |
| C2 | R1 | positive | The same as `Circuit::coupled_inductors` in Rust; feature `dcr` off; two instances; in a subcircuit | same result; no coupling between instances |
| C3 | R3 | negative | Part with `coupling`, model with one inductor | exact code, text, file and line; exit 1 |
| C4 | R2 | positive | `lohuwika-libcheck validate library` | exit 0; all other parts give the same results |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
