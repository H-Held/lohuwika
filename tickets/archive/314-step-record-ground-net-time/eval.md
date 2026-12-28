# 314 - Bug: `.step --record pre-post` writes the time for a net that a part shorts to ground - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `.step` of the motor, `pre-post`, `all`, `on-fail` | `v(x1.t_rise)` is 0 in every row; all other columns equal between the modes |
| C2 | R1 | negative | the same with the old code | the test fails: 0.002 instead of 0 |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
