# 316 - Bug: `l_vs_current` and the bead tables of a part have no effect in a netlist - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the gapped ferrite of the report | 5.858 A within the tolerance of the solver, against the flux by hand |
| C2 | R2 | positive | the bead of the report at 0 A and 3 A | table values |
| C3 | R3 | negative | an analysis without support | exact warning |
| C4 | R4 | positive | all other library parts | same bytes |
| C5 | R1 | negative | the same table made constant | the 5 A of before: the test sees the difference |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
