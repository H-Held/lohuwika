# 396 - Test `c5_budget_for_two_results_holds_two` fails sometimes under load

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/396-room-budget-test-flaky
- Merge into: dev
- Needs: none
- Related: 392
- Decision: none
- Version impact: none

## Goal

The test (`crates/lohuwika-cli/src/room.rs`) failed in 6 of 185 runs on a busy Windows machine. It probably needs two threads that really run at the same time (assumed from reading).

## Requirements

- R1: The reason is written down, with a run that shows it.
- R2: The test passes in 500 runs under load and still finds a budget that holds only one result.

## Edge cases and errors

- A longer waiting time is not a solution.

## Affected areas

- `crates/lohuwika-cli/src/room.rs`: test module, program only if it is wrong.

## Out of scope

- Size of the budget.

## Decisions and assumptions

- 2026-12-31: seen by the review of LoHuWiKa#392 while other builds ran. The test is older than 392.
