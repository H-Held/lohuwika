# 380 - Bug: `create_part` makes QFN footprints with pads that touch, and other wrong inputs

- Status: in-progress
- Difficulty: medium (geometry of the packages)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#379)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/380-create-part-errors
- Merge into: dev
- Needs: none
- Related: 114, 377, 379
- Decision: none
- Version impact: Z

## Goal

Errors of `create_part` (LoHuWiKa#114) and `run_erc` (LoHuWiKa#377), found by reading. `QFN-24_3x3mm_P0.4mm` gets pads that overlap at the corners: a short circuit on the board.

## Requirements

- R1: Every known package keeps 0.15 mm between all pads. The heel of a corner pad gets shorter for it.
- R2: A QFN or QFP that is not square is refused with E1433: its name does not say how many pins are on which side.
- R3: A drill is smaller than the shorter side of its pad. A `circle` has one diameter.
- R4: E1434 also counts for `data.fuse.curve[].source`.
- R5: Only calculated pads are called "IPC-7351 level B" in the footprint file.
- R6: An id with more than 100 characters works without `package`.
- R7: A symbol library that is a link stays a link.
- R8: `run_erc` does not speak of "the image" when a sheet cannot be read.
- R9: Too many pins or pads are refused before they are compared with each other.
- R10: `docs/api/mcp.md` lists all package names, the texts of the errors, and what `files` holds.
- Positive and negative test for every requirement that changes the program.

## Edge cases and errors

- See the requirements. A finding that cannot be shown: say so in `SUMMARY.md`.

## Affected areas

- `crates/lohuwika-mcp/src/create_part/`, `schematic.rs`, `lib.rs`, tests, `docs/api/mcp.md`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 379.

## Decisions and assumptions

- 2026-12-31: created by cleanup 379. Report: `docs/reviews/2026-12-31-379-cleanup.md` (on `dev` when 379 is merged).
