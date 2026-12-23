# 305 - Bug: peak memory with `--max-ram` varies by 20 MiB, CI fails now and then - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R2 | positive | the command of the test 100 times each on 1, 2, 4 and 8 cores (`taskset`), machine under load | every peak below 64 MiB, table in `SUMMARY.md` |
| C2 | R2 | negative | the same check with a budget that holds all 8 results (`--max-ram 400M`) | peak above 64 MiB is found |
| C3 | R3 | positive | output with and without the budget | byte-identical |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
