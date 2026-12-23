# 271 - An output option can overwrite the netlist - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `-o` and `--live file:` with the netlist; both with one file | exit code 2, exact text, netlist unchanged |
| C2 | R2 | negative | `./x.cir` against `x.cir` | as above |
| C3 | R1 | positive | different files | written as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
