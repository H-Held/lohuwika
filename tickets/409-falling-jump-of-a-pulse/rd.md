# 409 - A jump at the end of a pulse has the value before it

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bugs get their own ticket)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/409-falling-jump-of-a-pulse
- Merge into: dev
- Needs: 406 merged (same files)
- Related: LoHuWiKa#401, #406
- Decision: none
- Version impact: Z

## Goal

A pulse without fall time has its low value from the time of the jump on. #401 did that for the start of a period only. Today `at(t)` at the time
`next_event` names gives `high` in about 40 % of the periods, because the remainder of the period is rounded.

Calculated 2026-12-31 with period 10 us, on 1 us, 500 periods: 196 wrong values (delay 0 and 1 ms, rise 0), 229 and 190 with rise 0.1 us.

## Requirements

- R1: `Waveform::at` at the event at the end of a pulse with `fall` 0 gives `low`, in every period.
- R2: The same for `wifi` of an interference source, if it has the fault: show it first.
- R3: One rule for both, and for the start of a period.

## Edge cases and errors

- `cycles` ends the pulses. Pulse as long as the period. Fall time above 0: unchanged, bit for bit.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/waveform.rs`, `interference.rs`.

## Out of scope

- Netlists: a fall time of 0 there becomes the time step.

## Decisions and assumptions

- 2026-12-31: found in the review of #406.
