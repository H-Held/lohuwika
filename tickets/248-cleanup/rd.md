# 248 - Cleanup after 169, 170, 087, 088, 089, 220, 068, 224, 035, 160

- Status: in-progress
- Difficulty: medium (review and refactor of 10 tickets, behaviour must stay the same)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket")
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/248-cleanup
- Merge into: dev
- Needs: none
- Related: 169, 170, 087, 088, 089, 220, 068, 224, 035, 160
- Decision: none
- Version impact: none

## Goal

Keep code and tests easy to read and change. Review the last 10 tickets, then
refactor and clean up. Users see no difference.

## Requirements

- R1: Review done. `PROGRESS.md`, later `SUMMARY.md`, lists every finding with
  file, kind and result (`fixed`, `new ticket NNN`, `kept, reason`). Kinds:
  bug, duplication, dead code, naming, unclear structure, missing test,
  duplicate test, other.
- R2: Only listed findings are refactored. Behaviour unchanged: all tests pass,
  same results, same error codes and messages.
- R3: Bugs found are not fixed here. Each gets its own ticket with positive and
  negative tests.
- R4: Every merged or removed test is a recorded test change, with the test that
  still covers it. No other test change.
- R5: Files in `Affected areas` of locked tickets stay untouched. `SUMMARY.md`
  lists them for the next cleanup.

## Edge cases and errors

- No findings: allowed. `SUMMARY.md` says "no findings". Merge without code
  change.
- Refactor needs a public API, CLI, error text or file format change: do not do
  it. New ticket.
- Fork (eda): finding in upstream code: do not change it. Note it only.

## Affected areas

- Code and tests of the tickets under `Related`, and code they call.

## Out of scope

- New features, behaviour changes, bug fixes.
- Public API, CLI, error codes, error messages, file formats.
- Expected test values, tolerances, golden data.
- Dependencies, protected files.
- Fork (eda): upstream code, anything not listed in `PATCHES.md`.

## Decisions and assumptions

- 2026-12-03: cleanup every 5 merged tickets, ordered by Henry.
- 2026-12-22: 087, 088, 089 and 068 were merged before 247 ended, but 247 did not review them.
- 2026-12-22: 160 is on its way into `dev`; its engine part contains the one of 223.
- 2026-12-22: open finding C1 and the skipped files of [247](../archive/247-cleanup/SUMMARY.md) belong here too.
