# 026 - Progress

Updated: 2026-12-28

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

## Next step

- Full run in the shared lock, CI, merge.

## Decisions and assumptions

- 2026-12-26: own error code `activity_off` -32020 (022 and 024 use -32008 to -32012; 025 may
  take the next ones).
- 2026-12-26: `<project>-lohuwika/` is the folder next to the project file
  (KICAD_FORK.md section 4); project folder and name come from KiCad `GetOpenDocuments`.
- 2026-12-26: times in UTC (no date crate; `lohuwika_trace::time`), also in `watch` lines and
  log file names.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo clippy -p lohuwika-mcp --all-targets --locked -- -D warnings` after the merge | ok |
| `cargo test --release --locked -p lohuwika-mcp` after the merge | all ok: lib `91 passed`, `activity` `22 passed`, `mcp_stdio` `24 passed`, `pcb_edit` `28 passed`, `kicad_checks` `21 passed`, `real_kicad` `3 ignored`, doc tests `9 passed` |

## Test changes

- TC-026-1: tool list of `c1_initialize_and_tools_list` has `activity_subscribe`, `activity_read` (R4).

## Open problems

- No real KiCad on this machine (C3, C4, C13, C14 need one): fake KiCad tests here, real run in
  LoHuWiKa#334.
