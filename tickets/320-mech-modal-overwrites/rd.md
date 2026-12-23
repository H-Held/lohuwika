# 320 - Bug: `lohuwika mech modal --png-dir` can replace its config and its JSON

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/320-mech-modal-overwrites
- Merge into: dev
- Needs: none
- Related: 103, 313
- Decision: none
- Version impact: Z

## Goal

The images of `mech modal --png-dir` can replace the file of `--config`: `--config q/mode_01.png --png-dir q` ends with exit 0 and the
config is an image. `--json p/mode_01.png --png-dir p` leaves only one of two results.

## Requirements

- R1: An image never replaces an input or another output: usage error, exit 2, nothing is written.
- R2: The same check for every other output of `lohuwika mech`.

## Edge cases and errors

- Other spellings of the same path, links, case on Windows: the existing check of `run -o`.

## Affected areas

- `crates/lohuwika-cli/src/mech_cmd.rs`, `docs/api/mech.md` or the page with that content.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B9 of the cleanup 313. Exact inputs and outputs: `docs/reviews/2026-12-23-313-cleanup.md`.
