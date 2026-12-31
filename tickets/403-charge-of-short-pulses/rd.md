# 403 - Method trap loses charge of very short pulses

- Status: in-progress
- Difficulty: medium (step control; golden files must stay)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bugs get their own ticket)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/403-charge-of-short-pulses
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#393, #400
- Decision: none
- Version impact: Z

## Goal

The error of the charge of a short pulse stays within the tolerance of the run. Steps shorter than a millionth of the largest step are
taken without a look at their error (`dt > max_step * 1e-6`), so a pulse that is shorter than that can be wrong by some percent, without a warning.

Measured with `lohuwika run`: `I1 0 q PWL(0 0 1 0 1.000000001 1k 1.000000002 1k 1.000000003 0)`, `C1 q 0 1u`, `R2 q 0 1e15`, `.tran 1 101`:
v(q) at the end is 1.8750 V, exact 2.0000 V (-6.3 %). With `method=gear` 2.0000 V. With other sources beside it, thus other steps, `trap` also gives 2.0000 V.

## Requirements

- R1: The charge of a pulse of a source is within `reltol` of the exact value, for `trap` and `gear`, whatever the largest step is.
- R2: Runs whose steps are all longer than `max_step * 1e-6` keep their bytes.

## Edge cases and errors

- A circuit that does not converge at the smallest step still gives the error of today, no endless loop.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient.rs`, `compiled/run.rs`, `docs/api/transient.md`, test `t400_c1` of `linexact.rs` (its limit for `trap` gets smaller).

## Out of scope

- Fixed steps.

## Decisions and assumptions

- 2026-12-31: found while testing #400, same value on `6d909644`, so older. The cause (step without error control) is read from the code, not proven.
