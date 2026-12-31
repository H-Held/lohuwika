# 389 - Speed: `short_no_trip.cir` takes 28 s instead of 1 s

- Status: in-progress
- Difficulty: hard (step control of the compiled solver)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/389-short-on-line-slow
- Merge into: dev
- Needs: none
- Related: 011, 064, 085, 150, 170, 219, 364
- Decision: none
- Version impact: Z

## Goal

`crates/lohuwika-cli/tests/data/regress_170/short_no_trip.cir` took 1.1 s and 50 MB at 410a1b8d. Since fa9546b3 (batch of 085 with 011, 064, 150, 219; 2026-12-23) it takes 19 to 28 s and up to 1.8 GB.

The compiled solver stays in its mode for tiny steps (`time_loop` in `compiled/run.rs`): about 78 ps instead of 2 ns per step, 5.1 million steps up to 120 us. Then it stops with `Newton iteration failed`, and the general solver does the whole run in about 1 s.

## Requirements

- R1: The run takes at most 3 s and 200 MB on the machine that needs 28 s today (release build, median of 3).
- R2: The commit of the batch that made it slow is named, with a run before and after it.
- R3: The limits of `short_on_line.rs` stay unchanged and pass.
- R4: Speed of suite50: no circuit more than 5 % slower.

## Edge cases and errors

- The step control changes, so the output is not the same bytes everywhere. Golden data that would change needs Henry's decision.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/compiled/`.

## Out of scope

- Machine code for long runs (364).

## Decisions and assumptions

- 2026-12-31: found by the test rebuild LoHuWiKa#384. Not fixed there, because a fix changes behaviour.
