# 310 - Bug: `generic_servo_hobby` accepts `angle_start` above `angle_range`

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/310-servo-angle-start-range
- Merge into: dev
- Needs: none
- Related: 233, 304
- Decision: none
- Version impact: Z

## Goal

`generic_servo_hobby angle_start=300` with `angle_range` 180 runs and starts at 300 degrees, exit 0. Other values that do not
fit each other are E1472.

## Requirements

- R1: `angle_start` above `angle_range` is E1472 as for the other pairs of this part.

## Edge cases and errors

- `angle_start` equal to `angle_range` is allowed.

## Affected areas

- `library/parts/actuators/generic_servo_hobby.toml`, `docs/parts/servo.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B11 of the cleanup 304. Exact inputs: `docs/reviews/2026-12-23-304-cleanup.md`.
