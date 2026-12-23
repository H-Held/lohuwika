# 232 - Stepper motor: signals, detent torque, step loss

- Status: in-progress
- Difficulty: medium (extends an existing part; analytic checks)
- Task: LIB-05
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/232-motor-stepper-signals
- Merge into: dev
- Needs: 014 (common motor rules and test setup on `dev`)
- Related: 013 (fits this part), 231
- Decision: none
- Version impact: Y

## Goal

The existing stepper part gets probes for angle, steps, torque and power, a
detent torque, and shows lost steps under overload.

## Requirements

Split from 014 on 2026-12-21. Numbers of requirements and checks as in 014.
Common rules: R1 to R3 of 014 (generic ids, adjustable parameters, `load_torque` drive), R4 (probes) and R5 (energy closure) hold here too.

- R14: Existing model extended with signals `angle`, `angle_deg`, `speed`,
  `steps` (= `angle` / full-step angle), `torque_el`, `torque_load`, `i_a`, `i_b`,
  `p_el`, `p_mech`, `p_loss_cu`, and feature `detent` (parameter `t_detent`,
  N*m, default 0.01; torque `-t_detent * sin(4 * N_r * angle)`). Existing
  tests pass unchanged.
- R15: Reference: static torque `k_m * I * sin(N_r * angle_err)`, `N_r` =
  `steps_per_rev` / 4; after 20 full steps driven by ideal currents the angle
  is `20 * 360 / steps_per_rev` degrees.

## Edge cases and errors

- `steps_per_rev` 0: E0202. No new codes.

## Affected areas

- `library/parts/loads/generic_motor_stepper.toml` (extend; keep old tests), `CHANGELOG.md`, `docs/TASKS.md` row LIB-05.

## Out of scope

- Driver chips, microstepping current control.

## Decisions and assumptions

- 2026-12-21: split from 014 (Henry: his AI decides which tickets to split).
