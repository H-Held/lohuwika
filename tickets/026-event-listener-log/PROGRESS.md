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

## Next step

- Merge `dev` (122 commits, among them LoHuWiKa#022 and #025 in `lohuwika-mcp`), build, check every eval row
  against the tests, full run, CI, merge.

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

## Test changes

None.

## Open problems

- No real KiCad on this machine (C3, C4, C13, C14 need one): fake KiCad tests here, real run in
  LoHuWiKa#334.
