# 392 - Unit tests, positive and negative, for modules without their own

- Status: in-progress
- Difficulty: medium (many small tests in 11 crates)
- Task: none
- Requested by: Henry
- Locked by: H-Held
- Base: dev
- Branch: ticket/392-unit-test-pairs
- Merge into: dev
- Needs: none
- Related: 003, 210, 373, 384
- Decision: none
- Version impact: none

## Goal

Integration tests run through most modules, but many modules have no unit test. A wrong
branch or limit there shows up late, or not at all. Every such module gets fast unit tests:
valid input with a value known from outside the code, and invalid input or a limit.

## Requirements

- R1: Every module with logic of its own and without unit tests gets positive and negative
  unit tests, or a line in `PROGRESS.md` that says why not.
- R2: Every existing unit test with only valid input has a negative partner for the same
  function, if a negative case makes sense.
- R3: Expected values come from a calculation, a specification or the documentation, never
  from the output of the code.
- R4: Negative tests check the exact error code and text, or the exact limit.
- R5: No test repeats what another test already checks.
- R6: An independent reviewer, not an author, checks every new test: right function, no
  duplicate, and that the test fails when the code is broken.

## Edge cases and errors

- A test finds a bug: no fix here, no adapted value. New ticket.
- A function has no error path: the negative test checks a limit or a forbidden state.

## Affected areas

- `crates/*/src/`: only `#[cfg(test)]` code. No product code.

## Out of scope

- Product code, public API, golden and oracle data, existing expected values.
- Removing integration or end-to-end tests.

## Decisions and assumptions

- 2026-12-31: ordered by Henry.
- 2026-12-31: files that 047 and 200 change get at most a test module at the end (assumed).

## Team

- coordinator: plan, merge, full run
- writers: one agent per package, own files
- reviewer: independent agent, wrote no test
