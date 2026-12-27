# 343 - Progress

Updated: 2026-12-28 UTC

## State

Product fix, new test, test change and docs done. Windows CI of a150d6a0 (run 51971838915):
`lohuwika-mcp` lib 59 passed (`library_tables`, `native_separators` ok); the job then stops in
`mcp_http` (state folder access entries), which is ticket 342 (R3 done). The session was
interrupted on 2026-12-26 about 17:30 UTC while it waited for the full-run lock; resumed
2026-12-28, dev merged again.

## Next step

Full run; CI of the merged state; merge.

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
