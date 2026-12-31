# 386 - Bug: `torque_shaft` of `generic_motor_dc +speed_input` rings with `uic`

- Status: in-progress
- Difficulty: medium (choice between model and integration method)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/386-dc-motor-speed-input-ringing
- Merge into: dev
- Needs: none
- Related: 384
- Decision: none
- Version impact: Z

## Goal

A shaft speed that jumps at t = 0 makes `torque_shaft` and `p_shaft` ring without damping (trapezoidal method). Example: `V1 a 0 12`, `X1 a 0 generic_motor_dc +speed_input`, `.stim X1 shaft_speed constant 100`, `.tran 1m 20m uic`: +-15812.5 N m and +-1.58 MW until the end. Right: -0.0549 N m and -5.49 W, as without `uic` and as with `method=gear` from the second step. Voltage, current and electrical power are right.

## Requirements

- R1: After the first step the example gives -0.0549 N m and -5.49 W, within 1 %, with the trapezoidal method and with `method=gear`.
- R2: A speed ramp still gives the torque of the inertia, J * d(speed)/dt.

## Edge cases and errors

- A jump during the run: at most one step with the large torque, no ringing after it.

## Affected areas

- `library/parts/loads/generic_motor_dc.toml`, its tests.

## Out of scope

- The trapezoidal method of other circuits.

## Decisions and assumptions

- 2026-12-31: found by the test rebuild LoHuWiKa#384. Not fixed there, because a fix changes behaviour.
- 2026-12-31: Reason: `Bspeed` forces the voltage of `Cinertia`, and the trapezoidal rule rings on a jump. Other parts with a forced speed may have the same problem: check them.
