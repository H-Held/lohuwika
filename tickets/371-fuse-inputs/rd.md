# 371 - Bug: fuse parts with a rating that is no number, thermal tables with a comma in a pad number

- Status: in-progress
- Difficulty: easy (two input checks)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#365)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/371-fuse-inputs
- Merge into: dev
- Needs: none
- Related: 037, 038, 365
- Decision: none
- Version impact: Z

## Goal

Found by reading, confirm each with a test first. (a) `check_fuse` (`lohuwika-libformat`) takes a `rating_a` of type `enum` or `string` when its default reads as a number. The part then uses the index of the choice as the rating, so it takes the row of another fuse or gives a false E0920 (finding 038-2). (b) `lohuwika layout thermal --csv` quotes a pad number with a comma, for example `"T(U1.1,2)"`. `board_temperatures` splits the header at every comma, so every column of that table fails with E0262 (finding 038-1).

## Requirements

- R1: A `[fuse]` part whose `rating_a` is not of a number type is refused with an exact message.
- R2: `.stim` and `T(<part>)` read tables of `layout thermal --csv` with a comma in a pad number.
- Positive and negative test for every requirement.

## Edge cases and errors

- See the requirements.

## Affected areas

- `crates/lohuwika-libformat/src/part/fuse.rs`, `crates/lohuwika-libformat/src/measurement.rs`, tests, `docs/api/`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 365 (own tickets 366 to 373).

## Decisions and assumptions

- 2026-12-30: created by cleanup 365. Report: `docs/reviews/2026-12-30-365-cleanup.md` (on `dev` when 365 is merged).
