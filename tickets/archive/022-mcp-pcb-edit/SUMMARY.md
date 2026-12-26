# 022 - Summary

- Result: six PCB edit tools in `lohuwika-mcp`, level `edit` (R1, R7): `pcb_place_footprint`,
  `pcb_move_item`, `pcb_add_track`, `pcb_add_via`, `pcb_delete_items`, `pcb_set_field`. One KiCad
  commit per call with the message `lohuwika-mcp: <tool>`, dropped on any failure (R2, R5). Answer with
  `commit_id`, created, changed (before, after), deleted (R3). Owner confirmation, default on:
  `--confirm on|off`, `lohuwika-mcp confirm <call id>`, `lohuwika-mcp pending`, 60 s limit (R4). Locked
  items, unknown items, nets, footprints and duplicate references are refused before any write (R6).
  Spec: [docs/api/mcp.md](../../../docs/api/mcp.md#pcb-edit-tools-lohuwika022).
- Merged into: dev. Version impact: Y.
- Last complete progress: `tickets/022-mcp-pcb-edit/PROGRESS.md` at commit `7c34eaa1`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | The server reads the `.kicad_mod` itself (project, then global `fp-lib-table`) and sends the whole footprint | KiCad 10.0.8 has no IPC request that loads a library footprint, and `FOOTPRINT::Deserialize` takes every child at board coordinates from the message (KiCad 10.0.8 source, behaviour only) |
| 2026-12-26 | `pcb_move_item` turns, mirrors and moves all children of a footprint | same reason: KiCad would keep the old child coordinates |
| 2026-12-26 | Nets checked with `GetNets` before any write | `UnpackNet` in KiCad creates an unknown net silently |
| 2026-12-26 | Error codes -32011 `edit_refused`, -32012 `edit_not_confirmed`; no board: -32008 `no_document`, `no open document` | same code, name and text as LoHuWiKa#024, which uses -32008 to -32010 |
| 2026-12-26 | Confirmation: check, wait, then read the board and check again before the commit | the board may change during the 60 s; the log names call id and tool, never arguments |
| 2026-12-26 | One edit at a time per server (mutex), never while waiting for a confirmation | KiCad keys an open commit by the client name |
| 2026-12-26 | New argument kind `Kind::Points`; `lohuwika-mcp` depends on `lohuwika-sexpr` (S-expression reader, own crate since LoHuWiKa#242) | `points` of `pcb_add_track`; no new external crate |
| 2026-12-26 | Own owned protobuf message (`msg.rs`) for read, change, write | unknown fields of KiCad items survive an update |
| 2026-12-26 | Takeover: the session with the old lock ended; Dennis ordered it; new lock `20261226T144155Z-a7ab9d33`. The branch was already archived; only the full run and the merge were left | continue, do not redo |
| 2026-12-26 | Merge with LoHuWiKa#042: tools in the order read tools, layout tools, PCB edit tools; error codes -32011, -32012 next to -32030; `c1_initialize_and_tools_list` expects the union of TC-042-1 and TC-022-1; own new test `tools_are_listed_with_level_edit` lists `layout_config_set` first among the edit tools | read tools before edit tools; both tickets' tests keep every check |
| 2026-12-26 | Small deviation: `pcb_place_footprint` adds `not_transferred` (elements of the file that were not sent, for example `zone`) | the caller sees what is missing |

## Rejected

- Placing through `CreateItems` with only the library id: KiCad 10.0.8 does not load the library.
- Retry on `AS_BUSY`: rd.md says no retry.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `527170ea` (dev with 042, 337, 338 merged) | 3914 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (`no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`), no browser on this machine, as in 024, 042, 240 |
| same run: `lohuwika-mcp --test pcb_edit`; `--test mcp_stdio` | `ok. 28 passed` (C8 waits 60 s); `ok. 24 passed` |
| fmt, clippy, deny, libcheck commands of `docs/TESTING.md` at `527170ea` | exit 0; libcheck `checked 63 files: 0 errors, 0 warnings` |
| GitHub Actions `rust` run 51966886191 at `527170ea` | Linux green, deny green. Windows red in `lohuwika-libcheck --test charge` (`c2_charge_without_q_is_e0501 ... FAILED`, 4 tests), not touched here, ticket 339. CI stops at the first failing binary, so the `lohuwika-mcp` tests did not run on Windows. No macOS job |

Fake KiCad board: `tests/pcb_fake/mod.rs` (commits, undo stack, request record, failure modes).
Board items and requests: `tests/fixtures/kicad-10.0.8-board.txt` by `protoc` from the KiCad 10.0.8
proto files (`make-board-fixture.sh`); requests compared byte for byte. Test footprint written for the
tests (`tests/fixtures/footprints/`). C8 waits 60 s: `speed_slow`.

## Test changes

- TC-022-1: `c1_initialize_and_tools_list` expects the six edit tools after the read tools, each
  description with its level. Evidence: R1. [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).
- TC-022-2: the script helpers of the `lohuwika-mcp` tests (021, 024) write the stub scripts through a
  child process. Evidence: full run 2026-12-26, `Text file busy (os error 26)` in
  `a_pipe_kept_open_by_a_grandchild_ends_at_the_limit` (write descriptor inherited by a fork of
  another test thread, execve(2) ETXTBSY). No assertion changed.

## Open points

- Windows: `lohuwika-mcp` tests not verified (CI stops before them, see Tests).
- Ticket 340 (`kicad_cli` ETXTBSY) asks for the fix that TC-022-2 already makes in `kicad_cli.rs`.

- Not checked against a real KiCad (none on this machine): undo in the editor, drawing of placed
  footprints, the `B.Cu` mirror, `AS_BUSY` during a user drag. Added as R6, R7 to LoHuWiKa#334, with
  the manual test `real_kicad_edit` in `tests/real_kicad.rs`.
- A footprint with children of other types than pad, shape, text, field, text box and 3D model
  (for example a zone) cannot be moved: the call is refused. Text boxes refuse
  angles that are not a multiple of 90 degrees.
