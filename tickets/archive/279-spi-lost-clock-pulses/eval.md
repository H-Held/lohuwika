# 279 - Power monitor with SPI: clock pulses inside of one step are lost - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | netlist of the goal, three `.tran` lines, `SIN` and B source | `0x2291` six times |
| C2 | R2 | negative | a pulse that is still missed (if there is such a case) | exact notice on standard error |
| C3 | R4 | negative | golden tests and all tests of 099 and 229 | unchanged, same bits |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
