# 388 - `generic_servo_hobby`: no warning when it gives more power than it takes - Eval

## Setup

`cargo build --release --locked`. Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | the example above | the message names the rule |
| C2 | R2 | positive | default values and all presets | no message, same bytes |

## Required tests

- Tests of `generic_servo_hobby`.

## Done when

- All checks and required tests pass.
