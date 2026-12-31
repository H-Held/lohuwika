# 385 - Bug: `generic_led_strip` feeds in power when `v_nominal` is below `v_knee`

- Status: in-progress
- Difficulty: easy (one part file, one limit)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/385-led-strip-nominal-below-knee
- Merge into: dev
- Needs: none
- Related: 384
- Decision: none
- Version impact: Z

## Goal

`v_nominal` below `v_knee` is accepted, and the current gets the wrong sign. Example: `V1 a 0 12`, `X1 a 0 generic_led_strip v_nominal=1` gives i = -0.456 A and p_total = -5.48 W. `v_nominal` = `v_knee` divides by 0.

## Requirements

- R1: `v_nominal` not above `v_knee` is refused before the run, with the error of a `[[limits]]` entry that names both parameters.
- R2: All accepted values give the same output as before.

## Edge cases and errors

- `v_nominal` = `v_knee`: refused.

## Affected areas

- `library/parts/loads/generic_led_strip.toml`, its tests.

## Out of scope

- Other light sources.

## Decisions and assumptions

- 2026-12-31: found by the test rebuild LoHuWiKa#384. Not fixed there, because a fix changes behaviour.
- 2026-12-31: The limit is the assumed solution: the strip has no meaning below its knee.
