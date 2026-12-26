# 024 - Summary

- Result: `lohuwika-mcp` tools `run_drc` and `run_erc` (level `read`, `src/checks.rs`) and the
  `kicad-cli` runner (`src/kicad_cli.rs`: find, 120 s limit, process group kill). DRC on a copy of
  the live board (`SaveCopyOfDocument` into a private temp folder, project `.kicad_pro`/`.kicad_dru`
  next to it), ERC on the saved root schematic, both `--format json --units mm`. Findings with
  severity, type, description, position (mm), item UUIDs; counts; `clean`. Error codes -32008
  `no_document`, -32009 `check_failed`, -32010 `check_timeout`. Spec: `docs/api/mcp.md`.
- Merged into: dev. Version impact: Y.
- Last complete progress: `tickets/024-mcp-checks/PROGRESS.md` at commit `1d7d24bf`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | Tools registered in `cli.rs` with `Server::add_tool`, own modules; `server.rs` unchanged | 022 works in the same crate in parallel |
| 2026-12-26 | `SaveCopyOfDocument` with `include_project: true`; copy checked on disk; own copy of `.kicad_pro`/`.kicad_dru` only when KiCad did not write it | KiCad 10 source: `SavePcbCopy` writes the project copy from memory and copies the rules, and the handler answers OK even when saving fails |
| 2026-12-26 | Severity checked in the handler before KiCad (`needs: []`) | docs: arguments before components (C3 gets no IPC request) |
| 2026-12-26 | `kicad-cli` order: `KICAD_CLI`, then `GetKiCadBinaryPath` of the running KiCad, then `PATH` | the CLI of the running KiCad fits best; deviation: wrong `KICAD_CLI` gives `kicad-cli not found at <path> (KICAD_CLI)` like `LOHUWIKA_BIN` |
| 2026-12-26 | ERC schematic: project from the PCB document or `ExpandTextVariables(${KIPRJMOD}, ${PROJECTNAME})`, file name from `GetOpenDocuments(DOCTYPE_SCHEMATIC)` | plain KiCad 10 gives only the schematic file name, no folder |
| 2026-12-26 | `run_erc` always gives the unsaved warning | no live schematic on any KiCad yet (eda#002) |
| 2026-12-26 | Exit codes 0 and 5 are normal; `clean` = no finding that is not `excluded` | 5 is `ERR_RC_VIOLATIONS`; `--severity-all` includes exclusions |
| 2026-12-26 | Own fake KiCad in `tests/kicad_checks.rs` instead of extending `tests/common` | parallel 022 edits the shared fake; byte checks of the new messages against protoc (`kicad-10.0.8-checks.txt`, `make-kicad-checks.sh`) |
| 2026-12-26 | C6 compares file bytes instead of SHA-256 | same result, no hash crate |
| 2026-12-26 | nix feature `signal` (no new crate) | `killpg` for the process group on timeout |

## Rejected approaches

- ERC on a copy of the schematic files: sheets and libraries can live anywhere; `kicad-cli sch erc`
  only reads (KiCad 10 source) and writes the report to our temp folder.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `703ae479` (dev merged, final state) | 3814 passed, 4 failed, 21 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium, accepted by Dennis) |
| same at `1d7d24bf` (earlier dev) | 3679 passed, same 4 failed, 21 ignored |
| `cargo test -p lohuwika-mcp` (release, in that run) | lib 42, `kicad_checks` 21 (one `speed_slow`, 120 s), `kicad_fake` 14, `mcp_http` 8, `mcp_stdio` 24, doc 6 passed; 1 ignored (`real_kicad`) |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, clippy of the crate for `x86_64-pc-windows-gnu`, `cargo deny --locked check`, libcheck `library/` | pass; `checked 63 files: 0 errors, 0 warnings` |

Checks (`tests/kicad_checks.rs`): C1, C8, C10 `c1_c8_c10_drc_with_three_findings`; C2 `c2_clean_board_is_no_error`;
C3 `c3_unknown_severity_is_refused_before_kicad`; C4, C5 `c4_c5_erc_finding_with_position_and_warning`,
`c4_erc_clean_schematic_and_project_from_variables`; C6, C7 `c6_c7_user_files_unchanged_and_no_write_flags`; C9
`c9_kicad_cli_failure_is_a_tool_error_with_stderr`, `binary_lists_the_tools_and_uses_kicad_cli_env`; C11
`c11_time_limit_kills_kicad_cli`, `speed_slow::c11_default_limit_is_120_s`; C12
`c12_invalid_report_is_an_error_without_findings`; C13 `c13_no_board_open`; C14 `c14_project_rules_apply_to_the_copy`,
`c14_without_rules_or_project_file`. Also `kicad_cli_is_found_or_named`, `kicad_not_running`,
`save_copy_that_writes_nothing_is_an_error`, `erc_without_saved_schematic`, `level_read_is_needed`,
`requests_match_protoc`, `responses_from_protoc_decode`; unit tests in `checks.rs`, `kicad_cli.rs`.

## Test changes

- TC-024-1: `c1_initialize_and_tools_list` expects the two new tools.
- TC-024-2: fake KiCad of `kicad_fake.rs` removes its socket before it closes (race made
  `c18_kicad_closes_during_a_call` fail 2 of 11 runs). Details: `docs/TEST_CHANGES.md`.

## Not verified, open points

- **No real KiCad, no `kicad-cli` here.** Fake KiCad and fake `kicad-cli` only. eval Setup (KiCad 10.0.8,
  demo boards) and the field names of real reports: added to [334](../../334-mcp-real-kicad/rd.md) as R5, C9 to C12.
- KiCad's `SaveCopyOfDocument` itself writes the user's `<project>.kicad_prl` (`SaveProjectLocalSettings`, KiCad 10
  source). Not avoidable over the API; documented. Board, schematic, project and rules files stay unchanged.
- Windows: compiled only; time limit kills only `kicad-cli`, not its children. Flatpak KiCad has its own `/tmp`: the
  copy folder may not be reachable (334).
- Live schematic for ERC: with eda#002 (not started).
