# 090 - Layout `dc`: a via inside a pad joins the layers; count of cells with two nets

- Status: in-progress
- Difficulty: medium (paint order of groups, barrels)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 084)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/090-dc-via-in-pad
- Merge into: dev
- Needs: none
- Related: 084 (findings D1, D4), 036
- Decision: none
- Version impact: Y

## Goal

In `crates/lohuwika-layout/src/dc/mod.rs` the via lands are painted first and
the pads after them. A pad overwrites every cell of a via land on its layer,
so that land group has no cells and the barrel loop skips it: a via inside a
pad (via in pad, thermal vias) joins no layers. Example from cleanup 084:
`strip.kicad_pcb` with J2 and the strip on B.Cu and a via at (2.5, 5) inside
the F.Cu pad J1: `error E0900: no path from source 'in' to any sink`. The
same via at (6.5, 5) outside the pad solves.

Also the warning `<n> cells have copper of two nets` counts paint events, not
cells (`raster.rs` `set()`): a cell painted with three nets counts 2.

## Requirements

- R1: A via whose land lies inside a pad of the same net joins its layers:
  the example above solves, and its result equals the result with the via
  moved just outside the pad within 1 % (assumed tolerance).
- R2: Current through such a via is reported in `results.vias`.
- R3: The two-nets warning counts each cell at most once.

## Edge cases and errors

- Via inside a pad of another net: cells with two nets, warning as today.
- Thermal via array (4 vias in one pad): all 4 carry current.

## Affected areas

- `crates/lohuwika-layout/src/dc/mod.rs`, `crates/lohuwika-layout/src/dc/raster.rs`, new fixture via `make_fixtures.py`, `crates/lohuwika-layout/tests/dc*.rs`.

## Out of scope

- Solver, units, codes, JSON keys.

## Decisions and assumptions

- 2026-12-09: found by review in 084, reproduced by the reviewer; code path verified (pads paint after via lands).
- 2026-12-21: C6 compares the R1 results. Via position differs by ≤ 0.8 mm on a 200 mm strip = 0.4 % (assumed estimate); 4 vias across the width keep the spreading resistance small.
