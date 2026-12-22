# 088 - Trace record of the CLI matches what the command did (`detail`, tool name, `result_bytes`)

- Status: in-progress
- Difficulty: easy (three small fixes in `trace_cmd.rs`)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 084)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/088-trace-cli-record-fields
- Merge into: dev
- Needs: none
- Related: 084 (findings T3 to T5), 045
- Decision: none
- Version impact: Z

## Goal

The trace record of a CLI call can disagree with the call itself
(`crates/lohuwika-cli/src/trace_cmd.rs`), found in cleanup 084:

1. `detail` is `summary` if any `--detail summary` appears; `layout` uses the
   last `--detail`. `... --detail summary --detail full` records `summary`
   for a full answer.
2. `lohuwika --trace d --version x` fails with `unknown command '--version'`
   (exit 2) but is recorded as tool `version`.
3. With `store_results`, `result_bytes` is the length of the lossy UTF-8
   text, not of the bytes written.

## Requirements

- R1: `detail` in the record is the value of the last `--detail` option
  (as `layout` reads it).
- R2: The record's tool name is the command that `dispatch` actually ran;
  for a usage error it is `usage` (assumed) or the command name; never
  `version`/`help` when those did not run.
- R3: `result_bytes` is the number of bytes written to standard output, with
  and without `store_results`.

## Edge cases and errors

- No `--detail`: field as today.

## Affected areas

- `crates/lohuwika-cli/src/trace_cmd.rs`, `crates/lohuwika-cli/tests/trace_cli.rs`, `docs/api/trace.md` if the tool name for usage errors needs a line.

## Out of scope

- Trace file format beyond the values of these fields.

## Decisions and assumptions

- 2026-12-09: found by review in 084. Name for a usage error: `usage` (assumed, Henry may decide otherwise).
