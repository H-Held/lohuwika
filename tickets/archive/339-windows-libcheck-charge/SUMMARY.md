# 339 - Summary

- Result: `lohuwika-libcheck --test charge` passes on Windows (CI run 51969062575, `windows-latest`:
  `test result: ok. 7 passed; 0 failed`; 4 failed before). The program was right: on Windows the
  tool ends console lines with `\r\n` on purpose. The 4 tests compared `\n` texts with the raw
  output; they now turn `\r\n` into `\n` first (TC-339-1). R3: the next failing Windows binaries
  got tickets 342 and 343.
- Merged into: dev. Version impact: Z.
- Last complete progress: `tickets/339-windows-libcheck-charge/PROGRESS.md` at commit `6e2445f9`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | R1: tests wrong, program right | `console_bytes` in `src/cli.rs` writes CRLF on Windows like the C++ tool in text mode; `cli.rs::console_output_uses_text_mode_line_ends` asserts it; other test files of the crate already normalise (`cli.rs`, `stimulus_codes.rs`, `toml_errors.rs`) |
| 2026-12-26 | R3: ticket 342 for `mcp_http` (state folder: `3 access entries instead of 1`), first created as 340 | first CI run of the fix (51965078794) stopped there |
| 2026-12-26 | Renumbered 340 to 342 | another session pushed a second ticket 340 (`340-kicad-cli-test-text-busy`) 2 minutes after mine and locked it; renaming my unlocked ticket was the smaller change |
| 2026-12-26 | R3: ticket 343 for `lohuwika-mcp` unit test `footprint::tests::library_tables` | after dev with 022 was merged in, the Windows job stops there, before `mcp_http` |

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `66ebba81` (dev merged) | 3914 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here) |
| `lohuwika-libcheck --test charge` in that run | `test result: ok. 7 passed; 0 failed` |
| CI 51969062575 at `66ebba81` | cargo deny and `ubuntu-latest` green; `windows-latest`: `charge` 7 passed, then `lohuwika-mcp` lib `test result: FAILED. 57 passed; 1 failed` (`footprint::tests::library_tables`, ticket 343) |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass |

## Test changes

- TC-339-1: helper `lf` in `tests/charge.rs`. Expected texts unchanged. Details: `docs/TEST_CHANGES.md`.

## Not verified, open points

- `windows-latest` is still red: 343 (footprint path text), then 342 (state folder access entries,
  possibly a product issue of the token folder protection). Binaries after those are still not run
  on Windows.
- No Windows run here (no MinGW linker); Windows only through CI.
