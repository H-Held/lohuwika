# 026 - Progress

Updated: 2026-12-30

## State

- Lock set (`LOCK.md` on dev). Design done.
- Commits of the first session (not recorded here before): `8d0b8283` activity stream, poller, day log, `watch`
  (wip); `47e69c1d` tests against a fake KiCad PCB editor; `a5458915` docs (`docs/api/mcp.md`, TEST_PAIRS,
  CHANGELOG, TASKS); `e0007002` (unpushed until the takeover) adds R12, C24, C25 to ticket 334 for the real
  KiCad checks.
- 2026-12-28: takeover by a new session of Dennis's AI on Dennis's order (lock 20261227T233523Z-8a52b315,
  old lock 20261226T073523Z-281d4ddb, session ended 2026-12-26 about 09:00 UTC). The worktree had no uncommitted
  changes; `e0007002` is pushed with this commit.

- 2026-12-28: `dev` merged (`f60a2bc8`, 122 commits with LoHuWiKa#022, #024, #042). Conflicts resolved by
  keeping both: `cli.rs` (activity and `--confirm`, tools of 026, checks, layout and PCB edit), error code
  -32020 next to -32008 to -32012 and -32030, `mcp.md`, CHANGELOG, TASKS, 334 eval (C9 to C12 of 024, then C24,
  C25). Tool order: built-in, `activity_subscribe`, `activity_read`, then the tools of 024, 042, 022.
- Review: every eval row has a test (C3, C4, C5, C6, C7, C8, C11, C12, C14, C16 to C21 with a fake KiCad; C15 in
  `activity/bus`); C3, C4, C13, C14 against a real KiCad are R12, C24, C25 of ticket 334. No `unwrap` or panic in
  library code, no TODO.
- TC-026-1: the first session changed the expected tool list of `mcp_stdio::c1_initialize_and_tools_list` in
  `47e69c1d` without a record; recorded now in all places.

- 2026-12-30: takeover on Dennis's explicit order (lock 20261230T220027Z-03e5dbb4, old lock 20261227T233523Z-8a52b315,
  session ended 2026-12-28). `dev` merged. All checks that need a real KiCad ran here, see "Real KiCad". C17 failed
  there first and is fixed.

## Next step

- Merge `dev` after 025, full run, CI, merge.

## Real KiCad (2026-12-30)

KiCad 10.0.8 (Arch package, unpacked, not installed), Linux, virtual screen, mouse and keys by `xdotool`. Copy of
`examples/kicad-rc`, resistor renamed to R5. Binary with the fix of C17.

| Check | Result |
|---|---|
| C3 | click: `select R5`; drag: `move R5 (10.0, 20.0) -> (12.0, 20.0)`, both within 1 s |
| C4 | 5 s pan and zoom, view moved: no line |
| C5 | 3 rotations: 3 JSON lines, `by` `unknown` |
| C7, C11 | `activity_read` gives the events; day file with one line per event |
| C12, C18, C19 | pass (binary before the fix, code not changed since) |
| C13 | 20 of 20 drags, median 177 ms, 151 to 241 ms, during a full test run; `polling (PCB only)` |
| C14 | symbol R1 selected in the schematic editor: no event; `get_status` `polling (PCB only)` |
| C17 before the fix | 3 of 3: KiCad window gone, process hangs, `watch` never ends. Without polling 3 of 3 end after 2.1 to 2.4 s |
| C17 after the fix | 8 of 8 (`pcbnew`), also with unsaved changes, project manager alone, manager with editors: KiCad ends after 0.6 to 4.5 s, message, exit 0 |
| Board closed and opened again in the project manager, 2 times | events come again |

Cause of the hang, from reading the KiCad source: `KINNG_REQUEST_SERVER::listenThread` waits for the reply without a
look at the shutdown flag; `Stop()` joins that thread. Same code in 10.0.9, changed on KiCad `master`.

## Decisions and assumptions

- 2026-12-26: own error code `activity_off` -32020 (022 and 024 use -32008 to -32012; 025 may
  take the next ones).
- 2026-12-26: `<project>-lohuwika/` is the folder next to the project file
  (KICAD_FORK.md section 4); project folder and name come from KiCad `GetOpenDocuments`.
- 2026-12-26: times in UTC (no date crate; `lohuwika_trace::time`), also in `watch` lines and
  log file names.

- 2026-12-30: the poller asks only while the lock file of the board exists. Rejected: ask less often (hang gets rarer,
  not impossible); treat no answer as the end (`watch` ends, KiCad still hangs).
- 2026-12-30: open project without a board: one request, then only a look at the lock files.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo clippy -p lohuwika-mcp --all-targets --locked -- -D warnings` after the merge | ok |
| `cargo test --release --locked -p lohuwika-mcp` after the merge | all ok: lib `91 passed`, `activity` `22 passed`, `mcp_stdio` `24 passed`, `pcb_edit` `28 passed`, `kicad_checks` `21 passed`, `real_kicad` `3 ignored`, doc tests `9 passed` |

## Test changes

- TC-026-1: tool list of `c1_initialize_and_tools_list` has `activity_subscribe`, `activity_read` (R4).

## Open problems

- Windows: the fix is not tested with a real KiCad there (LoHuWiKa#334).
- Every tool request can hit a KiCad that quits; only polling did it nearly always. Limit in `docs/api/mcp.md`.
