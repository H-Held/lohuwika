# 026 - Event listener and activity log - Eval

## Setup

Fork build with eda#004 and `lohuwika-eda` from this branch. Fake event server
(script) for tests without GUI. One manual run with real KiCad and mouse
actions. Copy of `demos/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | start `lohuwika-eda` with fake server, compatible `hello` | stream on; `get_status` `events: fork` |
| C2 | R1 | negative | fake server `hello` with `compatible: false` and a text | text shown; `get_status` `events: off`; no events forwarded |
| C3 | R2 | positive | real KiCad: select R5, drag it | `watch` prints a `select` line, then a `move` line with both positions, within 1 s |
| C4 | R2 | negative | pan and zoom for 5 s | no line printed |
| C5 | R2 | positive | `watch --json` | lines equal the events byte for byte |
| C6 | R3 | negative | MCP HTTP request for `activity_read` without token | HTTP 401 `missing or wrong token` |
| C20 | R3 | positive | MCP HTTP request for `activity_read` with the correct token and level `read` | HTTP 200, events returned |
| C21 | R3 | negative | `watch` with a wrong owner token | refused `wrong token`; no events printed |
| C7 | R4 | positive | start with `--share-activity`, AI client calls `activity_read` | events returned |
| C8 | R4 | negative | start without `--share-activity` | `activity_read` answers `activity sharing is off; start with --share-activity`; no events |
| C9 | R5 | positive | edit over the own MCP client | event has `by: "ai"` |
| C10 | R5 | negative | edit from a second API client named `other` | `by` is `api:other`, not `ai` |
| C11 | R6 | positive | start with `--log-activity` and make 3 edits | file `<project>-lohuwika/activity/<date>.jsonl` has 3 lines; start message says recording is on |
| C12 | R6 | negative | start without `--log-activity`, make edits | no file or folder created |
| C13 | R7 | positive | plain KiCad 10.0.8, move a footprint | event within 300 ms (median of 20 runs); `get_status` `events: polling (PCB only)` |
| C14 | R7 | negative | plain KiCad, select a symbol in the schematic | no event; `get_status` states the limit |
| C15 | R8 | positive | one client reads 10 events per second | no `dropped` event |
| C16 | R8 | negative | client stops reading, 1500 events arrive | `dropped` event with `count` 500 after it resumes; editor and stream stay responsive |
| C17 | R1 | negative | close KiCad while subscribed | `KiCad closed; event stream ended`; exit 0 |
| C18 | R6 | negative | log folder read-only | `cannot write activity log <path>: <reason>`; stream still works |
| C19 | R6 | negative | log file with one corrupt line, read it with `activity_read` | `skipped corrupt line <n> in <file>`; file SHA-256 unchanged |

## Required tests

- `cargo test -p lohuwika-eda`, plus all fast tests.

## Done when

- All checks and required tests pass.
