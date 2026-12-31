# 108 - Autorouter: differential pairs, length matching, priorities

- Status: in-progress
- Difficulty: expert (coupled routing, length tuning, interaction with negotiated congestion)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/108-autorouter-extensions
- Merge into: dev
- Needs: none (107 done: `lohuwika route` core on `dev`)
- Related: 049 (return paths), 047 (EMC)
- Decision: none
- Version impact: Y

## Goal

What real boards need (USB pairs, matched buses, net priorities), as parts of
`lohuwika route`. Post steps: 240.

## Requirements

- R1: Differential pairs from KiCad net names (`_P`/`_N`, `+`/`-`) or config:
  routed together with the class gap; uncoupled length ≤ config
  (default 2 mm).
- R2: Length matching groups (config `[[route.match]] nets, tolerance_mm`):
  serpentines added after routing; result lists length per net.
- R3: Priorities: config net order and `fixed` tracks (never ripped up).

## Edge cases and errors

- Pair partner net missing: finding `pair_incomplete: <net>`, net routed as single net.
- Matching impossible in the free area: finding `match_failed: <group>: <shortfall> mm`, exit 3.

## Affected areas

- `crates/lohuwika-route`, `docs/api/route.md`, `CHANGELOG.md`.

## Out of scope

- Post steps (240); placement; impedance calculation (069 calc may add it).

## Decisions and assumptions

- 2026-12-21: split (Henry: his AI decides which tickets to split). Post steps: 240. Reason: they work on finished boards and need no change of the router core.
- 2026-12-11: Codes from the block of 107 (assumed).
