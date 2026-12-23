# 267 - `--record on-fail` does not keep `--max-ram` - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `--record on-fail --max-ram 8M --jobs 32`, all runs pass | fewer runs at once; the budget is never exceeded |
| C2 | R2 | positive | `on-fail` with failed runs, `--jobs 1` and `8` | same files and tables as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
