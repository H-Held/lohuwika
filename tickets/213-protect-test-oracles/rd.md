# 213 - Protect test oracle folders

- Status: in-progress
- Difficulty: easy (two protected files, path rule, docs)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/213-protect-oracles
- Merge into: dev
- Needs: none
- Related: 211, 212, 082, 214
- Decision: Henry, 2026-12-21 (oracle files protected, test rebuild plan 7.2)
- Version impact: none

## Goal

Reference formulas, target values and tolerances of the physics and target
tests must not change by "this looks like a bug". Put them in fixed folders and
make these folders protected files. Change needs Henry's decision, and his
session check shows every change.

## Requirements

- R1: `docs/WORKFLOW.md`, "Protected files": add `crates/*/tests/oracle/**` and
  `engine-golden/**`.
- R2: `.github/CODEOWNERS` (create if missing): same paths, owner `@H-Held`
  (no CODEOWNERS file exists yet).
- R3: `docs/TESTING.md`: rule "Oracle data only in `tests/oracle/`; test code
  reads it; no limit literal in test code".
- R4: Commit with trailer `Decision: Henry, 2026-12-21`.

## Edge cases and errors

- Other test files (`crates/*/tests/*.rs`) stay unprotected.

## Affected areas

- `docs/WORKFLOW.md`, `.github/CODEOWNERS`, `docs/TESTING.md`

## Out of scope

- Moving existing test data. Only new oracle data uses the folder.

## Decisions and assumptions

- 2026-12-21: `engine-golden/` protected too, it holds the C++ reference (assumed, matches plan 7.4).
- 2026-12-21: owner `@H-Held`, the account that owns the repository (assumed to be Henry's).
