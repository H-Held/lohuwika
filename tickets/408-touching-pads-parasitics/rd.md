# 408 - `parasitics`: touching pads of two parts stop the run

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bugs get their own ticket)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/408-touching-pads-parasitics
- Merge into: dev
- Needs: 406 merged (same files)
- Related: LoHuWiKa#360, #406
- Decision: none
- Version impact: Z

## Goal

A board on which the pads of two parts touch or overlap runs with `parasitics=`. Today the run ends with exit 1 and
`error: lN#1: inductor must be positive finite`.

Shown 2026-12-31: `I1` pad 0.5 x 0.5 mm at (5, 5), `R1` pad of the same size at (5.5, 5), both on net `N`, `parasitics=full`, grid 0.1 and 0.05 mm. Also with
the pads 0.45 mm apart, and with a third part on the same net when the first one is a touching pad. In another order of the parts the run is good.

## Requirements

- R1: Pads that touch or overlap: the run works. Two parts only: the net stays ideal with the reason `its pads touch each other`.
- R2: With further parts on the net, the others keep the resistance and inductance of their copper; the result does not depend on the order of the parts.
- R3: The tree of a net has no branch of 0 ohm or 0 H between two parts, and no resistance is lost by joining.

## Edge cases and errors

- Three pads in a row that touch. A pad that touches a track only.
- Resistances 0, 1 uOhm and 48 mOhm between three parts: `Tree::joined` leaves a branch of 0 ohm and loses 1 uOhm (calculated, not seen on a board).

## Affected areas

- `crates/lohuwika-layout/src/parasitics/`, `crates/lohuwika-spice/src/netlist/flatten.rs`, `docs/api/`.

## Out of scope

- Resistance of the solder between two pads.

## Decisions and assumptions

- 2026-12-31: found in the review of #406.
