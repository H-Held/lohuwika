# 021 - lohuwika-mcp core - Eval

## Setup

`cargo build -p lohuwika-mcp`. A recorded KiCad IPC session (fixture file, made
once from a running KiCad 10.0.8, no user data) replayed by a fake IPC server for
tests. One manual run against a real KiCad. MCP client: a script in the
test code. Dummy `lohuwika` stub that prints `--version --json` for version tests.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | send `initialize` and `tools/list` over stdio | valid MCP answers; `get_status` listed |
| C2 | R1 | negative | `lohuwika-mcp serve --http 0.0.0.0:7000` | exit not 0, text `refusing to bind 0.0.0.0: only 127.0.0.1 is allowed` ; no socket opened |
| C3 | R2 | positive | start against the fake IPC server | `GetVersion` answer shown in `get_status` |
| C4 | R2 | negative | fake server reports KiCad 11.0.0 | `get_status` shows `unsupported KiCad API version 11.0.0`, supported range named |
| C5 | R3 | positive | call `get_status` with all peers fine | JSON with all fields of R3, `problems` empty |
| C6 | R3 | negative | call `get_status` with KiCad not running | answer is `ok`, `kicad` field says `KiCad is not running or its API is disabled` |
| C7 | R4 | positive | HTTP request with the correct token | tool list returned |
| C8 | R4 | negative | HTTP request without token; then with a wrong token | HTTP 401 both times, body `missing or wrong token`; no tool runs |
| C9 | R4 | negative | search log and stdout of a full run for the token string | not found |
| C10 | R5 | positive | request with valid token and no `Origin` header (native client) | works |
| C11 | R5 | negative | request with `Origin: https://example.org` and valid token | HTTP 403, body `forbidden origin`; no tool runs |
| C12 | R6 | positive | start with `--allow read`; call a read tool | works |
| C13 | R6 | negative | same session calls a tool of level `edit` | MCP error `permission denied: tool <tool> needs level edit, session has read` ; KiCad receives no request |
| C14 | R7 | positive | stub `lohuwika` with api `0.1`, supported | `get_status` `problems` empty |
| C15 | R7 | negative | stub `lohuwika` with api `9.0` | `get_status` has `incompatible versions: lohuwika-mcp <v> needs LoHuWiKa api <range>, found api 9.0 (LoHuWiKa <v>). Update LoHuWiKa or lohuwika-mcp.`; tools needing LoHuWiKa answer `component incompatible: ` plus that text; read tools of KiCad still work |
| C16 | R8 | positive | call a tool with valid arguments | no error |
| C17 | R8 | negative | call a tool with a missing argument | error names the argument, for example `missing argument 'sheet'` |
| C18 | R2 | negative | kill the fake IPC server during a call | answer `KiCad closed during the request` within 30 s; process still alive |
| C19 | R7 | negative | no `lohuwika` binary, `LOHUWIKA_BIN` not set | `LoHuWiKa not found: install it or set LOHUWIKA_BIN` |
| C20 | R10 | positive | request on the control channel with the owner token | accepted |
| C21 | R10 | negative | session token, then no token, on the control channel | `wrong token` both times |
| C22 | R4, R10 | positive | permissions of both token files (Linux mode, Windows ACL) | only the current user can read them |
| C23 | R10 | negative | search stdout, stderr, log and all MCP answers of a full `--stdio` run for the owner token | not found |
| C24 | R9 | positive | `serve --trace <dir>`, one tool call | trace record with tool, redacted args, answer bytes, token estimate, time |
| C25 | R9 | negative | no `--trace`, `LOHUWIKA_TRACE` unset | no trace file written |

## Required tests

- `cargo test -p lohuwika-mcp`, plus all fast tests.

## Done when

- All checks and required tests pass. One run against real KiCad is noted in
  `SUMMARY.md`.
