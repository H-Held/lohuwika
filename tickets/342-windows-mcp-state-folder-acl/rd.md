# 342 - Windows CI: `lohuwika-mcp --test mcp_http` fails, state folder has 3 access entries

- Status: in-progress
- Difficulty: medium (Windows ACLs; security check of the token folder, may be a product bug)
- Task: INT-10
- Requested by: Dennis's AI (CI run 51965078794 of 339, 2026-12-26)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/342-windows-mcp-state-folder-acl
- Merge into: dev
- Needs: none (343 first, or the Windows job stops before `mcp_http`)
- Related: 021, 337, 338, 339
- Decision: none
- Version impact: Z

## Goal

Since 339 the Windows test step gets past `lohuwika-libcheck` and stops in
`lohuwika-mcp --test mcp_http`: `FAILED. 2 passed; 5 failed`
(`c8_missing_or_wrong_token`, `c11_origin_is_refused_even_with_token`,
`c7_c10_correct_token_without_origin_works`, `c9_token_not_in_log_or_stdout`,
`http_wrong_path_and_method`). These tests never ran on Windows CI before.
Each fails at `tests/common/mod.rs:353` because the server does not start:

`lohuwika-mcp: error: unsafe state folder C:\Users\RUNNER~1\AppData\Local\Temp\lohuwika-mcp-tests\c8-9688\state: 3 access entries instead of 1`

The message comes from `restrict` in `crates/lohuwika-mcp/src/token.rs`: after
`icacls /inheritance:r /grant:r *<sid>:<rights>` it counts `:(` in the
`icacls` listing and expects exactly 1. On the runner 3 entries remain
(explicit entries of the temp folder, or the count also matches other lines of
the listing; not checked).

## Requirements

- R1: Find the cause from the `icacls` output on Windows (which 3 entries, or
  whether the count is wrong).
- R2: The state folder and token files are readable and writable only by the
  current user on Windows (docs/api/mcp.md), and the server starts on the
  GitHub Windows runner. If the product leaves other users' entries, it is a
  product bug: remove them, do not relax the check.
- R3: The 5 tests pass on `windows-latest`; Linux unchanged. Then check the CI
  log for the next failing Windows binary; if there is one, create a ticket for
  it (do not fix it there).

## Edge cases and errors

- Folder below a temp folder with explicit (not inherited) entries for SYSTEM
  or Administrators.
- `icacls` output in another language.

## Affected areas

- `crates/lohuwika-mcp/src/token.rs`, its tests.

## Out of scope

- `.github/` (protected). The port race of `c2` (338).

## Decisions and assumptions

- 2026-12-26: created by 339 (R3: next failing Windows binary) as 340; renumbered to 342 the same day,
  because 340 was given a second time (`340-kicad-cli-test-text-busy`, already locked).
