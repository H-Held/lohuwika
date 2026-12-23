# 269 - Kelvin check: load track in two pieces gives a false finding

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/269-kelvin-tap-split-load-track
- Merge into: dev
- Needs: none
- Related: 258, 264
- Decision: none
- Version impact: Z

## Goal

When a load track starts exactly at the end of the sense track, the check follows it as if it were the sense track. The same copper gives depth 0.1 mm with one piece and 0.85 mm with two pieces, and a false `kelvin_tap_position` finding.

## Requirements

- R1: same result for the same copper, in one or more pieces.
- R2: the cases of LoHuWiKa#258 stay.

## Affected areas

- `crates/lohuwika-layout/src/kelvin.rs`, `tests/kelvin.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
