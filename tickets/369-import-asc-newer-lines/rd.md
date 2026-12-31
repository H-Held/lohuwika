# 369 - Bug: `import asc` drops `.hb` and `K` and `F` lines that `run` takes

- Status: in-progress
- Difficulty: medium (three kinds of lines, one question about k=1)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#365)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/369-import-asc-newer-lines
- Merge into: dev
- Needs: none
- Related: 072, 083, 326, 331, 365
- Decision: [open](../../decisions/open/2026-12-31-369-coupling-of-one.md), does not block
- Version impact: Z

## Goal

TEXT lines `.hb 1k 9` and `K1 L1 L2 0.99` in a schematic become comments with `not supported by lohuwika`, although `lohuwika run` takes both since 083 and 331. So the coupling of a transformer is lost. `.dc V1 list 1 2 3` is copied as it is, and `run` then fails with `.dc start: invalid number 'list'`. All three reproduced on 2026-12-30 (findings 326-1 to 326-3). `docs/api/import-asc.md` is out of date there too.

## Requirements

- R1: `.hb` lines are copied. `.meas` lines next to an `.hb` become comments, because `run` refuses both together.
- R2: `K` lines with two inductors and `F` lines are copied. A coupling that `run` refuses (E1451, `k` = 1) stays a comment with a warning.
- R3: `.dc` with `list` becomes a comment with a warning, as the list forms of `.ac` and `.noise`.
- R4: `docs/api/import-asc.md` lists what is copied.
- Positive and negative test for every requirement.

## Edge cases and errors

- See the requirements.

## Affected areas

- `crates/lohuwika-spice/src/asc/directive.rs`, tests, `docs/api/import-asc.md`, `CHANGELOG.md`. The test `other_directives` expects some of these lines as not supported: recorded test change.

## Out of scope

- Other findings of cleanup 365 (own tickets 366 to 373).

## Decisions and assumptions

- 2026-12-30: created by cleanup 365. Report: `docs/reviews/2026-12-30-365-cleanup.md` (on `dev` when 365 is merged).
