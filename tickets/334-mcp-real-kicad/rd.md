# 334 - lohuwika-mcp against a real KiCad 10.0.8, on Linux and Windows

- Status: ready
- Difficulty: easy (manual runs, no new code expected; needs KiCad 10.0.8 with its API on, Linux and Windows; no agent machine has KiCad yet)
- Task: INT-10
- Requested by: Henry (follow-up of LoHuWiKa#021, created by dennisclaude1 on 2026-12-26)
- Locked by: none
- Base: dev
- Branch: ticket/334-mcp-real-kicad
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#021, LoHuWiKa#022, LoHuWiKa#024, eda#005
- Decision: none
- Version impact: Z

## Goal

LoHuWiKa#021 was tested against a fake KiCad that replays messages made by `protoc`
from the KiCad 10.0.8 proto files. The machine had no KiCad. The Windows named pipe
path was only compiled. This ticket runs `lohuwika-mcp` against a real KiCad once and
replaces the fixture by a recorded one.

## Requirements

- R1: Linux, KiCad 10.0.8 running, API on (Preferences, Plugins, "Enable KiCad API"):
  `cargo test -p lohuwika-mcp --test real_kicad -- --ignored --nocapture` passes and
  prints `KiCad: KiCad 10.0.8 (unmodified KiCad)`.
- R2: Record with `LOHUWIKA_MCP_RECORD=<file>` (same command). Compare with
  `crates/lohuwika-mcp/tests/fixtures/kicad-10.0.8-session.txt`. Differences other than
  the `kicad_token` value: fix the client or the fixture, with a test. The recorded
  answers replace the protoc-made `ping_ok`, `version_10_0_8` and `fork_info_unhandled`;
  the file header says recorded, KiCad version and system.
- R3: Windows, KiCad 10.0.8: `lohuwika-mcp serve --stdio`, `get_status` shows the KiCad
  version (named pipe `\\.\pipe\<temp>\kicad\api.sock`).
- R4: Windows: the token files and the state folder have exactly one access entry
  (`icacls`), as `c22_token_files_only_for_the_current_user` checks in CI.
- R12 (LoHuWiKa#026): Linux, board open: `cargo test -p lohuwika-mcp --test real_kicad
  real_kicad_activity_polling -- --ignored --nocapture`, then select a footprint and drag
  it: a `select` and one `move` line with both positions, within 1 s (C3); pan and zoom
  for 5 s print nothing (C4); `lohuwika-mcp watch` shows a move within 300 ms, median of
  20 runs (C13); selecting a symbol in the schematic gives no event (C14). Differences:
  fix the poller with a test.
  Done on Linux on 2026-12-30 with KiCad 10.0.8, mouse by `xdotool` (LoHuWiKa#026). Open: Windows, and there also
  that KiCad ends while `watch` runs (026 C17).

- R5 (LoHuWiKa#024): `run_drc` and `run_erc` against KiCad 10.0.8 with `kicad-cli`, on a
  copy of a `demos/` project: checks C1, C2, C4, C5, C6, C14 of
  [024 eval](../archive/024-mcp-checks/eval.md) by hand. Verify against the real run and fix
  with a test if different: JSON field names of the reports (`docs/api/mcp.md`, "Tools of
  LoHuWiKa#024"); which files `SaveCopyOfDocument` writes next to the copy (`.kicad_pro`,
  `.kicad_dru`); that only `<project>.kicad_prl` of the user's project changes (SHA-256 of all
  project files before and after); that `kicad-cli sch erc` writes nothing in the project;
  `GetKiCadBinaryPath` finds `kicad-cli`; `ExpandTextVariables` gives `${KIPRJMOD}` with only
  the schematic editor open. Windows: one `run_drc` (time limit kills only the process there).
- R6 (LoHuWiKa#022): Linux, a copy of a board with net `GND` open in the PCB editor:
  `cargo test -p lohuwika-mcp --test real_kicad real_kicad_edit -- --ignored --nocapture`
  passes. Check in the editor: `R99` looks like the library footprint and sits at
  (52, 50) turned by 45 degrees with value `4k7`; `R98` is on B.Cu, mirrored, turned by
  90 degrees; 7 Ctrl+Z undo the 7 calls one by one; the undo list shows
  `lohuwika-mcp: <tool>`. Differences: fix the client with a test.
- R7 (LoHuWiKa#022): record one commit (`BeginCommit` to `EndCommit`) and compare it
  with `crates/lohuwika-mcp/tests/fixtures/kicad-10.0.8-board.txt`; while the user drags
  an item, a call must give `KiCad is busy and cannot respond to API requests right
  now`.

## Edge cases and errors

- KiCad running, API off: `get_status` shows `KiCad is not running or its API is
  disabled`.
- KiCad closed during `kicad_get_version`: `KiCad closed during the request`.

## Affected areas

- `crates/lohuwika-mcp/tests/fixtures/`, `crates/lohuwika-mcp/src/kicad.rs`,
  `crates/lohuwika-mcp/src/nng.rs` only if a run shows a bug.

## Out of scope

- New tools. The fork (eda#005).

## Decisions and assumptions

- 2026-12-26: own ticket, because no agent machine has KiCad (021 SUMMARY).
- 2027-01-01: Linux part done and merged (`PROGRESS.md`). Open: everything on Windows (R3, R4, one `run_drc`, R12, 026 C17). It
  needs a Windows computer with KiCad 10.0.8 (Henry).
