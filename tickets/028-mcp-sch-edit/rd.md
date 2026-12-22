# 028 - MCP tools: edit the schematic

- Status: blocked
- Difficulty: hard (depends on the fork's schematic IPC, live edits of user data)
- Task: INT-10
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/028-mcp-sch-edit
- Merge into: dev
- Needs: LoHuWiKa#021: lohuwika-mcp core with MCP server, token and permission levels; eda#002: schematic IPC commands in the fork
- Related: LoHuWiKa#022, LoHuWiKa#027, eda#003
- Decision: none
- Version impact: Y

## Goal

An AI can create and change schematics over MCP. KiCad 10.0 has no schematic
IPC commands (`schematic_commands.proto` has none, checked 2026-12-03), so this
works only with the fork (eda#002). On plain KiCad the tools answer with a clear
error. Same rules as the PCB tools (LoHuWiKa#022).

## Requirements

- R1: Tools (level `edit`): `sch_add_symbol(lib_id, x_mm, y_mm, rotation,
  sheet)`, `sch_move_item(uuid, x_mm, y_mm)`, `sch_set_field(uuid, name,
  value)`, `sch_add_wire(points)`, `sch_add_label(text, x_mm, y_mm)`,
  `sch_delete_items(uuids)`. Read tools (level `read`): `sch_list_sheets`,
  `sch_get_netlist`.
- R2: One tool call is one KiCad commit with message `lohuwika-mcp: <tool>`. One
  Ctrl+Z undoes it.
- R3: Answers have `commit_id`, UUIDs and before and after values, as in
  LoHuWiKa#022 R3.
- R4: Confirmation, locked items, permission level and KiCad errors behave as
  in LoHuWiKa#022 R4 to R7.
- R5: On plain KiCad (no `schematic_edit` feature in `get_status`) every
  `sch_*` tool answers `this KiCad has no schematic API; use lohuwika-eda`, and
  nothing is sent to KiCad.

## Edge cases and errors

- Unknown `lib_id`: error names it, schematic unchanged.
- Sheet not found: `sheet '<sheet>' not found; sheets: <list>`.
- Wire with fewer than 2 points: `a wire needs at least 2 points`.
- Schematic not open: `the requested document <name> is not open`.

## Affected areas

- `crates/lohuwika-mcp/`, `docs/api/`.

## Out of scope

- Annotation, ERC fixes, hierarchical sheet creation, simulation directives.
- Python (eda#003).

## Decisions and assumptions

- 2026-12-03: tool arguments mirror the PCB tools. Exact IPC request names depend
  on what eda#002 merges (verify).
