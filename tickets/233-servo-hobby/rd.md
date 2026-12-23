# 233 - Hobby servo

- Status: in-progress
- Difficulty: hard (pulse decoding with 1 ns edges, position loop, stall)
- Task: LIB-05
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/233-servo-hobby
- Merge into: dev
- Needs: 229 (state machines on `dev`), 012 (drives on `dev`)
- Related: 013 (fits this part), 015, 014
- Decision: none
- Version impact: Y

## Goal

Hobby servo as a generic part: pulse width gives the angle, supply current
follows motion and stall.

## Requirements

Split from 015 on 2026-12-21. Numbers of requirements and checks as in 015.
Common rules R1 to R3 of 015 (generic ids, adjustable parameters, probes) hold here too.

- R4: Parameters: `pulse_min` (1 ms), `pulse_max` (2 ms), `angle_range` (180 deg),
  `speed_max` (deg/s, 300), `kp` (1/s, 20), `deadband` (deg, 0.5), `t_stall` (N*m,
  0.2), `inertia`, `i_idle` (10 mA), `i_move_max` (500 mA at full speed), `i_stall`
  (1 A at `t_stall`), `pulse_valid_min` (0.5 ms), `pulse_valid_max` (2.5 ms),
  `v_min_operate` (4 V).
- R5: Width of each `sig` pulse (rising to falling edge, threshold 1.6 V hysteresis
  1.4 / 1.8 V) gives the target angle
  `(w - pulse_min) / (pulse_max - pulse_min) * angle_range`, clamped to
  `[0, angle_range]`. Pulses outside `[pulse_valid_min, pulse_valid_max]` are
  ignored (`pulse_valid` = 0, target unchanged). Below `v_min_operate` the
  servo does not move.
- R6: Motion: `speed = clamp(kp * error, +-speed_max)`, no motion inside
  `deadband`. Drive `load_torque` (N*m, default 0, +-5): when it exceeds `t_stall`
  the angle leaves the target (state stalled).
- R7: Supply current: `i_idle` plus moving share `i_move_max * |speed| / speed_max`
  plus stall share `i_stall * min(1, |torque| / t_stall)`.
- R8: Signals: `pulse_width`, `pulse_valid`, `angle_target`, `angle`, `speed`, `error`
  (deg, rad where noted in file), `torque`, `state` (0 holding, 1 moving, 2 stalled,
  3 unpowered), `i_supply`, `p_supply`.

## Edge cases and errors

- Pulse of 0.2 ms: ignored, `pulse_valid` 0. No new codes.

## Affected areas

- `library/parts/actuators/` (new part), `library/docs/CATALOG_PLAN.md`, `CHANGELOG.md`, `docs/TASKS.md` row LIB-05.

## Out of scope

- DC motor and gearbox inside the servo.

## Decisions and assumptions

- 2026-12-21: split from 015 (Henry: his AI decides which tickets to split).
- 2026-12-03: servo position loop is a first-order rate-limited model, not a full DC-motor plus gearbox (assumed; fits typical measurable data: travel time, stall current).
- 2026-12-21: C11: speed is proportional below 15 deg error (`kp` 20/s), so the full travel takes 0.72 s; 90 % lies in the rate-limited part.
