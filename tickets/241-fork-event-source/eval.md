# 241 - Event stream: source is the event channel of the KiCad fork - Eval

## Setup

Fork build with eda#004 and `lohuwika-mcp` from this branch. Fake event server
(script) for tests without GUI. One manual run with real KiCad and mouse
actions. Copy of `demos/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | start `lohuwika-mcp` with fake server, compatible `hello` | stream on; `get_status` `events: fork` |
| C2 | R1 | negative | fake server `hello` with `compatible: false` and a text | text shown; `get_status` `events: off`; no events forwarded |
| C5 | R2 | positive | `watch --json` | lines equal the events byte for byte |
| C9 | R5 | positive | edit over the own MCP client | event has `by: "ai"` |
| C10 | R5 | negative | edit from a second API client named `other` | `by` is `api:other`, not `ai` |

## Required tests

- `cargo test -p lohuwika-mcp`, plus all fast tests.

## Done when

- All checks and required tests pass.
