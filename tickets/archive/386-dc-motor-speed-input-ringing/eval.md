# 386 - Bug: `torque_shaft` of `generic_motor_dc +speed_input` rings with `uic` - Eval

## Setup

`cargo build --release --locked`. Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the example, both methods | values of R1 |
| C2 | R1 | negative | the test against the part before the fix | the test fails |
| C3 | R2 | positive | linear ramp of `shaft_speed` | torque of the formula within 0.1 % |

## Required tests

- Tests of `generic_motor_dc`; its exception in the mechanical balance of 384 is removed.

## Done when

- All checks and required tests pass.
