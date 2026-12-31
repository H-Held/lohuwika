# 360 - Resistance and inductance of every trace in the simulation, switchable

- Status: in-progress
- Difficulty: expert (net tree from the layout, split of the schematic nets, no change when off)
- Task: INT-03
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/360-board-parasitics-r-l
- Merge into: dev
- Needs: none (049, 178 done)
- Related: 080 (reduction), 331 (`K`), 361, 362
- Decision: none
- Version impact: Y

## Goal

`.board` gives R and L only for a piece of copper with a `[[coil]]` entry. All other traces are
ideal, so overshoot at fast edges is too small. The user switches on trace R and L for chosen nets or the whole
board, without a config entry per trace.

## Requirements

- R1: `.board "<file>" parasitics=off|selected|full`, default `off`. `selected` takes the nets of a new config
  table `[parasitics] nets = [...]`, `full` all nets that are in the netlist and on the board.
- R2: `off` gives byte-identical results and output to today.
- R3: Each net becomes a tree between its pads: DC resistance and partial inductance per branch, from the
  raster of `dc` and the formulas of `peec::partial`. Parts connect to their own pad, not to one net node.
- R4: Chains without a branch become one R and one L before the run.
- R5: A table before the run: net, pads, R and L from pad to pad, included or ideal with the reason.
- R6: Schematic and board do not match (part or pad missing): that net stays ideal, one warning names net and pad.

## Edge cases and errors

- Net of the config is not on the board: `error E1550: parasitics: net '<net>' is not on the board`, exit 1.
- Copper zones: ideal in this ticket, the table says `zone, ideal`.
- Size limits of `coil` (E1484, E0901) apply per net.

## Affected areas

- `crates/lohuwika-layout/` (new module), `crates/lohuwika-spice/src/board.rs`, CLI, `docs/api/pcb-coils.md`,
  `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Coupling (362), capacitance (361), skin effect, automatic choice of nets (INT-07).

## Decisions and assumptions

- 2026-12-30: based on INT-03; `auto` left out because it needs INT-07 (assumed).
- 2026-12-30: code E1550 free on 2026-12-30 (assumed).
