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
lohuwika-mcp confirm <call id> [--state-dir <dir>]      # owner confirms a waiting edit
lohuwika-mcp pending [--state-dir <dir>]                # owner lists waiting edits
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
| `--library <dir>` | Library of the project; [`create_part`](#tools-of-lohuwika114-new-parts) writes new parts into it |
| `--confirm on\|off` | Edit calls wait for `lohuwika-mcp confirm <call id>` ([PCB edit tools](#pcb-edit-tools-lohuwika022)). Default `on`. `--confirm=off` only on purpose |

Environment: `LOHUWIKA_BIN` (path of `lohuwika`; else `lohuwika` is searched in `PATH`),
`KICAD_CLI` (path of `kicad-cli` for `run_drc`, `run_erc`, LoHuWiKa#024, `create_part`, LoHuWiKa#114, and the images, LoHuWiKa#023),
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
lohuwika-mcp: confirm edits: on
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
    and explicit entries of other accounts removed, only the current user (read back, exactly one entry). `whoami` and `icacls`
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
tickets add commands (`lohuwika_mcp::control::Commands::add`). Stream command `watch` (LoHuWiKa#026): after the first answer the connection stays open
and carries JSON lines, see [Activity](#activity-stream-and-log). LoHuWiKa#022 (only with
`--confirm on`): `confirm` with `{"call": <call id>}` answers
`{"call": <id>, "tool": "<tool>", "confirmed": true}`, else `no pending call <id>` or
`confirm needs args {"call": <call id>}`; `pending` answers
`{"calls": [{"call", "tool", "arguments"}]}`.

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
| -32602 | `invalid_params` | `unknown tool '<tool>'`, `missing parameter 'name'`, `arguments must be an object`, `missing argument '<a>'`, `unknown argument '<a>'`, `argument '<a>' must be <a string, an integer, a number, a boolean, a list of strings, an object, a list of objects, a string or an object>` |
| -32001 | `permission_denied` | `permission denied: tool <tool> needs level <level>, session has <levels>` |
| -32002 | `component_unavailable` | `KiCad is not running or its API is disabled`, `LoHuWiKa not found: install it or set LOHUWIKA_BIN`, `LoHuWiKa not found at <path> (LOHUWIKA_BIN)` |
| -32003 | `component_incompatible` | `component incompatible: <text>`; `<text>` is the LoHuWiKa#020 `CompatError` text or `unsupported KiCad API version <v>; supported: KiCad 10.x` |
| -32004 | `kicad_closed` | `KiCad closed during the request` |
| -32005 | `kicad_timeout` | `KiCad did not answer within 30 s` |
| -32006 | `kicad_error` | KiCad's `error_message`, unchanged (for example `KiCad is busy and cannot respond to API requests right now`); empty: `KiCad answered <AS_STATUS>`. Unreadable answer: `unexpected answer from KiCad: <reason>` |
| -32007 | `lohuwika_error` | `LoHuWiKa gave no valid version: <reason>`, `cannot start LoHuWiKa <path>: <reason>`, `LoHuWiKa did not answer --version --json within 10 s` |
| -32008 | `no_document` | `no open document` (also: no PCB editor or no board open for the edit tools), `no saved schematic: <path> does not exist` |
| -32009 | `check_failed` | `kicad-cli failed with exit code <n>: <stderr>`, `kicad-cli failed with signal <n>: <stderr>` (stdout if stderr is empty; without `: ...` if both are empty), `cannot start kicad-cli <path>: <reason>`, `cannot read DRC report: <reason>`, `cannot read ERC report: <reason>`, `KiCad did not write the board copy <path>`, `cannot copy <file> for the DRC: <reason>`, `cannot copy <file>: <reason>` (ERC and images of the schematic), `cannot create a temporary folder: <reason>`; `create_part`: `no library of the project; start with --library <dir>`, `library folder <dir> does not exist`, `library.toml does not list <file>; add "parts/*.toml" to 'parts'`, `cannot use <file>: <reason>`, `cannot read <file>: <reason>`, `cannot write <file>: <reason>`, `kicad/lohuwika.kicad_sym was changed during the check; try again` |
| -32010 | `check_timeout` | `DRC did not finish within 120 s`, `ERC did not finish within 120 s`, `the check of the part did not finish within 120 s`, `the image did not finish within 120 s` |
| -32011 | `edit_refused` | an edit that is refused before any write request; texts in [PCB edit tools](#pcb-edit-tools-lohuwika022) |
| -32012 | `edit_not_confirmed` | `edit not confirmed within 60 s` |
| -32030 | `layout_error` | the error line of `lohuwika layout` unchanged, `error E07xx: <text>` (codes and texts: [layout.md](layout.md#exit-codes-and-errors)); paths name the files in the project folder (LoHuWiKa#042) |
| -32040 | `part_refused` | `error E143x: <text>`, or the report of the part check ([new parts](#tools-of-lohuwika114-new-parts), LoHuWiKa#114) |
| -32020 | `activity_off` | `activity sharing is off; start with --share-activity`, `activity log is off; start with --log-activity`, `activity log folder not known yet: open the board in KiCad`, `cannot read activity log <path>: <reason>` |
| -32603 | `internal_error` | `internal error: tool <tool> failed` (the tool panicked; the server goes on); `internal error: answer is not a JSON object` |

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

- **Finding `kicad-cli`:** `KICAD_CLI` (a relative path counts from the folder of the server), else the path the running KiCad names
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
  <copy>`. The copy has every sheet file, also those outside of the project folder, and from the project folder `.kicad_pro`,
  `.kicad_dru`, `sym-lib-table`, `fp-lib-table` (with `${KIPRJMOD}` replaced by the project folder) and drawing sheets:
  `kicad-cli` writes a `.kicad_prl` next to its input. A sheet file that cannot be read is `check_failed` with
  `cannot read sheet <file>: <reason>`; `kicad-cli` would leave it out. Every answer has the warning `schematic may have unsaved changes; ERC ran on the
  saved file`: plain KiCad gives no access to the live schematic (eda#002 will).
- **Schematic editor alone:** `eeschema` of KiCad 10.0.8 started without the project window answers no request (`no handler available for request of type
  kiapi.common.commands.Ping`). Open the schematic from the project window (LoHuWiKa#334).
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
`erc.v1.json`, the same in runs with KiCad 10.0.8 on Linux, LoHuWiKa#334):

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

### Tools of LoHuWiKa#023: images

All have level `read` and need a running KiCad and `kicad-cli`.

| Tool | Arguments | Image |
|---|---|---|
| `render_schematic_sheet` | `sheet`: path (`/`, `/power/`), page number or name, searched in this order; `scale` | one sheet of the saved schematic |
| `render_schematic_all` | `scale` | every sheet of the saved schematic, in the order of the pages |
| `render_board_layers` | `layers` (default: `F.Cu`, `B.Cu`, `F.SilkS`, `Edge.Cuts`); `area`: `x_mm`, `y_mm` (upper left corner), `width_mm`, `height_mm` in board coordinates; `scale` | layers of the live board, seen from the front; with `area` exactly this part, else the outline with 1 mm around it |
| `render_board_3d` | `side`: `top` (default), `bottom`, `left`, `right`, `front`, `back`; `zoom` (default 1); `rotation`: `X,Y,Z` in degrees | 3D view of the live board, at most 1280 x 960 px (KiCad 10.0.8 gives 1264 x 928) |

- `scale`: pixels per mm. Default: the longer side of a sheet has 2048 px, that of a board 1024 px. No image is larger than
  2048 x 2048 px; more is an error, not a smaller image.
- The answer has the images as MCP content of the type `image` (PNG, white background) after the text. Per image the text
  has `kicad_version` (of `kicad-cli`), `arguments` (of `kicad-cli`, exact), `area` in mm, `width_px`, `height_px`, `source`,
  and `sheet` (`path`, `name`, `page`), `layers` or `side`. `render_schematic_all` has them in the list `sheets`, in the
  order of the images.
- `source` is `live` for a board: a copy from KiCad with unsaved changes. For a schematic it is `saved file`, with the warning
  `schematic may have unsaved changes; the image shows the saved file`: KiCad 10 gives no live schematic.
- `kicad-cli` only gets copies in a private temporary folder, which is removed after the call: with a project next to its input
  it writes a `.kicad_prl`. The copy has all sheet files, also those outside of the project folder, the project file and the
  drawing sheets (`.kicad_wks`) next to the root.
- A sheet file that is missing or cut is an error. `kicad-cli` 10.0.8 would leave it out without a word.

Errors: `sheet '<sheet>' not found; sheets: <list>`, `sheet '<sheet>' is there more than once; sheets: <list>`, `area (<x>, <y>,
<w>, <h>) mm is outside the board (<x0>, <y0>, <x1>, <y1>) mm`, `area must have positive width and height`, `area needs the
number <key>`, `unknown key '<key>' in 'area'`, `the board has no outline on Edge.Cuts; give an area`, `layer '<layer>' not
found; layers: <list>`, `layers is empty`, `image would be <w> x <h> px; maximum is 2048 x 2048`, `scale must be above 0`, `side
must be one of top, bottom, left, right, front, back`, `zoom must be from 0.01 to 100`, `rotation must be three angles in degrees:
X,Y,Z` (all `invalid_params`); `cannot read sheet <file>: <reason>`, `two sheets have the image name '<name>'; rename one of
them` (`check_failed`).

### Tools of LoHuWiKa#042: layout analysis

The analysis of [`lohuwika layout`](layout.md) on the live board. Human uses the CLI, AI uses
MCP; both read and write the same `lohuwika-layout.toml` and the same baselines.

| Tool | Level | `lohuwika layout` tool | Arguments besides the common ones |
|---|---|---|---|
| `layout_loops` | read | `loops` | `sim` (string), `suggest` (boolean), `nets` (list of strings) |
| `layout_decoupling` | read | `decoupling` | `assign` (string `CAP:IC,...`), `reference` (boolean) |
| `layout_crossings` | read | `crossings` | - |
| `layout_dc` | read | `dc` | `ipc_check` (boolean), `delta_t` (number, K; only with `ipc_check`, default 10) |
| `layout_config_set` | edit | - | `kind`, `entry` (below) |

Common arguments of the 4 read tools, all optional: `group` (string, `--group`), `detail`
(`summary` or `full`; default **`summary`**, unlike the CLI), `save_baseline`, `compare`
(booleans). Other values of `detail`: -32602 `detail must be one of summary, full`; `delta_t`
without `ipc_check`: -32602 `delta_t needs ipc_check`. Not offered: `--config` (always the
project's file), `--loss-out`, `--png`, `--strict`, `--save-config` (use `layout_config_set`).

- **Board:** the first open board, with unsaved changes. `SaveCopyOfDocument` into a private
  temporary folder as for `run_drc` (mode 0700, removed after the call). The board file is never
  written.
- **Config:** `lohuwika-layout.toml` in the project folder (`project.path` of the open board), or
  `mspice-layout.toml` if only that exists. Paths in it (`part`) are relative to that folder.
- **Baselines:** `<project folder>/.lohuwika-layout/baseline-<tool>[-<group>].json`, the files of
  the CLI. `save_baseline` writes only there; it is the only file a read tool writes.
- **`sim`:** a path relative to the project folder. Absolute paths, `..` and links out of the
  folder: -32602 `sim must be a relative path inside the project folder`.
- **Answer:** the `--json` output of `lohuwika layout <tool>` for the copy, byte for byte, as the
  `text` item (numbers with 4 decimals, pretty printed); `structuredContent` is the same object
  parsed. `board` is the file name of the board in KiCad.
- **Errors:** order: arguments (-32602), KiCad (-32002, ...), `no open document` (-32008), then
  the analysis. An error of `lohuwika layout` is -32030 with its line, for example
  `error E0704: no baseline at '<project folder>/.lohuwika-layout/baseline-loops.json'; run with
  --save-baseline first`.
- **Trace:** every call is one record (tool name `layout_loops`, ...), as all tools.

`layout_config_set`: add an entry to the config, or change the entry with the same identity.

| `kind` | Table | Identity |
|---|---|---|
| `loop` | `[[loop]]` | `name` |
| `decoupling` | `[[decoupling]]` | `ic` and `cap`, or `ic` and `caps` |
| `crossings_class` | `[[crossings.class]]` | `name` |

- `entry`: the keys of the table as in [layout.md](layout.md#config-file-lohuwika-layouttoml).
  Values: string, number, boolean, list of strings or list of numbers. Written as `[[<table>]]`,
  identity keys first, then the other keys sorted. A new entry goes at the end, after an empty
  line; a changed entry replaces the lines of the old one (header to its last value). Comments
  and other entries stay. A new file is created when there is none.
- Checks, in order: `kind` (-32602 `kind must be one of loop, decoupling, crossings_class`), keys
  (`entry key '<k>' is not a plain TOML key`: only `A-Z a-z 0-9 _ -`), values (`entry value '<k>'
  must be a string, a number, a boolean or a list of strings or numbers`), identity (`<kind> entry
  needs '<key>'`), KiCad, open board, the old config (its `lohuwika layout` error, -32030), then the
  new config is read as `lohuwika layout` reads it and its names are checked against the live
  board (for example -32030 `error E0703: unknown pad 'X9.1'`). Any failure: the file is
  unchanged.
- The file is written next to itself and renamed over the old one: it is the old or the new file,
  never half. The board is never written.
- Answer: `{"action": "added"|"changed", "kind", "name", "config": "lohuwika-layout.toml",
  "config_sha256", "text": "<the TOML of the entry>"}`.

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

### Tools of LoHuWiKa#114: new parts

| Tool | Level | Needs | Arguments | Answer |
|---|---|---|---|---|
| `get_part_template` | read | - | `category`: short name (`opamp`) or path (`analog/opamp`) | the arguments of `create_part` for such a part; an empty text is a value to fill in |
| `create_part` | edit | `--library`, `kicad-cli` | below | `id`, `library`, `files` (of the part, written or extended, relative to the library; a new `library.toml` is in `messages`), `libcheck` (summary), `report`, `messages`, `kicad_parts` |

`create_part` makes a part in the library of the project: LoHuWiKa part file, KiCad symbol and KiCad footprint.

| File in `--library <dir>` | Content |
|---|---|
| `parts/<id>.toml` | the part ([library format](../../library/SPEC.md)) |
| `kicad/lohuwika.kicad_sym` | symbols of all created parts; a new one is added, the others stay byte for byte |
| `kicad/lohuwika.pretty/<package>.kicad_mod` | footprint. Parts with the same known package share it: a footprint that is there is used as it is |
| `library.toml` | only written when there is none; one that is there has to list `parts/<id>.toml` |

In KiCad add both libraries once under the name `lohuwika` (Preferences, Manage Symbol Libraries and Manage
Footprint Libraries). `kicad_parts` is the entry of the part for `[kicad.parts]` of the
[project file](import-kicad.md#project-file).

| Argument | Meaning |
|---|---|
| `id`, `name`, `category`, `description` | required, `[part]` of the library format |
| `source` | required: `[part.source]`, or a text: title of an estimate. At most 300 characters per text |
| `pins` | required, in the order of the model: `number` (a pad or a list of pads), `name`, `type` (`power`, `ground`, `input`, `output`, `bidirectional`, `analog`, or `no_connect`: only in the symbol), and the other keys of `[[pins]]` |
| `package` | a known package, see below. With `pads`: name of the new footprint (default: the id) |
| `pads` | pads of another package: `number`, `x_mm`, `y_mm` (right and down from the middle, seen from above), `width_mm`, `height_mm`, `shape` (`rect`, `roundrect` = default, `circle`, `oval`), `drill_mm` for a hole, smaller than width and height. A `circle` has the same width and height |
| `model` | required, `[model]` |
| `data` | more tables: `ratings`, `limits`, `parameters`, `drives`, `features`, `power`, `peaks`, `inductor`, `fuse`, `registers`, `tests`. Nothing that reads a data file |
| `power_states` | `[[power_states]]`, with `data.power` |
| `reference_layout` | `[reference_layout]`: `source` and `roles` |
| `compatible`, `quality`, `author`, `license` | optional; defaults: none, `draft`, `lohuwika-mcp create_part`, `CC-BY-4.0` |

Known packages, names as in KiCad: `SOIC` (also `SO`, `SOP`), `SSOP`, `QSOP`, `TSSOP`, `MSOP`, `VSSOP`, `LQFP`, `TQFP`,
`QFN`, `VQFN`, `WQFN`, `UQFN`, `DFN`, `VDFN`, `WDFN`, `UDFN` with
`-<pins>[-1EP]_<width>x<length>mm_P<pitch>mm[_EP<width>x<length>mm]`; `SOT-23` (`SOT-23-3`), `SOT-23-5`, `SOT-23-6`; chips from
`0402_1005Metric` to `2512_6332Metric`, also with `R_`, `C_`, `L_`, `D_`, `LED_`, `Fuse_`.
A QFP or QFN has to be square: the name of another one does not say how many pins are on which side. The pads are calculated by IPC-7351 (density
level B) from the lead sizes of the JEDEC outlines. A package with other leads needs `pads`: compare with the
datasheet before you order a board.

Before anything is written, the files are built in a private temporary folder and checked: the part as
`lohuwika-libcheck check` does, pins against pads in both directions, symbol and footprint loaded by `kicad-cli`. After
an error the library is as before. The call does not wait for `lohuwika-mcp confirm`: it overwrites nothing.

| Error (-32040 `part_refused`) | Text |
|---|---|
| E1430 | `part '<id>' already exists in <file>`, `footprint '<name>' already exists in <file>` |
| E1431 | `part id must start with 'generic_'`, `part id must be 'generic_' and 1 to 100 of a-z, 0-9 and _` |
| E1432 | `pin '<n>' in symbol but not in footprint`, `pin '<n>' in footprint but not in symbol`, `pin '<n>' in reference_layout but not in footprint` |
| E1433 | `unknown package '<name>'; give a pad list` |
| E1434 | `source text over 300 characters; cite, do not copy` |
| codes of `lohuwika-libcheck` | `the part file has errors, nothing was written`, then the report |

## PCB edit tools (LoHuWiKa#022)

Level `edit`, need KiCad. Lengths in mm, angles in degrees counter-clockwise, KiCad
coordinates (y grows downwards). Allowed coordinates -2000 to 2000 mm; widths and
diameters greater than 0 and at most 2000 mm.

| Tool | Arguments | Changes |
|---|---|---|
| `pcb_place_footprint` | `lib_id` (`<library>:<footprint>`), `ref`, `x_mm`, `y_mm`, `rotation` (default 0), `layer` (`F.Cu` default, `B.Cu`) | creates the footprint |
| `pcb_move_item` | `uuid`, `x_mm`, `y_mm`, `rotation` (footprints only; default unchanged) | footprint, track, arc or via |
| `pcb_add_track` | `net`, `layer` (`F.Cu`, `In1.Cu` to `In30.Cu`, `B.Cu`), `width_mm`, `points` (`[[x, y], ...]`, at least 2) | one track segment per pair of points |
| `pcb_add_via` | `net`, `x_mm`, `y_mm`, `diameter_mm`, `drill_mm` | one through via |
| `pcb_delete_items` | `uuids` (list; a repeated UUID counts once) | deletes the items |
| `pcb_set_field` | `uuid` (footprint), `name`, `value` | sets the field; a new user field is created hidden |

**One call, one commit.** Every call reads the board first (`GetOpenDocuments`,
`GetItemsById`, `GetItems`, `GetNets`) and checks everything. Only then it sends
`BeginCommit`, one `CreateItems`, `UpdateItems` or `DeleteItems`, and `EndCommit` with
the message `lohuwika-mcp: <tool>`. One Ctrl+Z in the editor undoes one call. Any
failure after `BeginCommit` sends `EndCommit` with `CMA_DROP`; nothing of the call stays.
KiCad keys a commit by the client name, so the server runs one edit at a time.

**Answer:**

```json
{"commit_id": "<KIID>", "created": ["<uuid>"], "deleted": ["<uuid>"],
 "changed": [{"uuid": "<uuid>", "type": "footprint", "before": {}, "after": {}}]}
```

`before` and `after`: footprint `{"x_mm", "y_mm", "rotation"}`, track and arc also
`end_x_mm`, `end_y_mm`, via `{"x_mm", "y_mm"}`, field `{"name", "value"}` (`value`
`null` when the field is new). `pcb_place_footprint` adds `not_transferred`: the
elements of the `.kicad_mod` file that were not sent (for example `zone`, `group`).
A failed call has no `commit_id`.

**Footprints.** KiCad 10.0.8 has no IPC request that loads a library footprint, and
it takes every pad, shape and text of a footprint at board coordinates from the
message. So the server reads the `.kicad_mod` itself: library from the project
`fp-lib-table`, then the global one (`KICAD_CONFIG_HOME`, else the KiCad config
folder, `10.0`), with `${KIPRJMOD}` and `${KICAD10_FOOTPRINT_DIR}`. Only libraries of
type `KiCad`. The `<path>` of `no file <path>` has the separators of the system (on
Windows `\`), also where the URI of the table has `/`. Placing and moving turn, mirror (`B.Cu`) and move all children with the
footprint.

**Confirmation** (`--confirm on`, default). After the checks the call waits. The log
names it: `call <id> waits for confirmation: tool <tool>; run: lohuwika-mcp confirm <id>`.
The owner runs `lohuwika-mcp confirm <id>` (prints `call <id> confirmed`) or
`lohuwika-mcp pending` (JSON of the waiting calls). Both read `control-addr` and
`owner-token` of `--state-dir`, else of the only state folder whose server answers; folders
that a crash left behind do not count
(none: `no running lohuwika-mcp found: use --state-dir <dir>`; more than one:
`more than one lohuwika-mcp runs (<dirs>): use --state-dir <dir>`). The AI client
never has the owner token; its session token gets `wrong token`. After a confirmation
the server reads the board and checks again, then writes. No confirmation within
60 s: error -32012, log line `call <id>: not confirmed within 60 s`, nothing written.

**Errors** (board unchanged in every case):

| Code | Text |
|---|---|
| -32602 | `argument 'lib_id' must be <library>:<footprint>`, `library and footprint in 'lib_id' must not contain '/', '\', '..' or ':'`, `argument 'layer' must be F.Cu or B.Cu`, `argument 'layer' must be a copper layer (F.Cu, In1.Cu to In30.Cu, B.Cu)`, `argument 'ref' must not be empty`, `argument '<a>' is out of range (-2000 to 2000 mm)`, `argument '<a>' must be greater than 0 and at most 2000 mm`, `argument 'points' must be a list of [x, y] points`, `argument 'points' needs at least 2 points`, `argument 'points' has two equal points in a row`, `argument 'drill_mm' must be smaller than 'diameter_mm'`, `argument 'uuids' must not be empty`, `argument 'name' must not be empty`, `argument 'value' must not be empty for the field Reference` |
| -32008 | `no open document` |
| -32011 | `item <uuid> is locked`, `the requested item ID is not present in the given document`, `net '<net>' not found`, `reference '<ref>' already exists`, `footprint '<lib_id>' not found: <reason>` (`library '<lib>' is not in fp-lib-table`, `no file <path>`, `library '<lib>' has type <type>; only KiCad libraries are supported`), `cannot read footprint '<lib_id>': <reason>`, `rotation applies only to footprints; item <uuid> is a <type>`, `pcb_move_item cannot move a <type>; it moves footprints, tracks, arcs and vias`, `item <uuid> is a <pad or field> of a footprint; edit or delete the footprint`, `pcb_delete_items cannot delete a <type>`, `item <uuid> is a <type>; pcb_set_field changes fields of footprints`, `cannot move footprint <uuid>: it has an item of type <type> that lohuwika-mcp cannot move`, `cannot turn footprint <uuid> by <angle> degrees: it has a text box` |
| -32012 | `edit not confirmed within 60 s` |
| -32004, -32005, -32006 | as above; KiCad's text unchanged, for example `the requested document <name> is not open`, `KiCad is busy and cannot respond to API requests right now` (no retry) |

Not checked against a real KiCad yet (fake KiCad of the tests:
`tests/pcb_fake/mod.rs`, items from `tests/fixtures/kicad-10.0.8-board.txt`, made by
`make-board-fixture.sh`): undo in the editor, drawing of placed footprints, `B.Cu`
mirror, `AS_BUSY` during a user edit. Recording: LoHuWiKa#334.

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
  `KICAD_API_SOCKET`. Every local user can create these names, so each connection is
  checked before the first byte: the program at the other end must run as the current user
  (Unix: peer credentials of the socket; Windows: user of the process that serves the
  pipe). In the search a server of another user is skipped; for a socket given by option or
  env the error is `unexpected answer from KiCad: the KiCad socket belongs to a program of
  another user; nothing was sent` (LoHuWiKa#351).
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
| `sim_run` | simulate | LoHuWiKa, KiCad | `analysis` (optional: `tran`, `ac`, `dc`, `op`, `noise`, `pz`, `hb`) | run object |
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
none>`; no run is kept. An unknown name: `analysis must be one of tran, ac, dc, op, noise, pz, hb`.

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
kills every running `lohuwika` (the import too) and removes the run folders. Ctrl+C also ends a
running `kicad-cli` and removes the private folders of the other tools. Results stay on disk only in the
private folder and only while the run is kept.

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
- Latency: at most one interval plus the request time. KiCad 10.0.8, 20 drags of a
  footprint, busy machine: median 177 ms, longest 241 ms (LoHuWiKa#026 C13).
- **KiCad that quits is not asked.** KiCad 10 (seen with 10.0.8) hangs for ever when a request
  arrives after its windows are closed. It removes the lock file `~<board>.kicad_pcb.lck`
  first. Without that file the poller sends nothing. It only looks whether something listens,
  until the lock file is back. Without a lock file of the project it asks again after 10 s.
  So another board outside of a project can take 10 s to be seen.
- A request of a tool in that moment (`get_status`, ...) can still make KiCad hang. End the
  KiCad process then; saved files are not affected.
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
