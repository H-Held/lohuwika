# 286 - Bug: `-o` replaces the measurement file of a `.stim` line - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `-o`, `--live file:`, `--report` with the measurement file | exit 2, exact text, file unchanged |
| C2 | R2 | negative | `.stim` in an included file in another folder; `-o <dir>/` with `1.csv` | exit 2, file unchanged |
| C3 | R1 | positive | another output file | exit 0, measurement unchanged |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
