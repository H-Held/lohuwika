# 324 - Bug: `lohuwika robust` ignores `.step` without a message

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/324-robust-ignores-step
- Merge into: dev
- Needs: none
- Related: 156, 300, 317, 322
- Decision: none
- Version impact: Z

## Goal

(B2) An RC low-pass with `.step param r list 1k 100k` and a `.check`: `lohuwika run` fails step 2 (E1001), `lohuwika robust` says
`baseline | pass` with exit code 0 and tests only the first value. Full netlists and outputs: `docs/reviews/2026-12-23-322-cleanup.md`.

## Requirements

- R1: `robust` with `.step` is an error that names `.step`, as in `lohuwika fit`, or tests every step. No silent pass.

## Edge cases and errors

- `.step` over a temperature, `.dc` and `.ac` keep their messages of 300.

## Affected areas

- `crates/lohuwika-cli/src/robust_cmd.rs`, `docs/api/robust.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
