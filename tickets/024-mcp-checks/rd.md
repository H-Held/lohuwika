# 024 - MCP tools: run KiCad DRC and ERC

- Status: in-progress
- Difficulty: medium (kicad-cli call and JSON mapping; clear error paths)
- Task: INT-10
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/024-mcp-checks
- Merge into: dev
- Needs: LoHuWiKa#021: lohuwika-mcp core with MCP server, token and permission levels
- Related: LoHuWiKa#023, eda#002
- Decision: none
- Version impact: Y

## Goal

The AI runs KiCad's design rule check (DRC) and electrical rule check (ERC) and
gets a structured list with positions, to fix findings.

## Requirements

- R1: Tool `run_drc(severity)` (level `read`): copy of the live board by IPC
  `SaveCopyOfDocument` into a temporary folder, with the project's
  `.kicad_pro` and `.kicad_dru` next to it under the copy's base name (so
  project rules apply; verify what `SaveCopyOfDocument` writes itself), then
  `kicad-cli pcb drc --format json --units mm`
  (options `--severity-all`, `--severity-error`, `--severity-warning` as in
  `kicad/cli/command_pcb_drc.cpp`). Answer: list of findings with `severity`,
  `type`, `description`, position (mm), item UUIDs, plus counts per severity
  and `clean: true|false`.
- R2: Tool `run_erc(severity)`: same for the schematic, from the saved file with
  `kicad-cli sch erc --format json`. Warning `schematic may have unsaved
  changes; ERC ran on the saved file` on plain KiCad. With eda#002 the live
  schematic is used.
- R3: The user's files are not changed. `--save-board` and `--refill-zones` are
  never passed.
- R4: Exit code: findings are a normal answer, not a tool error. A failure of
  `kicad-cli` itself (crash, bad arguments) is a tool error with its stderr.
- R5: Time limit 120 s per run: error `DRC did not finish within 120 s`.

## Edge cases and errors

- `kicad-cli` missing: `kicad-cli not found: install KiCad 10 or set KICAD_CLI`.
- No board open: `no open document`.
- Unknown `severity`: `severity must be one of all, error, warning`.
- JSON of `kicad-cli` not parseable: `cannot read DRC report: <reason>`;
  raw text is not returned as findings.

## Affected areas

- `crates/lohuwika-mcp/`, `docs/api/`.

## Out of scope

- Fixing findings. Violation exclusions. The LoHuWiKa limit check (V30b).
- Simulation tests (LoHuWiKa#025).

## Decisions and assumptions

- 2026-12-03: exact JSON field names of the report: verify against a real
  `kicad-cli pcb drc --format json` run and write them in `docs/api/`.
- 2026-12-21: a DRC on a board copy without project files may use default rules and report `clean` wrongly (assumed).
