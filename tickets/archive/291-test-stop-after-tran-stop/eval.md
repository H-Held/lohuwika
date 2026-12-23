# 291 - Bug: `lohuwika test` with a longer `run.stop` keeps the `.tran` stop for some sources - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `telegraph`, `pulse`, `sin` without the optional values, noise; stop 3 to 10 times longer | same table as `run` with that `.tran` |
| C2 | R2 | positive | Shorter stop, other step | same table |
| C3 | R1 | negative | `.meas` window outside of the new stop | the message of `run` with that `.tran` |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
