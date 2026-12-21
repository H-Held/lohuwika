# 067 - Pole-zero analysis `.pz` and loop gain

- Status: blocked
- Difficulty: expert (generalised eigenvalue problem, numerics of near-cancelling roots)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/067-pole-zero
- Merge into: dev
- Needs: 065 (small-signal stamps on `dev`)
- Related: 054
- Decision: none
- Version impact: Y

## Goal

Stability of control loops and power supplies: poles, zeros, phase margin.

## Requirements

- R1: `.pz <in+> <in-> <out+> <out-> vol|cur pol|zer|pz`.
- R2: Poles and zeros as CSV `kind,real_hz,imag_hz` (rad/s / 2π), sorted.
- R3: Loop gain with `.loop <probe>` (probe element breaks the loop, Middlebrook
  method): CSV like `.ac`, plus phase margin and gain margin on stderr.
- R4: Docs `docs/api/pole-zero.md` with method and limits.

## Edge cases and errors

- Circuit too large for dense eigen solve (> 2000 nodes): `error E1180: .pz: <n> nodes, limit 2000`, exit 1.
- No crossing of 0 dB in loop gain: margins printed as `none`, exit 0.
- Unknown node: `error E1181: .pz: unknown node '<n>'`, exit 1.

## Affected areas

- `crates/lohuwika-math/` (eigen solver), `crates/lohuwika-core/`, CLI, docs, `CHANGELOG.md`.

## Out of scope

- Symbolic transfer functions.

## Decisions and assumptions

- 2026-12-21: error range E1180 to E1189. Codes moved from E1074 (taken by `--record none`) and E1076 (197).
- 2026-12-09: Dense QZ algorithm, limit 2000 nodes (assumed).
- 2026-12-21: C3 fixture made exact: |T| = 1 at w = p2/sqrt(3) gives K = 2·p2/3 and phase margin 90° - atan(1/sqrt(3)) = 60°.
