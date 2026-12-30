# 025 - Progress

Updated: 2026-12-30

## State

- Done on the branch: `crates/lohuwika-mcp/src/sim.rs` (5 tools, run list, processes), registered in
  `cli.rs` (3 lines plus `stop_all` at the end and on Ctrl+C); `lohuwika test --filter`, `--netlist`,
  `failure.limit` (report 1.2); docs `docs/api/mcp.md#simulation-tools`, `docs/api/test.md`; CHANGELOG,
  TASKS. Tests `tests/sim_tools.rs` (library, real `lohuwika`), `tests/sim_kicad.rs` (binary, fake
  KiCad), CLI `t025_*` in `test_cmd.rs`, `part_limits.rs`, `project_sidecar.rs`. TC-025-1, TC-025-2.
- 024 is merged in (`1cea6b60`): `sim.rs` uses `checks::open_project` and `McpError::no_document`; no own copy left.

## Next step

- Full run, CI, merge.

## Decisions and assumptions

- 2026-12-30: takeover of lock 20261226T153451Z-83bc98cf on Dennis's explicit order, new lock in `LOCK.md` on `dev`.
  `dev` merged again (4d60387a, conflicts only in changelog, tasks and between two new tests: both kept).
- 2026-12-30, review: a run whose process cannot start leaves the list (it stayed `running`); `sim_stop` before the
  start of the process also stops it; `analysis` takes `hb` (LoHuWiKa#083). Each with a test.
- 2026-12-26: takeover. The session with the old lock ended; Dennis ordered the takeover; new lock
  20261226T153451Z-83bc98cf. Its pushed work is kept.
- 2026-12-26: merged dev with 022, 042, 337, 338, 339, 340. Tool order: read, layout, PCB edit, sim tools; tool list test is the union of TC-042-1, TC-022-1, TC-025-2. Own test stub `logging_stub` now written by a child process (as TC-022-2). Test pair rows for the sim tools and `test --filter`, `--netlist`, `failure.limit` added.
- 2026-12-28: the session was interrupted on 2026-12-26 about 17:30 UTC during the full run at `cf809ea5`; that run is incomplete and does not count. Restarted the full run.

- 2026-12-26: open project from KiCad IPC `GetOpenDocuments` (code of LoHuWiKa#024, merged soon);
  no project: `no open document` (-32008 `no_document` of 024).
- 2026-12-26: netlist made by `lohuwika import kicad` into a private temporary folder, never into
  the project folder. `lohuwika run --progress=json -o <tmp>/result.csv`.
- 2026-12-26: R5: the tool waits until the run ends, at most 60 s; it answers `running` at once
  when the first estimate (`eta_s` of `--progress=json`) says the run takes longer than 60 s.
- 2026-12-26: `sim_run_tests` needs the fresh netlist and the expected value: `lohuwika test` gets
  `--netlist <file>` (replaces key `netlist`), `--filter <text>` (tests whose name contains it,
  none: `matched 0 tests`, exit 0) and `failure.limit` in test report 1.2.
- 2026-12-26: all `sim_*` tools need level `simulate`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-mcp` | all binaries ok (lib 37, sim_tools 14, sim_kicad 5, mcp_stdio 24, ...) |
| `cargo test --release -p lohuwika-cli --test test_cmd --test part_limits --test project_sidecar` | ok (35, 28, 41) |

Time classes (release, median of 3): `speed_medium::c8_no_process_left_after_stop` 2.1 s; all other
new tests below 2 s (longest `c8_c9_c10_...` 1.7 s, `r5_...` 1.1 s).

## Test changes

- TC-025-1: `test_report_version` 1.2 and key `limit` in `c14_json_report`, `c18_exit_codes`, `c1_c2_doc`.
- TC-025-2: sim tools in the tool list of `c1_initialize_and_tools_list`.
- Board "Test changes" entry: add at merge.

## Open problems

- `lohuwika::run_tests::speed_medium::a_pipe_kept_open_by_a_grandchild_ends_at_the_limit` (021) failed once
  of 8 lib runs, fast (0.3 s); probably ETXTBSY between the two script tests of that module. Not ours: note.
- `/tmp` is over quota on this machine: tests need `TMPDIR` set (the import of `lohuwika` writes there).

- 2026-12-30: full run at `35b1b736`: 4363 passed, 5 failed: 4 browser tests of `lohuwika-layout --test field`
  (no Chromium on this machine, run in CI) and `c8_c9_c10_long_run_running_percent_and_stop`. Cause of the last:
  the "long" run took only 50 s on this machine, C10 needs more than 60 s, so `sim_run` rightly waited. Test data
  of this ticket changed: `.tran 1u 2000 0 1u`; expected values unchanged.
- 2026-12-30: full run at `959acf2a`: again 4363 passed, 5 failed, this time `r5_run_longer_than_the_wait_is_polled`: run
  0.29 s, wait 0.3 s. Wait of the test now 20 ms. No other test of the ticket depends on the speed of a run.
