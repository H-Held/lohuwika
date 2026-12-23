# 317 - Bug: `lohuwika test` ignores `.step` and says PASS

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/317-project-test-ignores-step
- Merge into: dev
- Needs: none
- Related: 141, 291, 313
- Decision: none
- Version impact: Z

## Goal

`lohuwika test` runs only the value of `.param` when the netlist has `.step`, and says PASS, exit 0, without a message. With
`list 9k 20k` no value of the list was tested. `lohuwika run` does all steps.

## Requirements

- R1: Every step is tested, a failure names the step; or, if that does not fit the format, `.step` is an exact error with the line. Decide and document.
- R2: The JSON and JUnit outputs of `test` stay valid.

## Edge cases and errors

- Several `.step` lines.
- `.step` in an included file.

## Affected areas

- `crates/lohuwika-cli/src/test_cmd.rs`, `docs/api/test.md`, `docs/api/step.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B3 of the cleanup 313. Exact inputs and outputs: `docs/reviews/2026-12-23-313-cleanup.md`.
