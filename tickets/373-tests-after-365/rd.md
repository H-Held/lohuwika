# 373 - Missing and weak tests found by cleanup 365

- Status: in-progress
- Difficulty: medium (many small tests in 6 crates)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#365)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/373-tests-after-365
- Merge into: dev
- Needs: none
- Related: 037, 038, 083, 113, 178, 365
- Decision: none
- Version impact: none

## Goal

The review of LoHuWiKa#365 found code without a test and tests that check less than they say. 365 changes no test, because Henry plans the test rebuild. Do this after it, or as a part of it.

## Requirements

- R1: `live`: E1424 for values not above 0, a `loop:` source through the program (113-8). `of_run` of both states is always compared (113-9). Ctrl+C: the last `mc_stats` line counts (113-11).
- R2: `layout coil`: E1480 from a break in the copper (178-9), a plated pad hole between two layers (178-10), exact texts of wrong configs (178-11).
- R3: `layout thermal`: a held pad and `png_range_c` in positive tests (037-10).
- R4: `.hb`: the reasons of E1153 for sources that do not repeat (083-9), the notice of an unchecked steady state (083-8).
- R5: `lohuwika-libcheck --datasheet-points` for a part with E0921 (038-3).
- Positive and negative test for every requirement.

## Edge cases and errors

- See the requirements.

## Affected areas

- Tests of `lohuwika-cli`, `lohuwika-layout`, `lohuwika-core`, `lohuwika-libcheck`.

## Out of scope

- Other findings of cleanup 365 (own tickets 366 to 373).

## Decisions and assumptions

- 2026-12-30: created by cleanup 365. Report: `docs/reviews/2026-12-30-365-cleanup.md` (on `dev` when 365 is merged).
