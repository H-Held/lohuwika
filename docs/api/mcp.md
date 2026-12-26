# MCP server `lohuwika-mcp`

One local process that connects KiCad (IPC API), LoHuWiKa and AI clients over MCP.
Ticket: LoHuWiKa#021. Plan: [KICAD_FORK.md](../integration/KICAD_FORK.md) sections 3,
10 and 12. Crate: `crates/lohuwika-mcp/` (moves to its own repository later, D3).
`lohuwika-mcp` talks to KiCad only over the IPC socket. It never links KiCad or fork code.

## Start

```sh
lohuwika-mcp serve --stdio [options]                    # MCP client starts the process
lohuwika-mcp serve --http 127.0.0.1:<port> [options]    # MCP over HTTP, POST /mcp
lohuwika-mcp watch [--json] [--state-dir <dir>] [--token-file <file>]   # activity, see below
lohuwika-mcp --version [--json]
```

| Option | Meaning |
|---|---|
| `--allow <levels>` | Permission levels of the client, comma separated: `read`, `simulate`, `edit`, `git`. Default `read` |
| `--trace <dir>` | Record every MCP call ([trace.md](trace.md)). Also env `LOHUWIKA_TRACE`; `--trace` wins; empty env = off. Off by default |
| `--state-dir <dir>` | Folder for the token files. Default: one folder per process (below) |
| `--kicad-socket <path>` | KiCad API socket, with or without `ipc://`. Wins over env `KICAD_API_SOCKET` |
| `--share-activity` | The AI may read what happens in KiCad ([Activity](#activity-stream-and-log)). Off by default |
| `--log-activity` | Record KiCad activity to `<project>-lohuwika/activity/<date>.jsonl`. Off by default |

Environment: `LOHUWIKA_BIN` (path of `lohuwika`; else `lohuwika` is searched in `PATH`),
`KICAD_API_SOCKET`, `KICAD_API_TOKEN` (sent as `kicad_token`), `LOHUWIKA_TRACE`.

Exit codes: 0 done (stdio: input closed; a line that is not UTF-8 is a parse error,
not the end), 1 start failed (port in use, token files cannot
be written), 2 usage error, 130 Ctrl+C. Standard output in `--stdio` mode carries only
MCP messages. Every log line goes to standard error and starts with `lohuwika-mcp: `.

Start log (standard error):

```text
lohuwika-mcp: lohuwika-mcp 0.1.0-dev
lohuwika-mcp: session token file: <state>/session-token
lohuwika-mcp: owner token file: <state>/owner-token
lohuwika-mcp: control channel: 127.0.0.1:<port>
lohuwika-mcp: permission levels: read
lohuwika-mcp: activity sharing with the AI: off
lohuwika-mcp: activity log: ON, recording KiCad activity to <project>-lohuwika/activity/<date>.jsonl (local files only)   (only --log-activity)
lohuwika-mcp: KiCad: KiCad 10.0.8 (unmodified KiCad)
lohuwika-mcp: LoHuWiKa: LoHuWiKa 0.1.0 (api 0.1)
lohuwika-mcp: listening on http://127.0.0.1:<port>/mcp     (only --http)
```

Per tool call one line `tool <name>: ok` or `tool <name>: error <name>`; an unknown
tool name of the client is logged as `?`. Arguments and tokens are never logged.

## Security

- **Bind:** `--http` takes only `127.0.0.1:<port>`. Anything else is refused before any
  socket or file is opened, exit 2:
  `lohuwika-mcp: error: refusing to bind <host>: only 127.0.0.1 is allowed`.
  Port `0` picks a free port; the log names it.
- **Two tokens, new per start (also with `--stdio`):** 32 random bytes from the system
  random source, as 64 hex characters.
  - Session token: for AI clients over HTTP.
  - Owner token: for the human (`confirm` of LoHuWiKa#022, `watch` of LoHuWiKa#026), only
    on the control channel. Never sent to an MCP client.
  - Each token is written only to its own file. The log prints the paths, never the
    values. No answer contains a token.
  - Files: Unix mode 0600 (checked after writing), folder 0700. Windows: inheritance
    removed, access only for the SID of the current user (`icacls`). An existing file or
    link at the path is removed first; the new file is created exclusively. If the file
    cannot be protected, the server does not start (exit 1).
  - Default folder: `$XDG_RUNTIME_DIR/lohuwika-mcp/<pid>/`, else
    `$XDG_CACHE_HOME` or `~/.cache/lohuwika-mcp/<pid>/` (Linux),
    `~/Library/Caches/lohuwika-mcp/<pid>/` (macOS), `%LOCALAPPDATA%\lohuwika-mcp\<pid>\`
    (Windows). Never the shared temporary folder: without these variables the start
    fails with `no folder for the token files: set --state-dir` (exit 1).
  - The folder (also one given with `--state-dir`) must be a real folder, not a link,
    owned by the current user: else exit 1 with
    `unsafe state folder <dir>: it is a link`, `not a folder` or `owned by another user`.
    Unix: an own folder with group or other rights is set to 0700. Windows: inheritance
    removed, only the current user (read back, exactly one entry). `whoami` and `icacls`
    are taken from `%SystemRoot%\System32`, never from `PATH`. Files are removed when the
    server ends normally or with Ctrl+C; after a crash they stay, but they belong to a
    dead process.
  - **Limit:** this does not protect against a process of the same OS user. Such a
    process can read the token files. The tokens protect against other users and against
    web pages.
- **HTTP checks, in this order, before any tool runs:**
  1. Any `Origin` header (browsers always send one, native clients do not): HTTP 403,
     body `forbidden origin`. Also with a valid token.
  2. Not exactly one `Authorization: Bearer <session token>`: HTTP 401, body
     `missing or wrong token`, header `WWW-Authenticate: Bearer`. Compared in constant
     time.
  3. Path other than `/mcp`: 404 `not found`. Method other than `POST`: 405
     `method not allowed`.
  4. Body: `Content-Length` needed (411 `length required`, also for
     `Transfer-Encoding`), at most 16 MiB (413 `request too large`). Head at most 16 KiB
     and 100 header lines (431). 30 s to send the whole request and 300 s to take the
     whole answer (limits for the whole exchange, not per read). At most 32 connections
     at once (503 `too many connections`). One request per connection
     (`Connection: close`). An `Origin` header gives 403 also when the rest of the head is
     broken.
  - stdio mode needs no token: the parent process owns the pipes.
- **Permission levels:** `read`, `simulate`, `edit`, `git`. A session has exactly the
  levels of `--allow`; levels do not include each other (`--allow edit` alone cannot
  read). A tool outside the levels: error -32001
  `permission denied: tool <tool> needs level <level>, session has <levels>`
  (`<levels>` comma separated, for example `read,simulate`). KiCad gets no request.

## Control channel (owner)

TCP on `127.0.0.1`, free port, address in the log and in `<state>/control-addr`. One
JSON line per request, one per answer:

```json
{"token": "<owner token>", "command": "ping", "args": {}}
{"ok": true, "result": {"pong": true, "version": "0.1.0-dev"}}
```

Any other token, no token or a line that is not JSON: `{"ok": false, "error": "wrong token"}`.
Unknown command with the owner token: `{"ok": false, "error": "unknown command '<c>'"}`.
Request line at most 64 KiB, 10 s to send all of it, at most 16 connections at once. Commands in LoHuWiKa#021: `ping`.
Stream command `watch` (LoHuWiKa#026): after the first answer the connection stays open
and carries JSON lines, see [Activity](#activity-stream-and-log). Later
tickets add commands (`lohuwika_mcp::control::Commands::add`).

## MCP

JSON-RPC 2.0. stdio: one message per line. HTTP: Streamable HTTP, `POST /mcp`, the answer
is `application/json`; notifications get 202 with an empty body. No SSE stream, no
batches. Protocol versions: `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`; an
unknown requested version gets `2025-11-25`.

Methods: `initialize`, `ping`, `tools/list`, `tools/call`. Notifications
(`notifications/initialized`, `notifications/cancelled`) are accepted, not answered.

A successful `tools/call` answers `content` (one `text` item with the compact JSON) and
`structuredContent` (the same object), `isError: false`. A failure is a JSON-RPC error
with `code`, the exact `message` and `data.error` (stable name).

### Errors

| Code | `data.error` | Texts |
|---|---|---|
| -32700 | `parse_error` | `parse error` |
| -32600 | `invalid_request` | `invalid request` |
| -32601 | `method_not_found` | `method not found: <method>` |
| -32602 | `invalid_params` | `unknown tool '<tool>'`, `missing parameter 'name'`, `arguments must be an object`, `missing argument '<a>'`, `unknown argument '<a>'`, `argument '<a>' must be <a string, an integer, a number, a boolean, a list of strings, an object>` |
| -32001 | `permission_denied` | `permission denied: tool <tool> needs level <level>, session has <levels>` |
| -32002 | `component_unavailable` | `KiCad is not running or its API is disabled`, `LoHuWiKa not found: install it or set LOHUWIKA_BIN`, `LoHuWiKa not found at <path> (LOHUWIKA_BIN)` |
| -32003 | `component_incompatible` | `component incompatible: <text>`; `<text>` is the LoHuWiKa#020 `CompatError` text or `unsupported KiCad API version <v>; supported: KiCad 10.x` |
| -32004 | `kicad_closed` | `KiCad closed during the request` |
| -32005 | `kicad_timeout` | `KiCad did not answer within 30 s` |
| -32006 | `kicad_error` | KiCad's `error_message`, unchanged (for example `KiCad is busy and cannot respond to API requests right now`); empty: `KiCad answered <AS_STATUS>`. Unreadable answer: `unexpected answer from KiCad: <reason>` |
| -32007 | `lohuwika_error` | `LoHuWiKa gave no valid version: <reason>`, `cannot start LoHuWiKa <path>: <reason>`, `LoHuWiKa did not answer --version --json within 10 s` |
| -32020 | `activity_off` | `activity sharing is off; start with --share-activity`, `activity log is off; start with --log-activity`, `activity log folder not known yet: open the board in KiCad`, `cannot read activity log <path>: <reason>` |
| -32603 | `internal_error` | `internal error: tool <tool> failed` (the tool panicked; the server goes on) |

Argument check order: unknown names first (sorted), then each declared argument in
order: missing, then wrong type. Permission is checked before the arguments, the
arguments before the components.

### Tools of LoHuWiKa#021

| Tool | Level | Needs | Arguments | Answer |
|---|---|---|---|---|
| `get_status` | read | - | none | see below; works also without KiCad and LoHuWiKa |
| `kicad_get_version` | read | KiCad | none | `{"version": "10.0.8", "full_version": "..."}` |
| `lohuwika_version` | read | LoHuWiKa | none | `{"version", "api", "expected_api"}` |

Tools that need a component answer with its problem (-32002, -32003); the other tools
stay usable. Answers are never cut; tools with large answers follow
[trace.md](trace.md#rule-for-tools-with-large-answers).

`get_status`:

```json
{
  "lohuwika_mcp": {"version": "0.1.0-dev", "lohuwika_api": "0.1", "kicad_supported": "10.x"},
  "kicad": {"status": "ok", "message": "KiCad 10.0.8 (unmodified KiCad)", "version": "10.0.8",
            "full_version": "10.0.8", "fork": false, "fork_info": null,
            "features": ["pcb_read", "pcb_edit"]},
  "lohuwika": {"status": "ok", "message": "LoHuWiKa 0.1.0 (api 0.1)", "version": "0.1.0", "api": "0.1"},
  "studio": {"status": "not_checked", "message": "no version check yet (studio#007)"},
  "emu": {"status": "not_checked", "message": "no version check yet (emu#003)"},
  "events": "polling (PCB only)",
  "permissions": ["read"],
  "problems": []
}
```

- `kicad.status`: `ok`, `not_running` (message `KiCad is not running or its API is
  disabled`), `incompatible` (with `version`, `supported`), `error` (closed, time limit,
  KiCad status, unreadable answer).
- `kicad.fork`: `true` for lohuwika-eda; `fork_info` has `name`, `version`,
  `kicad_version`, `event_protocol`. `features`: `pcb_read`, `pcb_edit` for every
  supported KiCad, plus the `ipc_extensions` of the fork (for example `schematic_edit`).
- `lohuwika.status`: `ok`, `not_found`, `incompatible`, `error`.
- `events`: source of the [activity stream](#activity-stream-and-log): `polling (PCB only)`
  while a supported KiCad answers, else `none (no supported KiCad running)`. No schematic
  events in this mode.
- `problems`: every compatibility problem as text (unsupported KiCad, incompatible
  LoHuWiKa). Missing components are not problems; their `message` says it.
- Every call checks again: KiCad may start or stop at any time.

## Version checks

Done at start (log lines `KiCad: ...`, `LoHuWiKa: ...`) and on every `get_status`.

- **LoHuWiKa:** `lohuwika --version --json` ([VERSION.md](VERSION.md)), time limit 10 s.
  Rule and text of LoHuWiKa#020 with client `lohuwika-mcp`, its own version and the API it
  was built for (`lohuwika_core::version::API_VERSION`, now `0.1`), against the `api` and
  `version` of the binary (`lohuwika_core::version::check_against`). A good result is
  kept; a bad one is checked again on the next call.
- **KiCad:** `Ping`, `GetVersion`. Supported: KiCad 10.x (major 10). KiCad 10 has no API
  version of its own; the KiCad version is used.
- **Fork:** `kiapi.common.commands.GetLoHuWiKaEdaInfo` (eda#005). `AS_UNHANDLED` means
  unmodified KiCad. Assumed answer `kiapi.common.commands.LoHuWiKaEdaInfo { string name = 1;
  string version = 2; string kicad_version = 3; uint32 event_protocol = 4; repeated string
  ipc_extensions = 5; }` ([fixture proto](../../crates/lohuwika-mcp/tests/fixtures/lohuwika_eda_info.proto));
  eda#005 must use these names and numbers, or this side follows.
- **Studio, emu:** no check yet (`studio#007`, `emu#003`): `not_checked`.

## KiCad IPC

- Socket: `--kicad-socket`, else `KICAD_API_SOCKET`, else `<temp>/kicad/api.sock` and
  `<temp>/kicad/api-<pid>.sock` (newest first), and on Unix also `/tmp/kicad/`. Windows:
  only `%TEMP%\kicad\api.sock` (named pipe `\\.\pipe\<path>`); other names through
  `KICAD_API_SOCKET`. Unix: in the search, a socket of another user is skipped (`/tmp`
  is writable for everyone); a socket given by option or env is not checked.
- Transport: NNG REQ0 over IPC, one connection per request. Messages:
  `kiapi.common.ApiRequest` / `ApiResponse` of KiCad 10.0.8, own protobuf code, no
  KiCad code linked.
- Time limit 30 s for the whole request (also against a peer that sends slowly); no
  retry loop.
- Test fixture: `crates/lohuwika-mcp/tests/fixtures/kicad-10.0.8-session.txt`, encoded
  by `protoc` from the KiCad 10.0.8 proto files (`make-kicad-session.sh`). Manual check
  and recording against a real KiCad: `crates/lohuwika-mcp/tests/real_kicad.rs`.

## Trace

`--trace <dir>` or `LOHUWIKA_TRACE`: one record per MCP request
([trace.md](trace.md)). `tool` is the tool name for `tools/call`, else the method
(`initialize`, `tools/list`). `client` is `clientInfo.name` of `initialize`, else `mcp`.
Arguments are redacted; error records have `error_code` = `data.error`.

## Rust API for later tickets

`lohuwika_mcp::server::Server::add_tool(Tool)`: name, description, `Level`, needed
`Component`s, `Param`s (checked before the handler runs) and the handler
`Fn(&Context, &Map) -> Result<Value, McpError>`. `Context::kicad` is the KiCad client
(`KicadClient::request(type_name, bytes)`), `Context::lohuwika_bin()` the checked binary.

## Activity stream and log

LoHuWiKa#026. What happens in KiCad, live, for the human and, only when the user allows
it, for the AI. Plan: [KICAD_FORK.md](../integration/KICAD_FORK.md) section 9b. Code:
`crates/lohuwika-mcp/src/activity/`.

### Source: polling (PCB only)

- Every 200 ms: `GetOpenDocuments` (type PCB; again every 5th poll), `GetItems`
  (footprints, tracks, vias, arcs) and `GetSelection` of the open board. Read requests
  only; time limit 5 s per request.
- The difference to the last poll gives the events. The first poll of a board is the
  baseline (no event). Another board file is a new baseline.
- Latency: at most one interval plus the request time (test with the fake KiCad: median
  106 ms of 20 moves, LoHuWiKa#026 C13).
- `AS_BUSY` (for example during a drag): the poll is skipped. A drag therefore gives one
  `move` at the end. Pan and zoom change nothing and give no event.
- Limits: no schematic events; `by` is always `unknown` (polling cannot tell who changed
  an item); zones, shapes and texts are not compared. Events from the fork: LoHuWiKa#241.
- Polling starts with the first consumer: `watch`, `activity_subscribe`, `activity_read`
  or `--log-activity` (at start). It never stops before the server ends.

### Events

JSON objects, one per line. Field names of eda#004 R4:

| Field | Meaning |
|---|---|
| `t` | UTC time, ms: `2026-12-26T14:03:11.204Z` |
| `editor` | `pcb` |
| `kind` | `select`, `deselect`, `add`, `move`, `modify`, `delete`; `dropped` (below) |
| `ref` or `refs` | Reference of the footprint, or list for several items (`refs[i]` belongs to `uuids[i]`) |
| `uuid` or `uuids` | KiCad item id, or list |
| `from`, `to` | Position in mm, `[x, y]` (KiCad coordinates, y down); `move`: both; `add`: `to`; `delete`: `from` |
| `by` | `unknown` |
| `item` | Item type: `footprint`, `track`, `arc`, `via`, `pad`, ... (`item` when mixed) |
| `rot` | `move` with a new orientation: `[from, to]` in degrees |
| `changed` | `modify`: names of changed properties (`value`, `layer`, `locked`, `reference`, `width`, `start`, `end`, `mid`, `net`, `pad_stack`) |
| `net` | Net of a track, arc or via |
| `count` | `dropped`: number of lost events |

Order within one poll: `deselect`, `select`, then items in UUID order (`delete`, `add`,
`move`, `modify`).

```json
{"t":"2026-12-26T14:03:11.204Z","editor":"pcb","kind":"move","ref":"R5","uuid":"...","item":"footprint","from":[102.1,55.0],"to":[104.2,55.0],"by":"unknown"}
```

### Slow clients

The source never waits for a client. The server keeps the last 1000 events; every client
reads with its own cursor. A client more than 1000 events behind loses the oldest and
then gets one event `{"t": ..., "kind": "dropped", "count": <n>}` first. Other clients
are not affected.

### `watch` (human)

```sh
lohuwika-mcp watch [--json] [--state-dir <dir>] [--token-file <file>]
```

- Connects to the control channel of the running server with the owner token
  (`<state>/owner-token`, or `--token-file`). `--state-dir` is needed when more than one
  server runs. Works without `--share-activity`: the human can always watch.
- Prints one line per event on standard output:
  `14:03:11.204 pcb unknown move R5 (102.1, 55.0) -> (104.2, 55.0)` (UTC clock).
  Other forms: `select R5, C7`, `add R9 at (1.0, 2.0)`, `modify R9 (value)`,
  `add track 33333333 net GND`, `rot 0.0 -> 90.0`, `dropped 500 events (client too slow)`.
  `--json`: the JSON lines unchanged.
- Standard error: `lohuwika-mcp: watching KiCad (<status>); events: polling (PCB only)`.
- KiCad closes: `lohuwika-mcp: KiCad closed; event stream ended`, exit 0. Before KiCad
  is seen, `watch` waits.
- Errors, exit 1: `wrong token` (any token but the owner token; no event is sent),
  `too many watchers (maximum 4)`, `no running lohuwika-mcp found: use --state-dir <dir>`,
  `more than one lohuwika-mcp runs (<dirs>): use --state-dir <dir>`,
  `connection to lohuwika-mcp lost`, `cannot read <file>: <reason>`. Usage error: exit 2.
- Control channel protocol: request `{"token": ..., "command": "watch", "args": {}}`,
  first answer `{"ok": true, "result": {"events": "polling (PCB only)", "kicad": "<status>",
  "buffer": 1000}}`, then `{"event": {...}}` lines, last `{"end": "KiCad closed; event
  stream ended"}`. At most 4 streams. A stream line not taken within 60 s ends the stream.

### MCP tools (AI)

Only with `--share-activity`; otherwise both answer -32020
`activity sharing is off; start with --share-activity` and nothing is polled. Level
`read`; over HTTP the session token and the Origin check apply as for every tool.

| Tool | Arguments | Answer |
|---|---|---|
| `activity_subscribe` | none | `{"next": <cursor>, "buffer": 1000, "events": "polling (PCB only)", "poll_ms": 200}`; starts polling |
| `activity_read` | `since` (integer ≥ 0, cursor; default: oldest kept event), `limit` (1 to 1000, default 100), `date` (`YYYY-MM-DD`) | stream: `{"events": [...], "next": <cursor>, "source": "stream"}`; with `date`: `{"events", "next", "source": "log", "file", "warnings"}` |

- Pass `next` as `since` of the next read. A cursor after the newest event reads nothing.
- `date`: reads the day file of the project log; `since` is then the number of lines
  already read, `limit` counts events. Needs `--log-activity` (else
  `activity log is off; start with --log-activity`) and a board seen by the poller (else
  `activity log folder not known yet: open the board in KiCad`). A missing day file reads
  as empty.
- Argument errors (-32602): `argument 'limit' must be between 1 and 1000`,
  `argument 'since' must be at least 0`, `argument 'date' must be a date YYYY-MM-DD`.

### Log

- `--log-activity`: every event is appended to
  `<project folder>/<project>-lohuwika/activity/<YYYY-MM-DD>.jsonl` (UTC day; project
  folder and name from KiCad `GetOpenDocuments`). One JSON line per event, `dropped` events
  are not logged. Unix: folder 0700, file 0600. Local files only. Off by default: without
  the option no file or folder is created.
- Start line: `activity log: ON, recording KiCad activity to
  <project>-lohuwika/activity/<date>.jsonl (local files only)`; on the first write
  `activity log file: <path>`.
- Write fails: `warning: cannot write activity log <path>: <reason>` once (again only after
  a successful write); the stream goes on unchanged.
- Reading (`activity_read` with `date`): a line that is not a JSON object is skipped with
  `skipped corrupt line <n> in <file>` (answer `warnings` and server log). The file is opened
  read-only and never rewritten. A last line without line end is left for the next read.
