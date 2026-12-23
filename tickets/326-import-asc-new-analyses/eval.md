# 326 - Bug: `import asc` turns `.noise` and other known lines into comments - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | sheet with `.noise` | the netlist runs and gives the noise table |
| C2 | R2 | negative | a directive that `run` does not know | comment, exact text |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
