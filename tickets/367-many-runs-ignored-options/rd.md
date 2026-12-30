# 367 - Bug: `run --mc`, `--wc` and `.step` ignore `--ac-format`, `--noise-detail` and `--strict`

- Status: in-progress
- Difficulty: easy (three entries in a list, tests)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#365)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/367-many-runs-ignored-options
- Merge into: dev
- Needs: none
- Related: 323, 062, 063, 365
- Decision: none
- Version impact: Z

## Goal

`lohuwika run --mc 2 --ac-format ri n.cir` with a `.tran` netlist ends with exit 0 and says nothing about `--ac-format`. Without `--mc` the same call gives exit 2, `--ac-format needs a .ac analysis`. The same for `--noise-detail`. `--strict` has no effect either, so E0800 with exit 3 cannot occur. The first two were reproduced on 2026-12-30, `--strict` was found by reading (finding 323-1).

## Requirements

- R1: `--mc`, `--wc` and `.step` refuse `--ac-format` and `--noise-detail` with the text of the other options (`<option> cannot be used with --mc`), exit 2.
- R2: `--strict` is refused in the same way, or works as in a single run. Reason in `SUMMARY.md`.
- R3: All other options stay as they are.
- Positive and negative test for every requirement.

## Edge cases and errors

- See the requirements.

## Affected areas

- `crates/lohuwika-cli/src/lib.rs`, its tests, `docs/api/`, `CHANGELOG.md`. For `--strict` perhaps `step_cmd.rs` (locked by 200).

## Out of scope

- Other findings of cleanup 365 (own tickets 366 to 373).

## Decisions and assumptions

- 2026-12-30: created by cleanup 365. Report: `docs/reviews/2026-12-30-365-cleanup.md` (on `dev` when 365 is merged).
