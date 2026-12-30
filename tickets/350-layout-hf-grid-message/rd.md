# 350 - Bug: `layout hf` names `grid_mm` in E0901 instead of `[hf] peec_grid_mm`

- Status: in-progress
- Difficulty: easy (message and a test)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/350-layout-hf-grid-message
- Merge into: dev
- Needs: none
- Related: 049, 329
- Decision: none
- Version impact: Z

## Goal

`peec::run` copies `peec_grid_mm` into the DC grid and calls `dc::solve`. A grid that is too fine then gives `E0901: grid has <n> cells; raise grid_mm`, but in `layout hf` the key to change is `[hf] peec_grid_mm`. Found by reading in cleanup 329 (finding 049-2). The text of E0901 for `layout dc` stays.

## Requirements

- R1: E0901 from `layout hf` names `peec_grid_mm`.
- R2: E0901 from `layout dc` keeps its text.
- Positive and negative test for every requirement.

## Edge cases and errors

- `--freq 0` reaches the DC code without the AC guard.

## Affected areas

- `crates/lohuwika-layout/src/peec/mod.rs`, `crates/lohuwika-layout/src/dc/mod.rs`, `crates/lohuwika-layout/tests/hf.rs`, `docs/api/layout.md`, `CHANGELOG.md`. Note: 080 works on PEEC export.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
