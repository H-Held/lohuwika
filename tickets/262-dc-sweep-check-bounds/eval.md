# 262 - `.dc` with a parameter: bound of a `.check` and equal names - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `.param rv=5k`, `.check m max={rv/1000}`, sweep up and down | bound 5 in both |
| C2 | R2 | positive | `.dc V1 0 1 1 param v1 1 2 1` | 4 points |
| C3 | R2 | negative | `.dc V1 0 1 1 V1 0 1 1` | error `given twice` |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
