# 316 - Bug: `l_vs_current` and the bead tables of a part have no effect in a netlist

- Status: in-progress
- Difficulty: expert
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/316-inductor-tables-no-effect
- Merge into: dev
- Needs: none
- Related: 109, 287, 307, 313
- Decision: none
- Version impact: Z

## Goal

`l_vs_current` and the ferrite bead tables of `[inductor]` have no effect in `lohuwika run`, without a message, although
`library/SPEC.md` 13.4 and `docs/parts/inductors.md` say that the engine uses them. `generic_inductor_gapped_ferrite` at 1 V for
50 us gives 5 A instead of 5.858 A; `generic_ferrite_bead` has 112 Ohm at 3 A and 100 MHz instead of 4 Ohm.

## Requirements

- R1: The inductance of a part with `l_vs_current` follows the table, in `.tran`, `.ac` at the operating point, `.step`, `--shoot`, `library-test` and `lohuwika test`.
- R2: The bead tables count in the analyses for which SPEC and docs promise them.
- R3: What an analysis cannot do gives a warning per instance, never a silent constant value.
- R4: Parts without tables keep their results byte for byte.
- R5: The note above the last point of the table comes once, as SPEC 13.4 says.

## Edge cases and errors

- Negative currents: the table counts for the magnitude.
- `coupling` together with a table (287).
- A given `inductance` on the `X` line that does not fit the table: decide and document.
- Energy: flux is the integral of the table, no energy from nothing over a closed cycle.

## Affected areas

- `crates/lohuwika-spice/src/parts/expand.rs`, `build.rs`, core `inductor_types`, `docs/parts/inductors.md`, `library/SPEC.md`, tests with these parts.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B2 of the cleanup 313. Exact inputs and outputs: `docs/reviews/2026-12-23-313-cleanup.md`. If a fixed existing test expects the constant value, stop and propose the test change.
