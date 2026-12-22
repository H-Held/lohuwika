# 011 - Loads and curves in the engine

- Status: in-progress
- Difficulty: hard (nonlinear loads in Newton, curves)
- Task: LIB-02
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/011-loads-state-machines-noise
- Merge into: dev
- Needs: none (010 done)
- Related: LoHuWiKa#008 (same transient loop), LoHuWiKa#012
- Decision: none
- Version impact: Y

## Goal

Parts of kind `load` without a state machine (fan, LED strip, custom load)
cannot run yet. After this ticket they run and pass their reference tests.
State machines: 229. Noise sources: 230.

## Requirements

- R1: Load branches ([SPEC.md](../../library/SPEC.md) section 10): `quantity`
  `current`, `resistance`, `power`; `mode` `fixed`, `curve`, `formula`
  (`state_machine`: 229). Current flows from the first node into the load.
- R2: `quantity = "power"`: `I = P / V` above `v_min`, resistor `v_min^2 / P`
  below (default `v_min` 0.5 V). Newton converges from a 0 V start.
- R6: Curves from CSV ([SPEC.md](../../library/SPEC.md) section 13) with the
  declared interpolation.
- R7: `lohuwika library-test` runs the reference tests of all `load` parts
  without a state machine; their `SKIP` lines and E0208 of LoHuWiKa#010 are
  gone. They pass, tolerances unchanged.
- R8: Branch values are columns `s(<instance>.<name>)`.

## Edge cases and errors

No new codes. Text format as in LoHuWiKa#010.

- Curve x not strictly increasing: existing E0092 with its text (`crates/lohuwika-libformat/src/csv.rs`).
- Curve file missing: existing E0090 with its text (`part/checker.rs`).
- Parts with a state machine (229) and noise sources (230) stay on the visible `SKIP` list until those tickets.

## Affected areas

- `crates/lohuwika-core/src/` new modules: loads, curves.
- `crates/lohuwika-cli/`: no new option; `library-test` extended.
- `CHANGELOG.md`, `docs/TASKS.md` row LIB-02.

## Out of scope

- State machines (229), noise sources (230), stimulus modes and measurement files (012).
- Field sources (LIB-07), new parts (014-017).
- Change of `SPEC.md` format.

## Decisions and assumptions

- 2026-12-21: split (Henry: his AI decides which tickets to split). State machines: 229. Noise: 230. Reason: noise is independent, and parts without a state machine no longer wait for the hardest piece.
- 2026-12-21: E0230, E0231, E0233 dropped: `library/SPEC.md` has E0092, E0101, E0090 for the same cases.
- 2026-12-03: `Needs` is 010 only; LIB-02 in TASKS.md says `LIB-01` too (same thing).
- 2026-12-21: C3 uses a PWL ramp: `.dc` is LoHuWiKa#064 and not needed here.
