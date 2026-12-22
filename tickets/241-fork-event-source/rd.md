# 241 - Event stream: source is the event channel of the KiCad fork

- Status: blocked
- Difficulty: medium (second event source behind the stream of 026)
- Task: INT-11
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/241-fork-event-source
- Merge into: dev
- Needs: 026 (stream, log and `watch` on `dev`), eda#004 (event channel in the fork merged)
- Related: 027, eda#005
- Decision: none
- Version impact: Y

## Goal

With the fork, events come from its event channel instead of polling: also
schematic events, the client name and user undo.

## Requirements

Split from 026 on 2026-12-21. Numbers of requirements and checks as in 026.

- R1: `lohuwika-mcp` subscribes to the fork's event endpoint with the session
  token, checks the version (the `hello` message of eda#004) and re-publishes
  events. A `compatible: false` reply is shown to the user with its text and the
  stream stays off.
- R5: Events with `client` equal to the own client name get `by: "ai"`. Others
  stay `user` or `api:<name>`.

## Edge cases and errors

- Unsupported fork version: stream stays off, text from eda#005 `check_peer`.

## Affected areas

- `crates/lohuwika-mcp/`, `docs/api/` (event tools).

## Out of scope

- The fork patch (eda#004).

## Decisions and assumptions

- 2026-12-21: split from 026 (Henry: his AI decides which tickets to split).
