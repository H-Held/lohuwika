# 362 - Magnetic coupling between copper parts of the board

- Status: in-progress
- Difficulty: hard (mutual partial inductance exists, passivity of many `K`)
- Task: INT-04 (rest)
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/362-board-coil-coupling
- Merge into: dev
- Needs: 331 (`K` elements)
- Related: 178, 080, 360
- Decision: none
- Version impact: Y

## Goal

Coils of `.board` do not see each other. Antennas, coil pairs and neighbouring power loops need the mutual inductance.

## Requirements

- R1: The mutual inductance of every pair of used coils of one `.board` goes into the simulation as a coupling
  factor, with the sign from the direction `from` to `to`.
- R2: Switch `coupling=off|on` on the `.board` line, default `off`; `off` keeps today's results byte-identical.
- R3: Two coaxial square coils on two layers agree with the sum of the closed formulas within 2 %.
- R4: The inductance matrix is positive definite. Pairs with |k| below 1e-4 may only be left out when it stays so.

## Edge cases and errors

- Matrix not positive definite: `error E1552: coupling of the coils is not physical (smallest eigenvalue <x> H)`, exit 1.
- A typed inductance (`L1 a b 4.7u coil=ant`) keeps the coupling factor k, not M. One notice says it.

## Affected areas

- `crates/lohuwika-layout/src/coil/`, `crates/lohuwika-spice/src/board.rs`, docs, `CHANGELOG.md`.

## Out of scope

- Eddy currents in planes, skin and proximity effect.

## Decisions and assumptions

- 2026-12-30: uses `peec::partial` like 178, no second set of formulas.
- 2026-12-30: code E1552 free on 2026-12-30 (assumed).
