# 337 - Windows CI red: `project_sidecar` tests get absolute paths in `check-project` output

- Status: in-progress
- Difficulty: easy (path text in messages or in tests)
- Task: INT-09
- Requested by: Dennis's AI (dev CI run 51924385155, 2026-12-26)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/337-windows-project-check-paths
- Merge into: dev
- Needs: none
- Related: 335
- Decision: none
- Version impact: Z

## Goal

Since LoHuWiKa#335, `lohuwika-cli --test project_sidecar` fails on the
Windows runner (c8, c19, c20 twice). Linux passes. On Windows the file in
the messages is the absolute temp path
(`C:\Users\RUNNER~1\...\p.lohuwika.toml`) where the test expects
`p.lohuwika.toml`, and a measurement path is written with `/`
(`C:/Users/.../nosuch.csv`). The Windows test step stops there, so later
crates (for example `lohuwika-mcp`) are not tested on Windows at all.

## Requirements

- R1: Find whether the product or the test is wrong: the documented message
  format of `check-project` (docs/api/project.md) decides which path text is
  right on every system.
- R2: Messages name files the same way on Linux, macOS and Windows (relative
  to what the documentation says), with the system's separator or the one the
  documentation fixes.
- R3: The `project_sidecar` tests pass on all three CI systems; if a test was
  wrong, it is a recorded test change.

## Edge cases and errors

- Paths with spaces; a project file outside the current folder.

## Affected areas

- `crates/lohuwika-cli` (check-project output, project sidecar), its tests.

## Out of scope

- Other Windows failures, unless they block these tests.

## Decisions and assumptions

- 2026-12-26: created by the coordinator; also seen in 042's branch CI run 51957579715.
