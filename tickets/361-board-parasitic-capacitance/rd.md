# 361 - Capacitance of copper in the simulation

- Status: in-progress
- Difficulty: expert (field solution per cross-section, limits of the model)
- Task: INT-04 (rest)
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/361-board-parasitic-capacitance
- Merge into: dev
- Needs: none (360 merged 2026-12-31)
- Related: 049, 080
- Decision: none
- Version impact: Y

## Goal

`hf` and `coil` have no capacitance. Ringing frequency and crosstalk need the capacitance of a trace to the plane
and between neighbouring traces.

## Requirements

- R1: `[parasitics] capacitance = off|plane|full`, default `off`. `plane`: every branch of 360 to the nearest
  plane. `full`: also between parallel traces on the same and on neighbouring layers.
- R2: Dielectric thickness and permittivity come from the stack-up of the board.
- R3: Microstrip and stripline agree with the closed formulas (Hammerstad and Jensen; Cohn) within 5 %.
- R4: Coupling capacitance of two parallel traces agrees within 10 % with an independent 2D field solution
  that is stored with its source.
- R5: Traces without a plane under them are named in the table, not computed as if there was one.

## Edge cases and errors

- No stack-up or no permittivity: `error E1551: capacitance needs the stack-up of the board: <what> is missing`, exit 1.
- Pairs below 1 fF are left out; the table gives their number (assumed limit).

## Affected areas

- `crates/lohuwika-layout/`, `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Full 3D capacitance, radiation (363).

## Decisions and assumptions

- 2026-12-30: 2D cross-section per branch, not a 3D solver: traces are long compared with their height (assumed).
- 2026-12-30: code E1551 free on 2026-12-30 (assumed).
