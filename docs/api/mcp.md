# MCP server `lohuwika-mcp`

One local process that connects KiCad (IPC API), LoHuWiKa and AI clients over MCP.
Ticket: LoHuWiKa#021. Plan: [KICAD_FORK.md](../integration/KICAD_FORK.md) sections 3,
10 and 12. Crate: `crates/lohuwika-mcp/` (moves to its own repository later, D3).
`lohuwika-mcp` talks to KiCad only over the IPC socket. It never links KiCad or fork code.

## Start

```sh
lohuwika-mcp serve --stdio [options]                    # MCP client starts the process
lohuwika-mcp serve --http 127.0.0.1:<port> [options]    # MCP over HTTP, POST /mcp
lohuwika-mcp --version [--json]
```

| Option | Meaning |
|---|---|
| `--allow <levels>` | Permission levels of the client, comma separated: `read`, `simulate`, `edit`, `git`. Default `read` |
| `--trace <dir>` | Record every MCP call ([trace.md](trace.md)). Also env `LOHUWIKA_TRACE`; `--trace` wins; empty env = off. Off by default |
| `--state-dir <dir>` | Folder for the token files. Default: one folder per process (below) |
| `--kicad-socket <path>` | KiCad API socket, with or without `ipc://`. Wins over env `KICAD_API_SOCKET` |

