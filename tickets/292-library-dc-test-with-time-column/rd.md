# 292 - Bug: library test with `analysis = "dc"` compares a time column with the sweep

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/292-library-dc-test-with-time-column
- Merge into: dev
- Needs: none
- Related: 012, 289
- Decision: none
- Version impact: Z

## Goal

A library test with `analysis = "dc"` and a measurement file with the columns `time[ms],i[mA]` compares seconds with the
sweep voltage. `lohuwika-libcheck check` says nothing, `lohuwika library-test` says PASS.

## Requirements

- R1: `lohuwika-libcheck check` and `library-test` refuse a measurement whose first column does not fit the analysis: time for `tran`, the unit of the sweep for `dc`.

## Edge cases and errors

- A first column without a unit: refused as today or, if today allowed, still allowed; documented.

## Affected areas

- `crates/lohuwika-spice/src/parts/bench.rs` `reference`, `crates/lohuwika-libformat/src/part/bench.rs` `check_expect_measurement`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by cleanup 289, shown by a run.
