# 343 - Summary

- Result: `lohuwika-mcp` shows the path of `footprint '<lib_id>' not found: no file <path>` with the
  separators of the system. On Windows it mixed `\` and the `/` of the `fp-lib-table` URI. New
  `native` in `src/footprint.rs` joins the parts of the expanded URI again. `footprint::tests::library_tables`
  passes on Windows (CI run 52189103111: `lohuwika-mcp` lib `test result: ok. 59 passed; 0 failed`).
  R3: the next failing Windows binary is `mcp_http`, ticket 342 (exists).
- Merged into: dev. Version impact: Z.
- Last complete progress: `tickets/343-windows-mcp-footprint-path/PROGRESS.md` at commit `dfa3013d`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | R1: product fix, not only the test | a Windows user should see a Windows path with one kind of separator; docs/api/mcp.md did not fix the text, now it says "the separators of the system" |
| 2026-12-26 | `Path::components` collected into a `PathBuf` | Windows reads `/` and `\` as separators and joins with `\`; on Linux and macOS `\` stays part of a name; only redundant `/` (`a//b`) goes, the same file |
| 2026-12-26 | Test expectation changed (TC-343-1) | `d.join("lib/My.pretty")` was itself mixed on Windows |
| 2026-12-28 | Resumed after an interruption (2026-12-26 about 17:30 UTC, waiting for the full-run lock) | session restart; dev merged again, no work lost |

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `74897360` (dev merged) | 3916 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here) |
| `lohuwika-mcp` lib in that run | 70 passed (with `native_separators`, `library_tables`) |
| CI 52189103111 at `74897360` | cargo deny and `ubuntu-latest` green; `windows-latest`: `lohuwika-mcp` lib 59 passed, then `mcp_http` `FAILED. 2 passed; 5 failed` (`unsafe state folder ...: 3 access entries instead of 1`, ticket 342) |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, clippy of `lohuwika-mcp` for `x86_64-pc-windows-gnu`, `cargo deny check` | pass |

New test `footprint::tests::native_separators`: positive (`/` becomes the system's separator),
negative (`\` is a separator only on Windows, elsewhere it stays in the name).

## Test changes

- TC-343-1: `library_tables` expects `d.join("lib").join("My.pretty")`. Details: `docs/TEST_CHANGES.md`.

## Not verified, open points

- `windows-latest` still red in `mcp_http`: 342 (token folder access check; security, do not loosen).
- No Windows run here (no MinGW linker); Windows only through CI.
