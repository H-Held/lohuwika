# 401 - Value of a pulse without rise time at the start of a period

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bugs get their own ticket)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/401-jump-at-period-start
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#393, #399
- Decision: none
- Version impact: Z

## Goal

At the start of a period a pulse with `rise = 0` has the value after the jump. `Waveform::at` takes `(t - delay) % period`; the remainder can be
just below `period` because of rounding, then the value is that before the jump. `next_event` had the same rounding (LoHuWiKa#393).

Calculated with the same formula in double precision: `rise = 0`, `on` = 1 us, `fall = 0`, `period` = 10 us, up to 5 ms: about half of the period starts give
`low`. A `.cir` file cannot reach it, there a rise time of 0 becomes the step. The Rust interface can.

## Requirements

- R1: `at(t)` at a period start that `next_event` names gives the value after the jump, for every period and delay.
- R2: The same for the interference source `wifi` with `rise = 0`.

## Edge cases and errors

- A limited number of pulses: at the end of the last period the value is `low`.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/waveform.rs`, `interference.rs`.

## Out of scope

- The rise time of 0 in netlists.

## Decisions and assumptions

- 2026-12-31: found by cleanup 399 by calculation, not by a run. Repeat it with a unit test first. Whether `linexact` or a bench of a library reaches it is open.
- 2026-12-31: `active_pulse` and `eft_pulse_start` in `interference.rs` already handle this rounding.
