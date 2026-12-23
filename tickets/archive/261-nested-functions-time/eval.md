# 261 - Nested `round`, `asin`, `acos`, `atan2` in part files take exponential time - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `round` nested 100 times, `atan2` nested 50 times | result within 2 s |
| C2 | R2 | positive | existing expression tests | unchanged |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
