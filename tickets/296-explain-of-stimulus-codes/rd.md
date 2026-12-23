# 296 - Bug: `explain` does not know the codes E0260 to E0273

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/296-explain-of-stimulus-codes
- Merge into: dev
- Needs: none
- Related: 012, 288, 289
- Decision: none
- Version impact: Z

## Goal

The error E0267 says `run lohuwika-libcheck explain E0267`. The answer is "unknown code". The same for the other codes of stimulus files.

## Requirements

- R1: Every code from E0260 to E0273 that a program prints has a text in `explain`, in `library/docs/errors/` and in the lists.
- R2: A test finds a code in the source that has no `explain` text.

## Edge cases and errors

- The guard tests of the code list need a recorded test change for the new count.

## Affected areas

- `crates/lohuwika-libformat/src/diag.rs` `CODES`, `library/docs/errors/`, `library/docs/ERRORS.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by cleanup 289, shown by a run.
