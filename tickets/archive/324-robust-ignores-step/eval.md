# 324 - Bug: `lohuwika robust` ignores `.step` without a message - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | netlist of B2 | never `pass` with exit code 0 |
| C2 | R1 | positive | the same without `.step` | as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
