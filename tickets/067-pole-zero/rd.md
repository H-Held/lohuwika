# 067 - Pole-zero analysis `.pz`

- Status: in-progress
- Difficulty: expert (generalised eigenvalue problem, numerics of near-cancelling roots)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/067-pole-zero
- Merge into: dev
- Needs: 065 (small-signal stamps on `dev`)
- Related: 054
- Decision: none
- Version impact: Y

## Goal

Stability of linear circuits: poles and zeros. Loop gain and margins: 239.

## Requirements

- R1: `.pz <in+> <in-> <out+> <out-> vol|cur pol|zer|pz`.
- R2: Poles and zeros as CSV `kind,real_hz,imag_hz` (rad/s / 2π), sorted.
- R4: Docs `docs/api/pole-zero.md` with method and limits.

## Edge cases and errors

- Circuit too large for dense eigen solve (> 2000 nodes): `error E1180: .pz: <n> nodes, limit 2000`, exit 1.
- Unknown node: `error E1181: .pz: unknown node '<n>'`, exit 1.

## Affected areas

- `crates/lohuwika-math/` (eigen solver), `crates/lohuwika-core/`, CLI, docs, `CHANGELOG.md`.

## Out of scope

- Symbolic transfer functions. Loop gain (239).

## Decisions and assumptions

- 2026-12-21: split (Henry: his AI decides which tickets to split). Loop gain: 239. Reason: other method (AC solver, no eigenvalues), useful on its own.
- 2026-12-21: error range E1180 to E1189. Codes moved from E1074 (taken by `--record none`) and E1076 (197).
- 2026-12-09: Dense QZ algorithm, limit 2000 nodes (assumed).