Environment: `LOHUWIKA_BIN` (path of `lohuwika`; else `lohuwika` is searched in `PATH`),
`KICAD_CLI` (path of `kicad-cli` for `run_drc` and `run_erc`, LoHuWiKa#024),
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
Request line at most 64 KiB, 10 s to send all of it, at most 16 connections at once. Commands in LoHuWiKa#021: `ping`. Later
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
| -32008 | `no_document` | `no open document`, `no saved schematic: <path> does not exist` |
| -32009 | `check_failed` | `kicad-cli failed with exit code <n>: <stderr>`, `kicad-cli failed with signal <n>: <stderr>` (stdout if stderr is empty; without `: ...` if both are empty), `cannot start kicad-cli <path>: <reason>`, `cannot read DRC report: <reason>`, `cannot read ERC report: <reason>`, `KiCad did not write the board copy <path>`, `cannot copy <file> for the DRC: <reason>`, `cannot create a temporary folder: <reason>` |
| -32010 | `check_timeout` | `DRC did not finish within 120 s`, `ERC did not finish within 120 s` |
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

### Tools of LoHuWiKa#024: DRC and ERC

| Tool | Level | Needs | Arguments | Answer |
|---|---|---|---|---|
| `run_drc` | read | KiCad with an open board, `kicad-cli` | `severity` (optional): `all` (default), `error`, `warning` | report, see below |
| `run_erc` | read | KiCad with an open project, `kicad-cli` | as `run_drc` | report, see below |

Order of checks: `severity` (`severity must be one of all, error, warning`, -32602), KiCad
(-32002, -32003, ...), open document (`no open document`, -32008), `kicad-cli` (-32002
`kicad-cli not found: install KiCad 10 or set KICAD_CLI`, or
`kicad-cli not found at <path> (KICAD_CLI)`), then the run.

- **Finding `kicad-cli`:** `KICAD_CLI`, else the path the running KiCad names
  (`GetKiCadBinaryPath`, used only when absolute and existing), else `kicad-cli` in `PATH`.
- **`run_drc`:** the live board, with unsaved changes. `GetOpenDocuments(DOCTYPE_PCB)`, then
  `SaveCopyOfDocument` (`include_project: true`) to `<temp>/lohuwika-mcp-check-<pid>-<random>/<board
  file name>`, a new folder with mode 0700, removed after the run. KiCad 10 writes the copy's
  `.kicad_pro` (from its settings in memory) and copies the project's `.kicad_dru`; a file it did
  not write is copied from the project folder (`<project>.kicad_pro`, `<project>.kicad_dru`) under
  the copy's base name, so project rules apply. KiCad answers OK also when the save fails: the copy
  is checked on disk. Then `kicad-cli pcb drc --format json --units mm --severity-<s> --output
  <temp>/drc.json <copy>`.
- **`run_erc`:** the saved root schematic: folder from the board's project
  (`GetOpenDocuments(DOCTYPE_PCB)`) or `${KIPRJMOD}` (`ExpandTextVariables`, KiCad 10.0.7 and
  later), file name from `GetOpenDocuments(DOCTYPE_SCHEMATIC)` or `<project>.kicad_sch`. Then
  `kicad-cli sch erc --format json --units mm --severity-<s> --output <temp>/erc.json
  <schematic>`. Every answer has the warning `schematic may have unsaved changes; ERC ran on the
  saved file`: plain KiCad gives no access to the live schematic (eda#002 will).
- **The user's files:** `--save-board`, `--refill-zones` and `--exit-code-violations` are never
  passed; the copy never has the path of the original (KiCad would save the original then).
  Limit: KiCad's `SaveCopyOfDocument` itself writes the project's local settings
  (`<project>.kicad_prl`, `SaveProjectLocalSettings` in KiCad 10). Board, schematic, project and
  rules files are not written.
- **Exit code:** 0, and 5 (`ERR_RC_VIOLATIONS`), are a normal answer: findings are not an error.
  Any other exit or a crash is `check_failed` with standard error.
- **Time limit:** 120 s per `kicad-cli` run. Then the process group of `kicad-cli` is killed
  (Unix; Windows: the process) and the error is `DRC did not finish within 120 s`.
- **Log:** one line per run: `kicad-cli: <arguments>`.

Answer (`run_drc`; field names of the report from KiCad 10 `resources/schemas/drc.v1.json` and
`erc.v1.json`, to be checked against a real run in LoHuWiKa#334):

```json
{
  "clean": false,
  "counts": {"error": 1, "warning": 0},
  "findings": [
    {"severity": "error", "type": "clearance", "description": "Clearance violation (...)",
     "excluded": false, "group": "violations", "pos": {"x": 10.0, "y": 20.5},
     "items": [{"uuid": "...", "description": "Track [GND] on F.Cu", "pos": {"x": 10.0, "y": 20.5}}]}
  ],
  "severity": "all",
  "units": "mm",
  "file": "<project folder>/demo.kicad_pcb",
  "kicad_version": "10.0.8",
  "project_files": ["demo.kicad_pro", "demo.kicad_dru"],
  "warnings": []
}
```

- `findings`: DRC groups `violations`, `unconnected_items`, `schematic_parity` in this order
  (`group`); ERC findings have `sheet` (sheet path) instead of `group`. `pos` is the position of the
  first item, `null` without items. Positions in mm.
- `counts`: findings per `severity` text; `error` and `warning` are always there.
- `clean`: no finding, or only findings with `excluded: true`.
- `project_files` (only DRC): files next to the copy. Without `.kicad_pro` the warning
  `board has no project file: DRC used KiCad's default rules`.
- The report must have `coordinate_units` `mm` (if present) and the lists of the schema; else
  `cannot read DRC report: <reason>` (for example `violations is not a list`), and no findings.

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
- Messages of `run_drc` and `run_erc`: `crates/lohuwika-mcp/tests/fixtures/kicad-10.0.8-checks.txt`
  (`make-kicad-checks.sh`, protoc, inner messages only). Real run: LoHuWiKa#334.

## Trace

`--trace <dir>` or `LOHUWIKA_TRACE`: one record per MCP request
([trace.md](trace.md)). `tool` is the tool name for `tools/call`, else the method
(`initialize`, `tools/list`). `client` is `clientInfo.name` of `initialize`, else `mcp`.
Arguments are redacted; error records have `error_code` = `data.error`.

## Simulation tools

LoHuWiKa#025. Run LoHuWiKa on the open KiCad project and its project tests, read results.
LoHuWiKa runs as its own process (`lohuwika`), never linked in. Module
`crates/lohuwika-mcp/src/sim.rs`.

| Tool | Level | Needs | Arguments | Answer |
|---|---|---|---|---|
| `sim_run` | simulate | LoHuWiKa, KiCad | `analysis` (optional: `tran`, `ac`, `dc`, `op`, `noise`, `pz`) | run object |
| `sim_run_tests` | simulate | LoHuWiKa, KiCad | `filter` (optional text) | run object with `tests` |
| `sim_status` | simulate | - | `run_id` | run object |
| `sim_read_waveform` | simulate | - | `run_id`, `signal`, `max_points` (2 to 20000, default 2000) | points |
| `sim_stop` | simulate | - | `run_id` | run object, `status` `stopped` |

**How a run works.**

1. LoHuWiKa check ([Version checks](#version-checks)) before anything else. Incompatible:
   -32003 `component incompatible: <text>`, no process started.
2. Open project from KiCad: `GetOpenDocuments` of the board (project folder and name), else
   `ExpandTextVariables` of `${KIPRJMOD}` and `${PROJECTNAME}`. File `<folder>/<name>.kicad_pro`,
   else `<name>.kicad_sch`. None, a folder that is not absolute, or a name with a folder part:
   -32008 `no open document`.
3. New private folder `lohuwika-mcp-sim-<pid>-<random>` in the temporary folder of the user
   (Unix mode 0700). There `lohuwika import kicad <project> -o <name>.cir` (time limit 60 s).
   KiCad files are only read, nothing is written next to them.
4. `sim_run`: `lohuwika run --progress=json -o result.csv <name>.cir` in that folder.
   `sim_run_tests`: `lohuwika test <folder>/<name>.lohuwika.toml --netlist <name>.cir --json
   [--filter <filter>]` (without that file: the project folder, so LoHuWiKa finds the only
   project file or says why not).
5. The tool waits until the run ends, at most 60 s. It answers `running` at once when the
   estimate of LoHuWiKa (`wall_s + eta_s` of `--progress=json`, about 1 s after the start)
   is above 60 s. Then poll `sim_status`.

`analysis` must be the analysis of the netlist (its `.tran`, `.ac`, ... line; one per
netlist): else -32602 `analysis '<a>' is not in the netlist of the project; it has <.tran or
none>`; no run is kept. An unknown name: `analysis must be one of tran, ac, dc, op, noise, pz`.

**Run object.**

```json
{"run_id": "run-1", "kind": "simulation", "analysis": "tran", "status": "finished",
 "percent": 100.0, "elapsed_s": 0.04, "exit_code": 0, "checks_failed": false,
 "messages": "name      | value ...",
 "summary": {"points": 533, "x": "time", "x_start": 0.0, "x_end": 0.005,
             "signals": ["v(/out)", "v(/in)", "i(v1)"]}}
```

| Field | Meaning |
|---|---|
| `run_id` | `run-<n>`, counted from 1 per server |
| `kind` | `simulation` or `tests` |
| `analysis` | only when given |
| `status` | `running`, `finished`, `failed`, `stopped` |
| `percent` | `fraction` of `--progress=json` in percent, one decimal; `100.0` when finished; `null` before the first line and for test runs |
| `elapsed_s` | wall time since the start, until the end of the run |
| `exit_code` | exit code of `lohuwika` once it ended (`null` after a signal) |
| `checks_failed` | `sim_run`: exit code 3, a `.check` failed or a limit was exceeded; the run is complete |
| `messages` | standard error of `lohuwika` without progress lines (measurement table, warnings) |
| `summary` | `sim_run`: `points` (rows of the result), `x` (first column, `time` for `tran`), `x_start`, `x_end`, `signals` (the other columns) |
| `stage`, `error`, `code` | only `failed`: `import`, `run` or `test`; the text of LoHuWiKa unchanged; for `run` the code of the `done` line (`E1012`) |
| `tests`, `counts`, `message` | only `sim_run_tests`: see below |

A simulation error of LoHuWiKa (floating node, netlist error, import error) is a normal answer
with `status` `failed`, never a protocol error:

```json
{"status": "failed", "stage": "run", "exit_code": 1, "code": "E1012",
 "error": "rc.cir:2: error: nodes '/out', 'unconnected-_c1-pad2_', '/in', 'unconnected-_v1---pad2_' have no DC path to ground (floating)", ...}
```

**`sim_run_tests`.** `tests` has one entry per test run: `name`, `status` (`pass`, `fail`,
`error`); for `fail` also `check` (`v(/out) min`), `probe`, `measured`, `limit` (the broken
limit, `failure.limit` of [test report 1.2](test.md#test-report-12---json)), `unit`, `time`;
for `error` the `message` of LoHuWiKa. `counts`: `passed`, `failed`, `errors`. `message`:
`matched <n> tests`. `filter`: tests whose name contains the text, not case sensitive; a filter
that matches nothing gives `tests: []` and `matched 0 tests`, not an error.

**`sim_read_waveform`.** Only for a finished `sim_run`:

```json
{"run_id": "run-1", "signal": "v(/out)", "x": "time", "total_points": 533,
 "returned_points": 500, "points": [[0.0, 0.0], ..., [0.005, 0.3773]]}
```

- `signal`: a column of the result (`signals` of the summary), not case sensitive.
- Points: evenly picked by index, `round(k (n - 1) / (m - 1))`, the first and the last kept;
  all of them when there are at most `max_points`. Values as written by `lohuwika run -o`.
- Fewer points than the run has: `"truncated": true` and `"rest": "<m> of <n> points, evenly
  picked; a larger max_points (at most 20000) gives more"` ([trace.md](trace.md#rule-for-tools-with-large-answers)).
  Messages of LoHuWiKa above 256 KiB are left out the same way (`truncated`, `rest`).

**Errors** (-32602 `invalid_params` unless named):

| Text | When |
|---|---|
| `unknown run id '<id>'` | no such run (also an old one, see below) |
| `run '<id>' is not running` | `sim_stop` on an ended run |
| `run '<id>' is still running` | `sim_read_waveform` before the end |
| `run '<id>' has no waveform: it failed` (`stopped`) | `sim_read_waveform` |
| `run '<id>' is a test run; it has no waveform` | `sim_read_waveform` |
| `signal '<signal>' not found; signals: <first 20, comma separated>` | unknown column |
| `max_points must be at most 20000`, `max_points must be at least 2` | |
| `no open document` (-32008 `no_document`) | no project open in KiCad |
| `cannot start LoHuWiKa ...`, `LoHuWiKa import did not finish within 60 s`, `cannot create a temporary folder: ...` (-32007 `lohuwika_error`) | |

**Limits.** The server keeps the last 16 runs; when a new run starts, the oldest ended run and
its folder go. `sim_stop` kills the process at once. When the server ends (also by Ctrl+C) it
kills every running `lohuwika` and removes the run folders. Results stay on disk only in the
private folder and only while the run is kept.

## Rust API for later tickets

`lohuwika_mcp::server::Server::add_tool(Tool)`: name, description, `Level`, needed
`Component`s, `Param`s (checked before the handler runs) and the handler
`Fn(&Context, &Map) -> Result<Value, McpError>`. `Context::kicad` is the KiCad client
(`KicadClient::request(type_name, bytes)`), `Context::lohuwika_bin()` the checked binary.
