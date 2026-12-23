# 301 - Bug: `.ac` takes the start branch of `time > 0 ? ... : ...` in parts

- Status: in-progress
- Difficulty: hard
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/301-ac-time-start-branch
- Merge into: dev
- Needs: none
- Related: 065, 014, 016, 233, 237, 298
- Decision: none
- Version impact: Z

## Goal

`.ac` evaluates `time` as 0. Parts with `time > 0 ? <running> : <start>` stay in their start branch: the angle of
`generic_motor_dc` and the state of charge of the batteries stand still, the rotor of the wind turbine has speed 0. No message.

## Requirements

- R1: The small-signal model of these parts is the one of the running circuit, `time > 0`.
- R2: The operating point and transients keep their bits.
- R3: `docs/api/ac-analysis.md` says which value `time` has.

## Edge cases and errors

- Other uses of `time` in formulas, for example a ramp.
- Parts whose start branch sets a state: no singular matrix without a clear error.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/ac.rs`, perhaps `library/parts/`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B2 of the cleanup 298, inputs and numbers in its report `docs/reviews/2026-12-23-298-cleanup.md`, "How to show the bugs".
