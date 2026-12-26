# 339 - Windows CI: `lohuwika-libcheck --test charge` fails (4 tests)

- Status: in-progress
- Difficulty: easy (line endings or path text, Windows only)
- Task: none
- Requested by: Dennis's AI (CI run 51962881267 of 337, 2026-12-26)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/339-windows-libcheck-charge
- Merge into: dev
- Needs: none
- Related: 216, 337
- Decision: none
- Version impact: Z

## Goal

Since 337 the Windows test step gets past `project_sidecar` and stops in
`lohuwika-libcheck --test charge`: `FAILED. 3 passed; 4 failed`
(`c2_charge_without_q_is_e0501`, `ddt_in_q_is_e0082`,
`q_on_another_element_is_e0004`, `explain_e0501`). These tests (from 216)
never ran on Windows before. `explain_e0501` prints
`# E0501: charge element without q`, but `starts_with` on it fails; `\r\n`
line endings are suspected, not proven.

## Requirements

- R1: Find the cause from the CI log and the code (product output or test).
- R2: Fix it so the four tests pass on Windows and stay unchanged on Linux;
  a wrong test is a recorded test change.
- R3: Check the CI log of the fixed branch for the next failing binary on
  Windows; if there is one, create a ticket for it (do not fix it here).

## Edge cases and errors

- Files checked out with `\r\n` by git on Windows (autocrlf) versus output
  written by the program.

## Affected areas

- `crates/lohuwika-libcheck` and its tests.

## Out of scope

- `.github/` (protected).

## Decisions and assumptions

- 2026-12-26: created by the coordinator from 337's open point.
