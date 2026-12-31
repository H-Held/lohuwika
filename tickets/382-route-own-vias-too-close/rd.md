# 382 - Bug: `route` never solves two vias of one net that are too close

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/382-route-own-vias-too-close
- Merge into: dev
- Needs: none
- Related: 107, 108
- Decision: none
- Version impact: Z

## Goal

A net whose pads need vias near each other is routed when there is room.

Today: two pads of a net with a plane, 6 mm apart, `min_hole_to_hole` 6.1 mm. Each pad gets its via in the pad. The distance is counted as a
conflict after every pass, but the search does not know it. So all 60 passes give the same two vias, then the net is removed: `GND` unrouted,
exit 3.

## Requirements

- R1: The search of a net does not place a via closer than the hole to hole distance to a via that the net already has. The same place is allowed.
- R2: Boards without such a conflict get the same tracks as before.
- R3: No room: `no path to <pad>` or a conflict as before, exit 3.

## Affected areas

- `crates/lohuwika-route/src/router.rs`, `docs/api/route.md`, `CHANGELOG.md`.

## Out of scope

- Vias of the input board (they are in the static maps).

## Decisions and assumptions

- 2026-12-31: found while testing LoHuWiKa#108. `min_hole_to_hole` of real boards is about 0.25 mm; then the pads have to be very close.
