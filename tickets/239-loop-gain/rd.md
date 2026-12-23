# 239 - Loop gain: phase margin and gain margin (`.loop`)

- Status: in-progress
- Difficulty: hard (Middlebrook method on the AC solver)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/239-loop-gain
- Merge into: dev
- Needs: 065 (small-signal stamps on `dev`)
- Related: 067, 060
- Decision: none
- Version impact: Y

## Goal

Stability of control loops and power supplies: loop gain, phase margin, gain
margin. Uses the AC solver, not the eigenvalue solver of 067.

## Requirements

Split from 067 on 2026-12-21. Numbers of requirements and checks as in 067.
- R5: Docs `docs/api/loop-gain.md` with method and limits.

- R3: Loop gain with `.loop <probe>` (probe element breaks the loop, Middlebrook
  method): CSV like `.ac`, plus phase margin and gain margin on stderr.

## Edge cases and errors

- No crossing of 0 dB: margins printed as `none`, exit 0.
- `.loop` with an unknown probe: existing unknown-probe error, exit 1.

## Affected areas

- `crates/lohuwika-core/`, CLI, `docs/api/loop-gain.md` (method and limits), `CHANGELOG.md`.

## Out of scope

- Poles and zeros (067).

## Decisions and assumptions

- 2026-12-21: split from 067 (Henry: his AI decides which tickets to split).
- 2026-12-21: C3 fixture made exact: |T| = 1 at w = p2/sqrt(3) gives K = 2·p2/3 and phase margin 90° - atan(1/sqrt(3)) = 60°.
