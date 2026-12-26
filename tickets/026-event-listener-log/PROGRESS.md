# 026 - Progress

Updated: 2026-12-26 07:40 UTC

## State

- Lock set (`LOCK.md` on dev). Design done, implementation starts.

## Next step

- New module folder `crates/lohuwika-mcp/src/activity/`: event model, bus with per-client
  cursor (ring of 1000), PCB poller, day log, `watch` client. Builds on `board.rs` of
  LoHuWiKa#022 once that is on dev.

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
