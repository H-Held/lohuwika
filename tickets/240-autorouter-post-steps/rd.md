# 240 - Autorouter post steps: stitching, zone vias, shield, via pullback

- Status: in-progress
- Difficulty: hard (four post steps on existing boards, DRC clean)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/240-autorouter-post-steps
- Merge into: dev
- Needs: none (107 done: `lohuwika route` core on `dev`)
- Related: 108, 049 (return paths), 047 (EMC)
- Decision: none
- Version impact: Y

## Goal

The extra scripts of Henry's prototype as options of `lohuwika route`. Work on
an existing board, so independent of 108.

## Requirements

Split from 108 on 2026-12-21. Numbers of requirements and checks as in 108.

- R4: Post steps as options: `--stitch <net>` (via stitching of a zone net,
  pitch from config), `--zone-vias` (one via per SMD pad of a zone net with
  a rework clearance, default 0.6 mm), `--shield <victim>,<aggressor>`
  (ground vias between them), `--via-pullback` (move vias off pads).
- R5: Each post step can run alone on an existing board.

## Edge cases and errors

- `--stitch` on a net without a zone: exit 2, `error E1365: net '<n>' has no zone`.

## Affected areas

- `crates/lohuwika-route`, `docs/api/route.md`, `CHANGELOG.md`.

## Out of scope

- Routing of new tracks (108).

## Decisions and assumptions

- 2026-12-21: split from 108 (Henry: his AI decides which tickets to split).
- 2026-12-11: Post steps follow the modes of Henry's prototype script (zone vias, stitching, shielding, via pullback).
- 2026-12-11: Codes from the block of 107 (assumed).
- 2026-12-21: added checks for `--zone-vias` and `--shield`; ground net in C13 is `GND` (assumed).
- 2026-12-23: C6, C8, C11 and C13 need `kicad-cli pcb drc`: take this ticket only on a computer with KiCad 10.
