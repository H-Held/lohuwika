# 299 - Bug: `--shoot` writes a wrong source current in the first row - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `pwm_rc.cir`, `--shoot 5e-5`: `i(vp)` in the first row against the row one period later | equal within the tolerance of the shooting |
| C2 | R2 | negative | the same check fed with the old value 1.86e-4 A | rejected; rows after the first equal the ones before the fix |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
