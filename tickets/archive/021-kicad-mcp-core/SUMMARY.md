# 021 - Summary

- Result: new crate `crates/lohuwika-mcp`, binary `lohuwika-mcp`. `serve --stdio` and `serve --http
  127.0.0.1:<port>` with `initialize`, `ping`, `tools/list`, `tools/call` (R1). KiCad 10 IPC client:
  socket search, `Ping`, `GetVersion`, fork check (R2). Tools `get_status` (R3), `kicad_get_version`,
  `lohuwika_version`. Security R4 to R6, R10: loopback only, session and owner token per start in
  user-only files, Bearer and Origin checks, permission levels, owner control channel. Version checks R7,
  stable error codes R8 (`docs/api/mcp.md`), trace R9. Spec: [docs/api/mcp.md](../../../docs/api/mcp.md).
- Merged into: dev. Version impact: Y.
- Last complete progress: `tickets/021-kicad-mcp-core/PROGRESS.md` at commit `8fd1d760`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | No MCP SDK crate; own JSON-RPC and HTTP code on `std` and `serde_json` | the Rust SDK pulls an async runtime and a web framework; the subset is small, every security check stays visible. Deviation from rd.md "choose a crate" (same result) |
| 2026-12-26 | No protobuf or NNG crate; own wire code (`proto.rs`, `nng.rs`) | 3 messages; `nng` needs the C library. Requests are compared byte for byte with `protoc` output |
| 2026-12-26 | Fixture made by `protoc` from the KiCad 10.0.8 proto files, not recorded | no KiCad on this machine; recording test `real_kicad.rs` and follow-up ticket for the real run |
| 2026-12-26 | Levels are a set, they do not include each other | rd.md names a list (`--allow read,simulate`); `edit` without `read` is possible and documented |
| 2026-12-26 | Tools `kicad_get_version`, `lohuwika_version` added | C15, C16, C18 need a KiCad tool and a LoHuWiKa tool; concrete tools stay in 022 to 028 |
| 2026-12-26 | C13 and C17 through the library (`Server::add_tool`) with a test tool | the binary has no edit tool and no tool with arguments yet; the real dispatcher and gate run |
| 2026-12-26 | `lohuwika_core::version::check_against` made public | the rule of #020 against the `api` of the found binary, no second copy |
| 2026-12-26 | Fork message `kiapi.common.commands.GetLoHuWiKaEdaInfo`, answer `LoHuWiKaEdaInfo` (fields assumed, `tests/fixtures/lohuwika_eda_info.proto`) | eda#005 defines no proto yet; eda#005 must use it or 021's side follows |
| 2026-12-26 | KiCad version text: `unsupported KiCad API version <v>; supported: KiCad 10.x` | KiCad 10 has no own API version; rd.md asks for the range |
| 2026-12-26 | State folder per process, no fallback to `/tmp`, owner and mode checked | review: another user could prepare a shared folder and swap `control-addr` |
| 2026-12-26 | New deps: `getrandom` 0.3 (tokens), `nix` (already in tree, feature `user`, `getuid`) | no portable system random source or uid in `std`; licences in THIRD_PARTY.md, no deny.toml change |

## Rejected approaches

- `rmcp` (official SDK): async runtime, axum. `prost`: needs proc macros or `protoc` at build time.
- Per-read socket timeouts: a peer sending one byte at a time kept a connection open (review); now one
  limit per exchange (`deadline.rs`).

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `04147898` (dev merged) | 3647 passed, 4 failed, 21 ignored. The 4 failures are the known `lohuwika-layout --test field` browser tests (no headless Chromium here, accepted by Dennis) |
| `cargo test -p lohuwika-mcp` (release, in that run) | lib 32, `kicad_fake` 14, `mcp_http` 8, `mcp_stdio` 24, doc 5 passed; 1 ignored (`real_kicad`) |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |
| `cargo clippy -p lohuwika-mcp --all-targets --target x86_64-pc-windows-gnu -- -D warnings` | pass (compile only) |
| `cargo deny --locked check` | advisories, bans, licenses, sources ok |
| manual: `lohuwika-mcp serve --stdio` with the real `lohuwika` of this tree, tool `lohuwika_version` | `{"api":"0.1","expected_api":"0.1","version":"0.1.0-dev"}` |

Checks: C1 `c1_initialize_and_tools_list`; C2 `c2_other_addresses_are_refused_before_any_socket`; C3
`c3_get_version_from_fake_kicad`; C4 `c4_unsupported_kicad_version`; C5 `c3_c5_get_status_with_all_peers_fine`;
C6, C19 `c6_get_status_without_kicad_and_c19_without_lohuwika`; C7, C10 `c7_c10_...`; C8 `c8_missing_or_wrong_token`,
`c8_c11_refused_requests_reach_no_tool`; C9 `c9_token_not_in_log_or_stdout`; C11 `c11_origin_is_refused_even_with_token`;
C12, C16 `c12_c16_...`, `c16_c17_arguments_of_a_tool`; C13 `c13_edit_tool_refused_and_kicad_gets_nothing`; C14, C15
`c14_...`, `c15_incompatible_lohuwika`, `c15_kicad_read_tools_work_with_incompatible_lohuwika`; C17 `c16_c17_...`;
C18 `c18_kicad_closes_during_a_call`, `c18_no_answer_hits_the_time_limit`; C20, C21 `c20_c21_...`; C22
`c22_token_files_only_for_the_current_user`, `c22_folder_of_another_user_is_refused`; C23
`c9_c23_tokens_never_printed_logged_or_sent`; C24 `c24_trace_records_the_call`; C25 `c25_no_trace_file_by_default`.
Time class: `run_tests::speed_medium::a_pipe_kept_open_by_a_grandchild_ends_at_the_limit` about 10 s (the limit).

## Test changes

None. Existing tests unchanged.

## Not verified, open points

- **No run against a real KiCad** (Done-when of eval.md): no KiCad on this machine. Follow-up ticket [334](../../334-mcp-real-kicad/rd.md) for
  Linux and Windows with KiCad 10.0.8, recording via `real_kicad.rs`. Merged anyway: 022 to 028, 042, 114 build
  on the interfaces; the fake server follows the proto files.
- Windows: only compiled here (no linker). CI windows-latest runs the tests; the KiCad fake tests are Unix only
  (named pipe server needs Windows APIs). Named pipe client, `icacls` ACL code: CI and the follow-up ticket.
- eda#005 must define `GetLoHuWiKaEdaInfo` as assumed above. Studio and emu checks (`studio#007`, `emu#003`):
  `not_checked` until those exist.
- Token files stay after a crash (dead process, new tokens on every start).
