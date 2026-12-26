# 042 - Summary

- Result: `lohuwika-mcp` layout tools (`src/layout.rs`): `layout_loops`, `layout_decoupling`,
  `layout_crossings`, `layout_dc` (level `read`) run `lohuwika_layout::run` on a copy of the live
  board and answer its `--json` text byte for byte; default `detail` `summary`; `save_baseline` and
  `compare` use the baselines of the project folder. `layout_config_set` (level `edit`) adds or
  changes `[[loop]]`, `[[decoupling]]` and `[[crossings.class]]` entries of `lohuwika-layout.toml`,
  checked against the live board, written atomically; the board is never written. New error code
  -32030 `layout_error` passes the `lohuwika layout` error line through. Spec: `docs/api/mcp.md`.
- Merged into: dev. Version impact: Y.
- Last complete progress: `tickets/042-mcp-layout-tools/PROGRESS.md` at commit `b92e3dd2`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | Call `lohuwika_layout::run` in process, not the `lohuwika` binary | the CLI calls the same function and writes its `stdout` unchanged; no LoHuWiKa install needed |
| 2026-12-26 | Board copy as in 024 (`SaveCopyOfDocument` into a private temp folder); config and baselines from the project folder of the live board | same files as the CLI (R3, R4); unsaved changes count (C9) |
| 2026-12-26 | MCP default `detail` `summary`, unlike the CLI | R5: saves context |
| 2026-12-26 | Not offered: `--config`, `--loss-out`, `--png`, `--strict`, `--save-config` | only the project config; writes outside the project folder are not wanted; `layout_config_set` replaces `--save-config` |
| 2026-12-26 | Takeover of the ticket by a new session of Dennis's AI | the first session ended about 09:00 UTC; Dennis's order, new lock ID |

## Rejected approaches

- Running the `lohuwika` binary as a child process: needs an installed, compatible LoHuWiKa and gives
  the same bytes as the in-process call.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `7d85a882` (dev merged) | 3840 passed, 4 failed, 21 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (`no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`), no Chromium on this machine, as in 024 |
| `lohuwika-mcp` in that run | lib 51, `layout_tools` 17, `kicad_checks` 21, `kicad_fake` 14, `mcp_http` 8, `mcp_stdio` 24 passed; 1 ignored (`real_kicad`) |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass |

eval checks C1 to C10 are in `crates/lohuwika-mcp/tests/layout_tools.rs` (test names start with
the check number); pairs in `docs/TEST_PAIRS.md`.

## Test changes

- TC-042-1: `c1_initialize_and_tools_list` expects the 5 layout tools and level `edit` for
  `layout_config_set`. Details: `docs/TEST_CHANGES.md`.

## Not verified, open points

- No real KiCad here: fake IPC only (real check: 334).
- Windows: GitHub Actions runs on Windows stop in `lohuwika-cli --test project_sidecar` (4 tests,
  path printed absolute on Windows, also red on `dev` before this ticket), so the `lohuwika-mcp`
  tests did not run on Windows in CI. Needs its own bug ticket.
- Field browser tests need Chromium on this machine.
