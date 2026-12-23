# 318 - Bug: a `[[limits]]` value that is NaN never violates the limit - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | the limit of the report | exact message, exit code 3 |
| C2 | R2 | positive | `sqrt(V(p, n))` below its limit | exit 0, no message |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
