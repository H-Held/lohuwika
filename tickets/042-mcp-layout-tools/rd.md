# 042 - MCP tools: layout analysis for AI (loops, decoupling, crossings, copper DC)

- Status: in-progress
- Difficulty: medium (thin wrapper over `lohuwika-layout`; live board copy)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/042-mcp-layout-tools
- Merge into: dev
- Needs: LoHuWiKa#021: lohuwika-mcp core with MCP server, token and permission levels; LoHuWiKa#032: crate `lohuwika-layout`
- Related: LoHuWiKa#033, LoHuWiKa#034, LoHuWiKa#035, LoHuWiKa#036
- Decision: none
- Version impact: Y

## Goal

AI calls the layout tools on the live board in KiCad, same results as the
CLI. Human uses CLI, AI uses MCP; both read and write the same config file.

## Requirements

- R1: Tools (level `read`): `layout_loops`, `layout_decoupling`,
  `layout_crossings`, `layout_dc` (each only if its ticket is on `dev`;
  missing ones not listed). Arguments as the CLI. Board = copy of the live
  board by IPC `SaveCopyOfDocument` (as LoHuWiKa#024).
- R2: Answer = same JSON as CLI `--json` for the same board (byte-identical
  `results`).
- R3: Tool `layout_config_set` (level `edit`): add or change entries
  (loop, decoupling, crossing rules) in `lohuwika-layout.toml`. Never edits the
  board.
- R4: Baseline save and compare as arguments `save_baseline`, `compare`.

- R5: Argument `detail`: default `summary` for MCP (saves context), `full` on
  request, no size limit. Every call recorded by the trace of LoHuWiKa#045 when on.

## Edge cases and errors

- No board open: `no open document`.
- Tool of a ticket not on `dev`: not listed; call gives `unknown tool '<name>'`.
- Errors of `lohuwika-layout` pass through with code and text.

## Affected areas

- `crates/lohuwika-mcp/`, `docs/api/`, `CHANGELOG.md`.

## Out of scope

- New analysis. Board edits.

## Decisions and assumptions

- 2026-12-08: Henry: CLI first, MCP after LoHuWiKa#021.
- 2026-12-21: `dc` is always built into `lohuwika-layout`, a build without it does not exist; C2 uses an unknown tool name.
