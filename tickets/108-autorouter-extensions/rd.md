# 108 - Autorouter: differential pairs, length matching, priorities, post-processing

- Status: ready
- Difficulty: expert (coupled routing, length tuning, interaction with negotiated congestion)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/108-autorouter-extensions
- Merge into: dev
- Needs: none (107 done: `lohuwika route` core on `dev`)
- Related: 049 (return paths), 047 (EMC)
- Decision: none
- Version impact: Y

## Goal

The features Henry's prototype had as extra scripts, plus what real boards
need (USB pairs, matched buses), as parts of `lohuwika route`.

## Requirements

- R1: Differential pairs from KiCad net names (`_P`/`_N`, `+`/`-`) or config:
  routed together with the class gap; uncoupled length ≤ config
  (default 2 mm).
- R2: Length matching groups (config `[[route.match]] nets, tolerance_mm`):
  serpentines added after routing; result lists length per net.
- R3: Priorities: config net order and `fixed` tracks (never ripped up).
- R4: Post steps as options: `--stitch <net>` (via stitching of a zone net,
  pitch from config), `--zone-vias` (one via per SMD pad of a zone net with
  a rework clearance, default 0.6 mm), `--shield <victim>,<aggressor>`
  (ground vias between them), `--via-pullback` (move vias off pads).
- R5: Each post step can run alone on an existing board.

## Edge cases and errors

- Pair partner net missing: finding `pair_incomplete: <net>`, net routed as single net.
- Matching impossible in the free area: finding `match_failed: <group>: <shortfall> mm`, exit 3.
- `--stitch` on a net without a zone: exit 2, `error E1365: net '<n>' has no zone`.

## Affected areas

- `crates/lohuwika-route`, `docs/api/route.md`, `CHANGELOG.md`.

## Out of scope

- Placement; impedance calculation (069 calc may add it).

## Decisions and assumptions

- 2026-12-11: Post steps follow the modes of Henry's prototype script (zone vias, stitching, shielding, via pullback).
- 2026-12-11: Codes from the block of 107 (assumed).
- 2026-12-21: added checks for `--zone-vias` and `--shield`; ground net in C13 is `GND` (assumed).
