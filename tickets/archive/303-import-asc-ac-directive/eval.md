# 303 - Bug: `import asc` turns `.ac` into a comment - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | schematic with `!.ac dec 10 1 1Meg` | line in the netlist, `run` gives the sweep |
| C2 | R1 | negative | schematic with a directive that is still unsupported | the exact warning, line is a comment |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
