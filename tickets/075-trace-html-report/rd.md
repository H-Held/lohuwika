# 075 - Trace log as HTML page (`lohuwika trace ... --html`)

- Status: in-progress
- Difficulty: easy (renders existing `trace stats` / `trace compare` data)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/075-trace-html
- Merge into: dev
- Needs: none (045 done)
- Related: 071 (same HTML style), 021 (MCP server writes traces)
- Decision: none
- Version impact: Y

## Goal

`lohuwika trace` shows what tool calls cost. A page with tables and bars is
easier to read and to share than text.

## Requirements

- R1: `lohuwika trace stats <file|dir> --html <out.html>`: same numbers as
  `--json`, as tables plus bar chart (SVG) of answer size and time per tool.
- R2: `lohuwika trace compare <old> <new> --html <out.html>`: change per tool,
  rows above `--fail-above` marked red. Exit code as without `--html`.
- R3: One self-contained file, no network links, all text HTML-escaped.

## Edge cases and errors

- `--html` together with `--json`: both written (JSON to stdout).
- File not writable: `error E1013: cannot write <path>: <reason>`, exit 1.
- Empty trace: page says `no calls in trace`, exit 0.

## Affected areas

- `crates/lohuwika-cli/src/trace_cmd.rs`, `crates/lohuwika-trace/`, `docs/api/trace.md`, `CHANGELOG.md`.

## Out of scope

- Live view of traces.

## Decisions and assumptions

- 2026-12-09: Henry asked for lohuwika-trace in the list; this is its useful HTML form (assumed).
