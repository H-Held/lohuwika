# 275 - `asin` and `acos` in part files stop the run at 1 and -1 - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | load branch `asin(V(p, n))*1m` and `acos` at exactly 1 V and -1 V | run ends with the right current |
| C2 | R1 | negative | `asin(min(V(p, n), 1))`, ramp to 2 V | run ends |
| C3 | R2 | positive | 0, 0.5, 0.999 | value within 1e-9 |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
