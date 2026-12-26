# 343 - Progress

Updated: 2026-12-26 UTC

## State

Product fix, new test, test change and docs done. Windows CI next (R3), then the full run.

## Next step

Wait for CI on `windows-latest`; ticket for the next failing binary if it has none; full run; merge.

## Decisions and assumptions

- 2026-12-26: R1: product fix. A Windows user should see a Windows path with one kind of separator.
  `fp-lib-table` URIs use `/` on every system (`${KIPRJMOD}/lib/My.pretty`), and `find` kept it, so
  the message showed `C:\...\proj/lib/My.pretty\B.kicad_mod`. New `native` joins the parts of the
  expanded URI again (`Path::components`), so Windows gets `\` only. Linux and macOS: `\` is part
  of a name there and stays; redundant `/` (`a//b`) is dropped, the same file.
- 2026-12-26: the test expectation `d.join("lib/My.pretty")` was itself mixed on Windows:
  TC-343-1.
- 2026-12-26: docs/api/mcp.md, footprints: `<path>` has the system's separators.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-mcp --lib` (Linux) | 69 passed |
| clippy of `lohuwika-mcp`, also `--target x86_64-pc-windows-gnu`; fmt | pass |

## Test changes

TC-343-1: `library_tables` expected folder (docs/TEST_CHANGES.md, board).

## Open problems

- Windows not run locally; only CI checks it.
