# 022 - MCP tools: edit the PCB

- Status: in-progress
- Difficulty: hard (live edits of user data, commits, confirmation, error paths)
- Task: INT-10
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/022-mcp-pcb-edit
- Merge into: dev
- Needs: LoHuWiKa#021: lohuwika-mcp core with MCP server, token and permission levels
- Related: LoHuWiKa#027, LoHuWiKa#026, LoHuWiKa#028
- Decision: none
- Version impact: Y

## Goal

An AI can create and change the PCB over MCP. Every call is one normal, undoable
KiCad commit through the IPC API (PCB editing works on KiCad 10.0: `GetItems`,
`CreateItems`, `UpdateItems`, `DeleteItems`, commits; checked 2026-11-27, see
[KICAD_FORK.md](../../docs/integration/KICAD_FORK.md) section 2). Files are
never written directly.

## Requirements

- R1: Tools (level `edit`): `pcb_place_footprint(lib_id, ref, x_mm, y_mm,
  rotation, layer)`, `pcb_move_item(uuid, x_mm, y_mm, rotation)`,
  `pcb_add_track(net, layer, width_mm, points)`, `pcb_add_via(net, x_mm, y_mm,
  diameter_mm, drill_mm)`, `pcb_delete_items(uuids)`, `pcb_set_field(uuid, name,
  value)`. (list is a start, may grow)
- R2: One tool call is exactly one KiCad commit (`BeginCommit`, items,
  `EndCommit`) with the message `lohuwika-mcp: <tool>`. One Ctrl+Z in the
  editor undoes one tool call.
- R3: Every successful call returns `commit_id`, the UUIDs of created, changed
  and deleted items and, for changed items, the values before and after.
  (LoHuWiKa#027 uses this.)
- R4: Confirmation: with `--confirm` (default on) an edit call waits until the
  user confirms it with `lohuwika-mcp confirm <call id>` on the local control
  channel. This channel needs the owner token (#021 R10), which the AI client
  never gets. While a call waits, the server log (stderr) names the command
  with its call id.
  No confirmation within 60 s: error `edit not confirmed within 60 s`, nothing
  changed.
- R5: KiCad rejects or fails: the commit is dropped and the KiCad error text is
  returned unchanged. No half edit remains.
- R6: Locked items (KiCad item lock) are refused before any write request
  (reading the lock state is allowed).
- R7: Without level `edit` every tool is refused as in LoHuWiKa#021 R6.

## Edge cases and errors

- Board not open: `the requested document <name> is not open` (KiCad text).
- Unknown footprint `lib_id`: error names the `lib_id`, board unchanged.
- Net does not exist: `net '<net>' not found`, board unchanged.
- Duplicate reference: `reference '<ref>' already exists`, board unchanged.
- User edits at the same time and KiCad answers `AS_BUSY`: text `KiCad is busy
  and cannot respond to API requests right now`, no retry.

## Affected areas

- `crates/lohuwika-mcp/`, `docs/api/` (tool list with arguments and errors).

## Out of scope

- Allowed area and net list, follow view, narration (rest of INT-13). Step
  log and undo by step (LoHuWiKa#027). Routing algorithms (the AI decides the
  points). Schematic (LoHuWiKa#028).

## Decisions and assumptions

- 2026-12-03: confirmation on by default, because INT-15 requires it for AI
  edits. `--confirm=off` is allowed only by explicit start option.
- 2026-12-21: the lock state is only known after `GetItems`, so only write requests are excluded.
