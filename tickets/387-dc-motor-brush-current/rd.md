# 387 - Bug: pin currents of `generic_motor_dc +brush_drop` differ by up to 0.4 %

- Status: in-progress
- Difficulty: medium (steep curve, tolerance of the solver)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/387-dc-motor-brush-current
- Merge into: dev
- Needs: none
- Related: 384, 386
- Decision: none
- Version impact: Z

## Goal

The current out of pin b must equal the current into pin a. With `brush_drop` and `l_winding=100` it does not: 0.21077 A and 0.21163 A, difference 8.6e-4 A. `Bbrush` has a slope of 1 MS, so 1 nV of solver tolerance is 1 mA.

## Requirements

- R1: The two pin currents differ by at most 1e-6 of the current, or 1 nA if that is more, at all limits of the parameters.
- R2: The speed of the reference test `brush_drop` stays within its limits.

## Edge cases and errors

- Current near 0, below `v_brush`: no current flows, as today.

## Affected areas

- `library/parts/loads/generic_motor_dc.toml`, its tests.

## Out of scope

- Tolerances of the solver.

## Decisions and assumptions

- 2026-12-31: found by the test rebuild LoHuWiKa#384. Not fixed there, because a fix changes behaviour.
- 2026-12-31: Seen in one run of the rebuild, not reproduced a second time. Start with a run that shows it.
