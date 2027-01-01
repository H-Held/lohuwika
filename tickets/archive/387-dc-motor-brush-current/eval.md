# 387 - Bug: pin currents of `generic_motor_dc +brush_drop` differ by up to 0.4 % - Eval

## Setup

`cargo build --release --locked`. Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `+brush_drop`, `l_winding=100`, `.probe` of both pin currents | difference within R1 |
| C2 | R1 | negative | the test against the part before the fix | the test fails |
| C3 | R2 | positive | reference test `brush_drop` | passes unchanged |

## Required tests

- Tests of `generic_motor_dc`.

## Done when

- All checks and required tests pass.
