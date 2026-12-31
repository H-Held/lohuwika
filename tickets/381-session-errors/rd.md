# 381 - Bug: `lohuwika session` answers notifications, uses snapshot ids twice, ends on a wrong `stop`

- Status: in-progress
- Difficulty: medium (one engine part)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#379)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/381-session-errors
- Merge into: dev
- Needs: none
- Related: 029, 074, 379
- Decision: none
- Version impact: Z

## Goal

Errors of `lohuwika session` (LoHuWiKa#074). R1, R2, R3, R4 and R5 seen in a run on 2026-12-31, the others found by reading.

## Requirements

- R1: The end time of `.tran` does not limit the sources: `V1 in 0 pulse(0 5 1m)` with `.tran 10u 5m` falls at about 6 ms today. The same for traces of random sources.
- R2: A request without `id` never gets an answer, also with wrong `params` or a wrong `expect_api`.
- R3: An id of a snapshot is never used twice.
- R4: A `stop` with wrong `params` is refused and ends nothing.
- R5: `restore` without `id` is -32602 like every missing key.
- R6: After the end of the input the time limit for the last requests and the hard end count from the same moment.
- R7: After a failed `advance`: no request can go back in time, and a later run does not stop at the old target.
- R8: Notices of the import and of a failed `advance` reach the client.
- R9: After 128 s of simulated time `advance` stops exactly at its target.
- R10: `restore` after a `set_param`: the docs say how exact it is.
- R11: The docs say that a `stop` in a file of requests ends the `advance` before it.
- Positive and negative test for every requirement that changes the program.

## Edge cases and errors

- See the requirements. A finding that cannot be shown: say so in `SUMMARY.md`.

## Affected areas

- `crates/lohuwika-cli/src/session_cmd.rs`, `crates/lohuwika-core/src/sim/circuit/` (`stepwise.rs`, `transient.rs`), `crates/lohuwika-spice/src/import/`, tests, `docs/api/session.md`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 379.

## Decisions and assumptions

- 2026-12-31: created by cleanup 379. Report: `docs/reviews/2026-12-31-379-cleanup.md` (on `dev` when 379 is merged).
