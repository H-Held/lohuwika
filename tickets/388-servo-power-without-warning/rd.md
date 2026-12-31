# 388 - `generic_servo_hobby`: no warning when it gives more power than it takes

- Status: in-progress
- Difficulty: easy (one limit or warning)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/388-servo-power-without-warning
- Merge into: dev
- Needs: none
- Related: 310, 384
- Decision: none
- Version impact: Z

## Goal

The supply current does not depend on the mechanical power. The part file says: keep v * (i_move_max + i_stall) above t_stall * speed_max. Nothing checks it. Example: 5 V, `speed_max=1e4`, `load_torque` 0.1 N m, pulse 2 ms: p_supply 3.45 W, p_mech 6.28 W, p_loss -2.83 W.

## Requirements

- R1: Values that break the rule of the part file give a message before the run that names the rule.
- R2: The default values and all presets give no message and the same output as before.

## Edge cases and errors

- The rule needs the supply voltage. If a limit cannot use it: use `v_min_operate` or a warning during the run, and write the reason down (assumed).

## Affected areas

- `library/parts/actuators/generic_servo_hobby.toml`, its tests.

## Out of scope

- A servo model with an exact energy balance.

## Decisions and assumptions

- 2026-12-31: found by the test rebuild LoHuWiKa#384. Not fixed there, because a fix changes behaviour.
