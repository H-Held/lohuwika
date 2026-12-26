# 021 - lohuwika-mcp core: MCP server, KiCad connection, security, version check

- Status: in-progress
- Difficulty: expert (new process, MCP and IPC protocols, security, several repositories)
- Task: INT-10, INT-15
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/021-kicad-mcp-core
- Merge into: dev
- Needs: LoHuWiKa#020: version and API version of LoHuWiKa (`lohuwika --version --json`, `check_compat`); LoHuWiKa#045: crate `lohuwika-trace`
- Related: eda#005, eda#004, studio#007, emu#003, LoHuWiKa#022
- Decision: none
- Version impact: Y

## Goal

The base of `lohuwika-mcp`: one local process that connects KiCad (IPC API),
LoHuWiKa and AI clients over MCP. All later MCP tickets (022 to 028) add tools to
it. Security (INT-15) and version checks are built in from the first release,
not added later. See [KICAD_FORK.md](../../docs/integration/KICAD_FORK.md)
sections 3, 10 and 12.

The repository `lohuwika-mcp` does not exist yet (D3). Until INT-10 starts, the
code lives in this repository as crate `crates/lohuwika-mcp/` and moves later.
(assumed; moving a crate is cheap, a licence decision stays with Henry, D3)
`lohuwika-mcp` talks to KiCad only over the IPC socket. It never links KiCad
or fork code.

## Requirements

- R1: Binary `lohuwika-mcp serve --stdio` and `lohuwika-mcp serve --http
  127.0.0.1:<port>`. Both speak MCP (`initialize`, `tools/list`, `tools/call`).
- R2: KiCad connection: find the IPC socket of the running KiCad, `Ping`,
  `GetVersion`. Supported KiCad: `10.x` (assumed, verify with the API version).
- R3: Tool `get_status` returns: KiCad version, fork or plain KiCad, available
  features (for example `schematic_edit`, `events`), LoHuWiKa version and API
  version, `lohuwika-mcp` version, and every compatibility problem.
- R4: Security, HTTP: binds to `127.0.0.1` only (any other address is refused at
  start). Random session token. Every request needs `Authorization: Bearer
  <token>`. The token is written only to a file readable by the current user,
  its path is printed. It is never printed to the log and never sent to a
  client automatically.
- R5: Security, Origin: any HTTP request that has an `Origin` header (browser
  pages always send one, native clients do not) is refused with HTTP 403 and
  body `forbidden origin`. stdio mode needs no token
  (the parent process owns it).
- R6: Security, permission levels `read`, `simulate`, `edit`, `git`. A client
  gets the levels the user gave at start (`--allow read,simulate`). Default:
  `read`. A tool above the level of the client gives MCP error `permission
  denied: tool <tool> needs level <level>, session has <levels>`.
- R7: Version checks on connect, each with an understandable result in
  `get_status`: LoHuWiKa (`lohuwika --version --json`, `check_compat` from
  LoHuWiKa#020), fork (`GetLoHuWiKaEdaInfo` when eda#005 exists, else unmodified
  KiCad), and later studio and emu (`studio#007`, `emu#003`). A
  mismatch gives the text of LoHuWiKa#020 `CompatError` and the tools of the
  affected part answer `component incompatible: <text>`. Other tools stay usable.
- R8: Every MCP error has a stable code and the exact text. Invalid tool
  arguments name the argument.

- R9: Trace (LoHuWiKa#045): `serve --trace <dir>` or `LOHUWIKA_TRACE` records
  every MCP call (tool, redacted args, answer bytes, token estimate, time,
  error). Off by default. Tools with large answers follow LoHuWiKa#045 R7
  (`detail`, paging on request, never cut silently). No hard answer size
  limit (Henry, 2026-12-08).
- R10: Two tokens, both new random values per `serve` start (also with
  `--stdio`): the session token (AI clients, R4) and the owner token (human:
  `lohuwika-mcp confirm` of #022, `watch` of #026). Each is written to its own
  file readable only by the current user. The local control channel (loopback
  only) accepts only the owner token; anything else gets `wrong token`. The
  owner token is never sent to an MCP client and never printed or logged. This
  does not protect against a process of the same OS user that reads the file;
  `docs/api/` says so. (assumed)

## Edge cases and errors

- KiCad not running: tools that need it answer `KiCad is not running or its API
  is disabled`. `get_status` still works.
- `lohuwika` not found: `LoHuWiKa not found: install it or set LOHUWIKA_BIN`. Tools
  that need LoHuWiKa answer with it. Others work.
- KiCad closes during a call: `KiCad closed during the request`. No retry
  loop, no hang (time limit 30 s per call).
- Unsupported KiCad API version: `unsupported KiCad API version <v>`,
  supported range named.

## Affected areas

- `crates/lohuwika-mcp/` (new), `Cargo.toml` workspace member, `docs/api/`
  (tool list), `README.md` compatibility table.

## Out of scope

- Concrete tools (LoHuWiKa#022 to 028). Git tools (INT-12). AI chat. Confirmation
  of edits (LoHuWiKa#022). Moving to its own repository.

## Decisions and assumptions

- 2026-12-03: Henry confirmed: `lohuwika-mcp` lives as crate
  `crates/lohuwika-mcp/` in LoHuWiKa until its own repository exists (D3).
- 2026-12-03: MCP over stdio and HTTP as in TASKS INT-10. Rust crate for MCP:
  choose a permissively licensed one; record the choice and its licence in
  `PROGRESS.md` and `THIRD_PARTY.md`.
- 2026-12-03: INT-10 lists INT-01 and RST-04 as dependencies. This ticket
  needs neither: it has no netlist and no project model. Tools that need INT-01
  are in LoHuWiKa#025.
- 2026-12-21: 022 and 026 need an owner token and a control channel that no ticket defined; R10 defines the minimum. Limit: same OS user can read the token file.
- 2026-12-22: name `lohuwika-mcp` instead of `lohuwika-eda` (Henry): the KiCad fork is called `lohuwika-eda`.
