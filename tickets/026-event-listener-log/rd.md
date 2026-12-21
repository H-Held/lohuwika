# 026 - Live event stream for humans and AI, activity log

- Status: blocked
- Difficulty: hard (concurrency, two event sources, privacy, security)
- Task: INT-11
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/026-event-listener-log
- Merge into: dev
- Needs: LoHuWiKa#021: lohuwika-eda core with MCP server, token and permission levels; eda#004: event channel in the fork merged
- Related: LoHuWiKa#027, eda#005
- Decision: none
- Version impact: Y

## Goal

A human can watch what happens in KiCad live, for example "user selected R5,
then moved it from (102.1, 55.0) to (104.2, 55.0)", and so can the AI.
Listener, local stream and log live in `lohuwika-eda`. The event source is the
fork's event channel (eda#004). Format of events: field list of eda#004 R4.
Design: section 9b of [KICAD_FORK.md](../../docs/integration/KICAD_FORK.md).

## Requirements

- R1: `lohuwika-eda` subscribes to the fork's event endpoint with the session
  token, checks the version (the `hello` message of eda#004) and re-publishes
  events. A `compatible: false` reply is shown to the user with its text and the
  stream stays off.
- R2: `lohuwika-eda watch` prints every event as one readable line, live, for
  a human. Example: `14:03:11.204 pcb user move R5 (102.1, 55.0) -> (104.2,
  55.0)`. Option `--json` prints the JSON lines unchanged.
- R3: Security: `watch` and the MCP stream need the owner token (human, #021
  R10) or an MCP client with level `read`. Without it the stream is refused (LoHuWiKa#021 R4).
- R4: MCP tools `activity_subscribe` and `activity_read(since, limit)` (level
  `read`). The AI gets events only after the user enabled it
  (`--share-activity`). Default off.
- R5: Events with `client` equal to the own client name get `by: "ai"`. Others
  stay `user` or `api:<name>`.
- R6: Activity log, JSON lines, one file per day:
  `<project>-lohuwika/activity/<date>.jsonl`. Off by default. When on, a visible
  line at start says so. Local files only.
- R7: Fallback on unmodified KiCad (no `GetLoHuWiKaEdaInfo`): polling of
  `GetSelection` and `GetItems` for the PCB every 200 ms. Reported in
  `get_status` as `events: polling (PCB only)`. Latency at most 300 ms. No
  schematic events in this mode.
- R8: A slow human or AI client never blocks the stream: per client buffer of
  1000 events, then oldest dropped with a `dropped` event.

## Edge cases and errors

- KiCad closed while subscribed: `KiCad closed; event stream ended` and a clean
  stop, exit code 0 for `watch`.
- Unsupported fork version: stream stays off, text from eda#005 `check_peer`.
- Log folder not writable: warning `cannot write activity log <path>: <reason>`,
  stream keeps working, nothing else changes.
- Corrupt line in an old log file when reading: skipped with warning
  `skipped corrupt line <n> in <file>`; the file is never rewritten.

## Affected areas

- `crates/lohuwika-eda/`, `docs/api/` (event tools).

## Out of scope

- The fork patch (eda#004). File watcher with semantic diff (separate later
  ticket, rest of INT-11). Step log and undo (LoHuWiKa#027). Follow view,
  narration.

## Decisions and assumptions

- 2026-12-03: the AI does not see user actions unless the user enables it
  (privacy, section 9b). The human can always watch.
