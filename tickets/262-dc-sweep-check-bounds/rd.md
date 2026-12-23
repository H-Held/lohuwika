# 262 - `.dc` with a parameter: bound of a `.check` and equal names

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/262-dc-sweep-check-bounds
- Merge into: dev
- Needs: none
- Related: 064, 254
- Decision: none
- Version impact: Z

## Goal

With `.dc param rv 1k 3k 1k` the bound `{rv/1000}` of a `.check` uses the last value of the sweep instead of the value in the netlist. A source and a parameter with the same name are refused as given twice.

## Requirements

- R1: bounds use the value of the parameter in the netlist, documented in `docs/api/dc-sweep.md`.
- R2: a source and a parameter with the same name can be swept together; the columns have different names.

## Affected areas

- `crates/lohuwika-cli/src/dc_cmd.rs`, `crates/lohuwika-spice/src/import/sweep.rs`, docs

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
