# 405 - `layout dc` and `coil`: width of a track on a coarse grid

- Status: draft
- Difficulty: medium
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bugs get their own ticket)
- Locked by: none
- Base: dev
- Branch: ticket/405-dc-track-width-on-grid
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#036, #178, #360
- Decision: none
- Version impact: Z

## Goal

The resistance of a track follows its drawn width, also when the grid does not fit it. Today a track is as wide as the cells whose centre it covers: 0.5 mm on the default
grid of 0.1 mm becomes 6 cells, 17 % too little resistance. The voltage drops of the tool `dc` and the resistance of `coil` have this error. For `coil` docs/api/layout.md names it as a limit ("Grid"), the runs give no warning.

## Requirements

- R1: Resistance of a straight track in `dc` and `coil` within 2 % of the drawn width, for widths from 0.2 mm on the default grid, also at 45 degrees.
- R2: Heat and current density use the same width.
- R3: The docs say what is corrected.

## Edge cases and errors

- Pads and zones keep their cells.
- A track narrower than a cell.

## Affected areas

- `crates/lohuwika-layout/src/dc/`, `coil/`, `docs/api/layout.md`.

## Out of scope

- `thermal`, `hf` and `field`, if they do not use the same raster: check it.

## Decisions and assumptions

- 2026-12-31: found in #360. `parasitics/width.rs` has a correction (at most 0.5 % off for 4 widths and 3 directions); use it, no second one.
- 2026-12-31: draft, because the limit is documented: Henry says whether the correction is wanted.
- 2026-12-31: expected values of tests and golden files of `dc` can change. That is a test change with evidence, or a decision of Henry (docs/TESTING.md).
