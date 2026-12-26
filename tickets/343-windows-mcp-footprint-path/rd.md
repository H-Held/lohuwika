# 343 - Windows CI: `lohuwika-mcp` unit test `footprint::tests::library_tables` fails (path separators)

- Status: in-progress
- Difficulty: easy (path text in one message or its test)
- Task: INT-10
- Requested by: Dennis's AI (CI run 51969062575 of 339, 2026-12-26)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/343-windows-mcp-footprint-path
- Merge into: dev
- Needs: none
- Related: 022, 339, 342
- Decision: none
- Version impact: Z

## Goal

Since 339 the Windows test step gets past `lohuwika-libcheck`. With 022 on
`dev` it now stops in the unit tests of `lohuwika-mcp` (`src/lib.rs`):
`FAILED. 57 passed; 1 failed`, `footprint::tests::library_tables`
(`crates/lohuwika-mcp/src/footprint.rs:1518`):

```text
  left: "no file C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\lohuwika-mcp-fp-8724/lib/My.pretty\\B.kicad_mod"
 right: "no file C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\lohuwika-mcp-fp-8724\\lib/My.pretty\\B.kicad_mod"
```

The program expands `${KIPRJMOD}/lib/My.pretty` from the `fp-lib-table` and
keeps the `/` of the URI; the test builds the expected path with
`d.join("lib/My.pretty")`, which puts `\` before `lib` on Windows. The
`mcp_http` failures of 342 come after this binary and are not reached now.

## Requirements

- R1: Decide from docs/api/mcp.md and KiCad's `fp-lib-table` rules which path
  text the message shows (as expanded, or with the system's separator).
- R2: The test passes on `windows-latest`, Linux unchanged; a wrong test is a
  recorded test change, a wrong message a product fix with a positive and a
  negative test.
- R3: Check the CI log for the next failing Windows binary; if there is one
  and it has no ticket yet, create one (do not fix it there).

## Edge cases and errors

- URI with `\` written by KiCad on Windows; URI with `${KICAD10_FOOTPRINT_DIR}`.

## Affected areas

- `crates/lohuwika-mcp/src/footprint.rs`.

## Out of scope

- `.github/` (protected). The state folder entries of 342.

## Decisions and assumptions

- 2026-12-26: created by 339 (R3: next failing Windows binary after the merge of 022).
