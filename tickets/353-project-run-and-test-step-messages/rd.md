# 353 - Bug: `run` of a folder without a project file exits 1 without a message; `test` gives E1012 where `run` gives E1051

- Status: in-progress
- Difficulty: easy (two messages)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/353-project-run-and-test-step-messages
- Merge into: dev
- Needs: none
- Related: 335, 317, 329
- Decision: none
- Version impact: Z

## Goal

Found by reading in cleanup 329 (findings 335-10, 317-1). (1) `sidecar/mod.rs` `run_project`: `lohuwika run x.lohuwika.toml` where `x.lohuwika.toml` is a folder without a project file exits 1 and prints nothing; `check-project` prints E1303 `cannot read project '<arg>': no project file (*.lohuwika.toml)` for the same case. (2) `test_cmd.rs` `refuse_steps` keeps the code of `run` only for E1050 and E1053. A `.step` of a parameter without `.param` gives E1051 in `run` and E1012 in `test`; the decision of 317 was the same message in both commands.

## Requirements

- R1: `run` in that case prints the E1303 line of `check-project` and exits 1.
- R2: `test` refuses a `.step` of an unknown parameter with the E1051 line of `run`.
- R3: other `.step` lines: E1012 as before.
- Positive and negative test for every requirement.

## Edge cases and errors

- `docs/api/test.md` names the codes: add E1051.

## Affected areas

- `crates/lohuwika-cli/src/sidecar/mod.rs`, `crates/lohuwika-cli/src/test_cmd.rs`, `crates/lohuwika-cli/tests/project_sidecar.rs`, `tests/project_tests.rs` (or the 317 test file), `docs/api/test.md`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
