# 025 - MCP tools: run LoHuWiKa simulation and simulation tests

- Status: in-progress
- Difficulty: hard (depends on project import and test CLI, long runs, result size)
- Task: INT-10
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/025-mcp-simulation
- Merge into: dev
- Needs: LoHuWiKa#021: lohuwika-mcp core with MCP server and permission levels; LoHuWiKa#242: read-only KiCad project import (INT-01) (both done 2026-12-26)
- Related: LoHuWiKa#020, studio#007
- Decision: none
- Version impact: Y

## Goal

The AI runs the LoHuWiKa simulation of the open KiCad project and the project's
simulation tests, and reads results, without a GUI. LoHuWiKa runs as its own
process (`lohuwika`), never linked into the fork.

## Requirements

- R1: Tool `sim_run(analysis)` (level `simulate`): builds the netlist of the
  open project with INT-01, runs `lohuwika run`, returns run id, status and
  summary.
- R2: Tool `sim_read_waveform(run_id, signal, max_points)`: decimated values
  (time, value), at most `max_points` (default 2000, limit 20000).
- R3: Tool `sim_run_tests(filter)`: runs `lohuwika test --json` (#141), returns
  per test: name and status; for a failed test also the measured value, probe,
  time and the broken check.
- R4: Tool `sim_stop(run_id)` stops a running simulation.
- R5: A run longer than 60 s returns the run id at once with status `running`;
  the AI polls `sim_status(run_id)`. Progress in percent when LoHuWiKa reports it.
- R6: LoHuWiKa version and API are checked before the first run (LoHuWiKa#021 R7).
  Incompatible: `component incompatible: <text>`, no process started.

## Edge cases and errors

- Unknown run id: `unknown run id '<id>'`.
- Unknown signal: `signal '<signal>' not found; signals: <first 20>`.
- `max_points` above 20000: `max_points must be at most 20000`.
- Simulation error of LoHuWiKa: its error text unchanged, with the LoHuWiKa exit
  code. Floating node and similar errors are normal tool results with
  `status: failed`.
- No open project: `no open document`.
- KiCad files are not changed (SHA-256 before and after).

## Affected areas

- `crates/lohuwika-mcp/`, `docs/api/`.

## Out of scope

- Editing test definitions (sidecar file, INT-09). Parasitics (INT-03). Firmware
  co-simulation. Studio waveform view.

## Decisions and assumptions

- 2026-12-03: INT-01 and INT-09 have no ticket yet. Create them first. Names of
  the CLI options of `lohuwika test` come from INT-09 and are not known yet.
  (Superseded 2026-12-21 for `lohuwika test`.)
- 2026-12-21: `lohuwika test <project> [--test <name>]... [--json]` exists since #141 (`crates/lohuwika-cli/src/test_cmd.rs`); only INT-01 still blocks. The JSON report has a measured value only for failed tests.
