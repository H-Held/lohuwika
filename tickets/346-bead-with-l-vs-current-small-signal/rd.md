# 346 - Bug: `.ac`, `.loop` and `.noise` drop `l_vs_current` of a part with bead tables without a message

- Status: in-progress
- Difficulty: medium (small-signal plan of beads)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/346-bead-with-l-vs-current-small-signal
- Merge into: dev
- Needs: none
- Related: 316, 329
- Decision: none
- Version impact: Z

## Goal

A part with both `l_vs_current` and bead tables: in `.ac`, `.loop` and `.noise` the inductance is the plain value (`d.v`), the notice of `l_vs_current` is dropped, and no warning says so. `.pz` uses the curve. 316 R3 says "never a silent constant value". `library/SPEC.md` (near line 1054) names the limit, the program does not. Found by reading in cleanup 329 (finding 316-1). Confirm with a test first.

## Requirements

- R1: such a part in `.ac`, `.loop` or `.noise` gives a warning that names the part and says that `l_vs_current` is not used, or the analyses use the curve as `.pz` does (decide and record).
- R2: a part with only one of the two tables: output unchanged.
- Positive and negative test for every requirement.

## Edge cases and errors

- No library part has both tables today: the test uses a test library.

## Affected areas

- `crates/lohuwika-spice/src/parts/expand.rs`, `crates/lohuwika-core/src/sim/circuit/ac.rs`, `crates/lohuwika-cli/tests/inductor_tables.rs`, `library/SPEC.md`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
