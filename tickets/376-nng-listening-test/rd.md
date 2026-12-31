# 376 - Test `listening_sends_nothing` fails now and then

- Status: in-progress
- Difficulty: easy (one test)
- Task: INT-10
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/376-nng-listening-test
- Merge into: dev
- Needs: none
- Related: 026, 340
- Decision: none
- Version impact: none

## Goal

The unit tests of `lohuwika-mcp` pass in every run. `nng::tests::listening_sends_nothing` (`crates/lohuwika-mcp/src/nng.rs`) fails
beside the other tests in about 2 of 5 runs with `socket file without a listener`, alone in 0 of 40 (measured 2026-12-31, Linux, 4 cores).

Likely reason: another test starts a program at the same time. Between `fork` and `exec` the child holds a copy of the listening socket, so
a connection still works after `drop(l)`. The program itself is not wrong.

## Requirements

- R1: The test passes in 50 runs of all unit tests of the crate at the same time as the others.
- R2: It still fails when `listening` sends a byte, and when `listening` is always true.

## Edge cases and errors

- The wait for the end of the listener has a time limit, for example 5 s.

## Affected areas

- `crates/lohuwika-mcp/src/nng.rs` (test only), `docs/TEST_CHANGES.md`.

## Out of scope

- Changes of `listening` itself.

## Decisions and assumptions

- 2026-12-31: found while testing LoHuWiKa#114. A bug in the test: change it with a `Test-Change` record.
