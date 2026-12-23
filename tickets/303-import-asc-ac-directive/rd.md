# 303 - Bug: `import asc` turns `.ac` into a comment

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/303-import-asc-ac-directive
- Merge into: dev
- Needs: none
- Related: 065, 072, 298
- Decision: none
- Version impact: Z

## Goal

`import asc` says `not supported by lohuwika: .ac ...` and writes the line as a comment. `lohuwika run` has `.ac` since 065.

## Requirements

- R1: `.ac` stays in the netlist, without a warning.
- R2: `.meas ac` too, as far as `run` reads it.
- R3: `docs/api/import-asc.md` follows.

## Edge cases and errors

- `ac` values of sources.

## Affected areas

- `crates/lohuwika-spice/src/asc/directive.rs`, `docs/api/import-asc.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B5 of the cleanup 298.
