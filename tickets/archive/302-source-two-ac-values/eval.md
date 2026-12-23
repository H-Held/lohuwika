# 302 - Bug: `V1 a 0 ac 1 ac 2` adds both values - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `V1 a 0 ac 1 ac 2`, `R1 a 0 1k`, `.ac lin 1 1 1`, `--ac-format ri` | `re(a)` = 2 |
| C2 | R1 | negative | `ac 1 ac` with a wrong second value | the exact error for the wrong value |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
