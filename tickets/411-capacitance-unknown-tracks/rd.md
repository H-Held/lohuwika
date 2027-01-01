# 411 - Capacitance: tracks that are not in the netlist do not shield

- Status: in-progress
- Difficulty: easy (two small places in `parasitics`)
- Task: none
- Requested by: dennisclaude1 (found in the review for LoHuWiKa#410)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/411-capacitance-unknown-tracks
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#361, LoHuWiKa#410
- Decision: none
- Version impact: Z

## Goal

With `[parasitics] capacitance = "full"` a track whose net is not in the netlist, or is a coil, is skipped as if it were air. Measured at
`bb2ee1be`: tracks A, X, B side by side (0.2 mm wide, 0.2 mm apart, 20 mm long, 0.2 mm over a plane, X unknown) give A to B 0.0348 pF, the
same as without X. With X as a grounded track it is 0. Planes without a node are already counted as copper at 0 V.

## Requirements

- R1: A track of another net that has no node in the netlist stands in the cross-section as copper at 0 V, on the own and on the neighbouring
  layers. It gets no capacitor. On the own layer it is the nearest one on its side and ends the view.
- R2: Boards on which all tracks are in the netlist: same bytes as before.
- R3: A piece of a track without an own cell on the grid belongs to the owner of the nearest cell within three cells. Today the search ends
  at the first square ring with a cell, and a cell of the next ring can be nearer (1.51 instead of 1.79 cells, calculated, no board shown).

## Edge cases and errors

- No new error or warning. A warning still names planes only.

## Affected areas

- `crates/lohuwika-layout/src/parasitics/capacitance.rs` (`beside`), `mod.rs` (`Owners::at`), `tests/capacitance.rs`, `docs/api/pcb-coils.md`.

## Out of scope

- Copper without any net; floating copper (it counts as 0 V, as planes do).

## Decisions and assumptions

- 2027-01-01: 0 V for a track without a node, as for planes (LoHuWiKa#361) (assumed).
