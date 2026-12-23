# 282 - Protocol: a negative integer is refused where a float is expected - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `analog` with `volts` -1 in JSON and CBOR | accepted, same as -1.0 |
| C2 | R2 | negative | `t` with -1 | `P0004` as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
