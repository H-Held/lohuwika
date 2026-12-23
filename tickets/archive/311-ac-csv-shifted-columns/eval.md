# 311 - Bug: `.ac` table shifts its columns when a part shorts a net to ground - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the motor and the battery, all formats | equal number of names and values in every row; a signal behind the net has the value of a run with `--save` of only that signal |
| C2 | R2 | negative | `.meas ac` and `--save` of a signal behind the net and of the net itself | the right value, 0 for the net; a wrong name still gives the exact error of before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
