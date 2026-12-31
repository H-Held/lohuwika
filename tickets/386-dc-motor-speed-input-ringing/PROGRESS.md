# 386 - Progress

- 2026-12-31: Example seen: +-15812.5 N m until the end; `method=gear` right from the second step. `generic_motor_bldc_3ph` rings too (244 rows above 5 N m). The only other capacitor at a voltage source is `Cturn` of the same machine: it starts at 0 V without a jump.
- 2026-12-31: Tried and dropped: a second node that keeps `Cinertia` without voltage, with `inertia * ddt(shaft_speed)`: `ddt()` is integrated as a charge and rings the same way.
- 2026-12-31: Model, not integration method: `Bspeed` compares the time with 1 ns. That is a breakpoint, after which the solver starts with backward Euler and forgets the old torque. No change of the solver, so no other circuit changes.
- 2026-12-31: `generator::` and `motors::` 63 passed. With the old parts 3 of them fail.

The size and the sign of the torque in the one step of the jump depend on the step size and mean nothing.

## Test changes

- TC-386-1: `dc_motor_rules` checks the mechanical energy with `speed_input` too.
