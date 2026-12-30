# 348 - Bug: KiCad import ignores an unreadable project file; pad warnings repeat

- Status: in-progress
- Difficulty: easy (two small changes)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/348-kicad-import-project-file-errors
- Merge into: dev
- Needs: none
- Related: 242, 329
- Decision: none
- Version impact: Z

## Goal

(1) `crates/lohuwika-spice/src/kicad/project.rs` `parts()` treats every read error of `<project>.lohuwika.toml` as "no file", so a file that exists but cannot be read (no permission, a folder of that name) drops `[kicad.parts]` without a message; E1498 "cannot read" exists for this. (2) `mod.rs` `compare_board` dedups pad numbers that are not sorted, so `pad 5 has no pin` can come twice. Found by reading in cleanup 329 (findings 242-1 and 242-7). Confirm with tests first.

## Requirements

- R1: a project file that exists but cannot be read gives E1498 `<file>: cannot read: <reason>`; a missing file stays allowed.
- R2: every W1490 pad or pin warning comes once, in natural order.
- Positive and negative test for every requirement.

## Edge cases and errors

- Permissions: the read-only case cannot be tested as root; use a folder with the file name instead.

## Affected areas

- `crates/lohuwika-spice/src/kicad/project.rs`, `crates/lohuwika-spice/src/kicad/mod.rs`, `crates/lohuwika-cli/tests/import_kicad.rs`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
