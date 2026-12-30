# 354 - Bug: `[[tests.expect]]` reference file gets E0091 next to its cell error

- Status: in-progress
- Difficulty: easy (order of two checks)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/354-libcheck-expect-file-utf8-after-error
- Merge into: dev
- Needs: none
- Related: 315, 329
- Decision: none
- Version impact: Z

## Goal

`crates/lohuwika-libformat/src/part/bench.rs` runs `check_utf8` on a reference measurement file always, also after `check_expect_measurement` reported an error. In `drives.rs` and `csv.rs` the UTF-8 check runs only when the other checks pass (decision of 315: "a wrong cell keeps its message and place"). So the bench path gives the cell error plus E0091 for the same file. Found by reading in cleanup 329 (finding 315-1). Confirm with a test first.

## Requirements

- R1: a reference file with a wrong cell and bytes that are not UTF-8 gives only the cell error, as for drives.
- R2: a valid reference file that is not UTF-8 still gives E0091.
- Positive and negative test for every requirement.

## Edge cases and errors

- The file is read once (it is read twice now).

## Affected areas

- `crates/lohuwika-libformat/src/part/bench.rs`, `crates/lohuwika-libcheck/tests/`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
