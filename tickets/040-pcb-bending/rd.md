# 040 - PCB bending from screws and connector force (late, draft)

- Status: draft
- Difficulty: expert (plate mechanics, FEM, material data, risk rating for parts)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/040-pcb-bending
- Merge into: dev
- Needs: LoHuWiKa#032: board reader
- Related: LoHuWiKa#037 (thermal expansion, part of this ticket)
- Decision: none
- Version impact: Y

## Goal

Screw the board down, plug a connector in: the board bends. Strain near
ceramic capacitors (MLCC) can crack them now or later. Tool shows strain per
part and warns. Henry: very late ticket.

## Requirements (draft, to refine before `ready`)

- R1: Plate model (Kirchhoff or Mindlin) of the board outline, FR4 modulus and
  thickness from config (defaults to be chosen with source).
- R2: Loads: screw holes as fixed points or with preload, connector insertion
  force (N) at footprint, optional board not flat (warp).
- R3: Output: deflection map, surface strain (µε) at each part position,
  list of parts above a strain limit per part type (limits to be chosen with
  source).
- R4: Accuracy test against analytic plate cases (simply supported plate,
  centre load).

## Open before `ready`

- Strain limits per part type and their sources.
- Which loads first (screws only, or also connector).
- Thermal expansion with LoHuWiKa#037: yes, part of this ticket (Henry, 2026-12-21).

## Edge cases and errors

- To be defined. Range E0930 to E0939.

## Affected areas

- `crates/lohuwika-layout/` (module `mechanics`), `docs/api/layout.md`.

## Out of scope

- Vibration, fatigue over cycles, solder joint models.

## Decisions and assumptions

- 2026-12-08: Henry: wanted, but as a very late ticket.
- 2026-12-21: Henry: thermal expansion belongs to strain. All strain topics (screws, connector, thermal expansion with LoHuWiKa#037) later, together in this ticket.
