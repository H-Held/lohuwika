# 356 - lohuwika-mcp: missing tests and duplicated code found by cleanup 329

- Status: in-progress
- Difficulty: medium (refactor of a locked crate after 025 and 026)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/356-mcp-tests-and-duplication
- Merge into: dev
- Needs: none
- Related: 021, 022, 024, 042, 340, 025, 026, 329
- Decision: none
- Version impact: none

## Goal

Cleanup 329 could not change `crates/lohuwika-mcp/` (locks of 025, 026, 343). Findings for later, with file and line in the [report](../../docs/reviews/2026-12-28-329-cleanup.md), section "lohuwika-mcp": duplicated program finder, `open_documents`, `bad_answer`, `any`, `LiveBoard::save` versus `run_drc`, four fake NNG servers in tests, test scripts left in the temp folder, dead `proto.rs` readers, and missing tests (connection limits, `more than one lohuwika-mcp runs`, commit errors, E0707, E0708, CRLF config).

## Requirements

- R1: every listed duplication is removed, behaviour unchanged (same tool answers and error texts).
- R2: every listed missing test exists, positive and negative.
- R3: unit tests leave no files in the temp folder.
- Positive and negative test for every requirement.

## Edge cases and errors

- Start only when 025 and 026 are merged, or agree with their lock holders.

## Affected areas

- `crates/lohuwika-mcp/`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
