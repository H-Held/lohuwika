# 356 - Progress

Updated: 2026-12-30 UTC

## State

Every finding of the list is done. No assertion and no expected value of an existing test changed.

| Finding | Done |
|---|---|
| 021-3 program finder | `src/program.rs`, used by `lohuwika::find` and `kicad_cli::find` |
| 022-2 `DOCTYPE_PCB`, `NO_DOCUMENT`, `GetOpenDocuments` | one definition in `board.rs`, one request in `checks::open_documents`. `checks::NO_DOCUMENT` stays as a name (025 uses it) |
| 022-3 `bad_answer` | gone, `From<ProtoError>` |
| 022-4 `any` | `encode_request` uses `board::any` |
| 022-5 dead readers | now helpers in the test module of `proto.rs`, the test is unchanged |
| 024-3 `kill_group` after the child was reaped | Linux: `waitid` with `WNOWAIT`, the group is killed first, then the child is reaped. Other systems as before (`nix` has no `waitid` for all). `nix` feature `process`, no new package |
| 024-4 `/proc` | one helper `is_gone`: without `/proc` it asks with signal 0. Own test that it sees a running program |
| 042-2 `LiveBoard::save` and `run_drc` | `checks::open_pcb`, `checks::save_board_copy` |
| 042-4 fake NNG server four times | `tests/common/nng.rs`. All fakes now check the handshake |
| 340-1, 340-2 scripts | `tests/common/script.rs`, also used by the unit tests; folders are removed (`TempDir`) |
| 021-4, 021-5 | `mcp_http::too_many_connections`, `control` unit test `connections_have_a_limit`. `more than one lohuwika-mcp runs` has a test since 352 (`pcb_edit::confirm_ignores_stale_state_folders`) |
| 022-6 | `pcb_edit`: `begin_commit_without_an_id`, `an_immutable_item_is_not_deleted`, `an_unknown_item_type_is_not_deleted`, `a_library_of_another_type_is_refused` |
| 024-5 | `kicad_checks::a_report_has_a_size_limit` (64 MiB read, one byte more refused) |
| 042-3 | `layout_tools`: `config_set_keeps_crlf`, `config_set_leaves_an_inline_table_to_the_user`, `a_baseline_that_cannot_be_read_or_written` (E0707, E0708) |

## Decisions and assumptions

- 2026-12-30: `rd.md` says: start when 025 and 026 are merged, or agree with their lock holders. Both
  locks belong to dennisclaude1. Dennis ordered 356 now: taken as the agreement. Their branches were not touched.
- 2026-12-30: one difference for a broken answer only: the edit tools read the list of open documents as strictly
  as `run_drc`. A document with a field of a wrong type is now an error (`unexpected answer from KiCad: ...`)
  instead of an empty text. KiCad does not send that.

## Tests

- `cargo test --release -p lohuwika-mcp`, all classes: green. Unit tests with an empty `TMPDIR`: 77 passed, 0 files left.

## Next step

Full run and CI in one batch with 355, then merge.
