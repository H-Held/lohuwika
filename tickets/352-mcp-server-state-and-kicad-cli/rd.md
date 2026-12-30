# 352 - Bug: lohuwika-mcp: stale state folders break `confirm`; relative `KICAD_CLI`; wait errors reported as timeout

- Status: in-progress
- Difficulty: medium (four small changes)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/352-mcp-server-state-and-kicad-cli
- Merge into: dev
- Needs: none
- Related: 021, 024, 042, 329
- Decision: none
- Version impact: Z

## Goal

Found by reading in cleanup 329 (findings 021-2, 024-1, 024-2, 042-1). (1) `src/cli.rs` `find_servers` counts every folder with `control-addr` as a running server. After SIGTERM, SIGKILL or a crash the folder stays, and `lohuwika-mcp confirm 1` fails with `more than one lohuwika-mcp runs`. (2) A relative `KICAD_CLI` or `PATH` entry passes `is_file` in the server folder, but `run` starts it after `current_dir(tmp)`. (3) `kicad_cli.rs` reports an OS error of `try_wait` as a timeout. (4) `layout.rs` says `cannot create a temporary folder` when it fails to write the config check file.

## Requirements

- R1: `confirm` without `--state-dir` ignores folders whose control channel does not answer.
- R2: a relative `KICAD_CLI` that exists runs.
- R3: a wait error gives `check_failed` with its reason, not `check_timeout`.
- R4: the config check file error names the file.
- Positive and negative test for every requirement.

## Edge cases and errors

- Two live servers: the error `more than one lohuwika-mcp runs` stays.

## Affected areas

- `crates/lohuwika-mcp/src/cli.rs`, `src/kicad_cli.rs`, `src/layout.rs`, tests, `docs/api/mcp.md`, `CHANGELOG.md`. Coordinate with the locks of 025, 026 and 343 (same crate).

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
