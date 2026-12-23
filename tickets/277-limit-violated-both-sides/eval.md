# 277 - Limit violated on both sides: time and value do not belong together - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | data from 0 V to 4 V, `.dc V1 -1 6 1` and a ramp from -1 V to 6 V | first at 5 V, or the time of 4 V |
| C2 | R2 | positive | `.dc V1 0 6 1` | message as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
