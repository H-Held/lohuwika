# 361 - Capacitance of copper in the simulation - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | trace over a plane, `plane` | C to the plane in the netlist |
| C2 | R1 | negative | `off` | results byte-identical to 360 alone |
| C3 | R2 | positive | permittivity of the stack-up doubled | C grows as in the formula, within 5 % |
| C4 | R2 | negative | board without stack-up | exit 1, E1551 names the missing value |
| C5 | R3 | positive | microstrip and stripline, 3 widths each | within 5 % of the formula |
| C6 | R3 | negative | checker fed C x 1.1 | rejected |
| C7 | R4 | positive | two parallel traces, 3 gaps | within 10 % of the stored solution |
| C8 | R4 | negative | two traces at a right angle | no coupling along the length |
| C9 | R5 | positive | trace over a slot in the plane | table names the part without plane |
| C10 | R5 | negative | trace over a full plane | not named |

## Required tests

- new test file of this ticket in `crates/lohuwika-cli/tests/`, all tests of `lohuwika-layout`

## Done when

- All checks and required tests pass.
