# 102 - Decoupling: apply the manufacturer reference layout automatically

- Status: in-progress
- Difficulty: hard (board edits through the MCP edit tools, collisions, safe backup)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/102-decoupling-apply-reference
- Merge into: dev
- Needs: 101 (`reference_layout` field and `--reference` on `dev`), 022 (MCP tools that edit the PCB on `dev`)
- Related: 034
- Decision: none
- Version impact: Y

## Goal

Best case per Henry: LoHuWiKa places the decoupling capacitors as the
manufacturer's reference layout shows, instead of only reporting it.

## Requirements

- R1: `lohuwika layout decoupling <board> --reference --apply [--dry-run]`
  moves each cap with a role to its reference position and rotation, through
  the MCP PCB edit tools of 022.
- R2: Before any change: backup `<board>.bak-YYYYMMDD-HHMMSS` next to the
  board. The original is never overwritten without a backup.
- R3: `--dry-run`: prints the planned moves (ref, from, to, rotation) and
  changes nothing.
- R4: A move that would collide with another footprint courtyard or leave
  the board outline is skipped, finding `reference_apply_blocked: <ref>: <reason>`.
- R5: After applying, the tool runs 101 `--reference` again and prints
  `apply: <n> moved, <k> blocked, <d> deviations left`.
- R6: Tracks connected to a moved cap are not rerouted; finding
  `reroute_needed: <ref>` (routing: 107).

## Edge cases and errors

- Board open in KiCad with unsaved changes (MCP reports it): exit 1, `error E1325: board has unsaved changes in KiCad; save or close it first`, nothing changed.
- Backup cannot be written: exit 1, `error E1326: cannot write backup '<file>': <os reason>`, nothing changed.
- `--apply` without `--reference`: exit 2, `error: --apply needs --reference`, board unchanged.

## Affected areas

- `crates/lohuwika-layout`, MCP client code of 022, `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Rerouting tracks. Moving the IC.

## Decisions and assumptions

- 2026-12-11: Backup file is mandatory (Henry's rule: original data never overwritten without copy).
- 2026-12-11: E1325, E1326 from the block of 101 (assumed).
