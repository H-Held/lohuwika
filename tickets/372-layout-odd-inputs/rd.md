# 372 - Bug: `layout coil` and `dc` with board thickness 0, `layout thermal` with a tiny `--png-every`

- Status: in-progress
- Difficulty: easy (two input checks)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#365)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/372-layout-odd-inputs
- Merge into: dev
- Needs: none
- Related: 178, 046, 037, 365
- Decision: none
- Version impact: Z

## Goal

(a) A board file with `(general (thickness 0))` and a via ends `layout coil` with `error E0902: coil 'fold': solver did not converge (residual NaN)` (reproduced on 2026-12-30, finding 178-1; `layout dc` has the same line). The resistance of the via becomes 0. `layout thermal` takes 1.6 mm there. (b) `layout thermal --t-end 1 --png-every 1e-30 --png-dir x`: `times` in `thermal/output.rs` adds 1 to a saturated number. A debug build stops with an overflow, a release build wraps to 0 and a later check answers (found by reading, finding 037-1).

## Requirements

- R1: `layout dc` and `layout coil` take 1.6 mm for a board thickness that is not above 0, as `layout thermal` does.
- R2: A tiny `--png-every` gives E0903 in every build.
- Positive and negative test for every requirement.

## Edge cases and errors

- See the requirements.

## Affected areas

- `crates/lohuwika-layout/src/board.rs`, `dc/mod.rs`, `coil/mod.rs` (362 works there too), `thermal/output.rs`, tests, `CHANGELOG.md`. `peec/mod.rs` has the same line: 080.

## Out of scope

- Other findings of cleanup 365 (own tickets 366 to 373).

## Decisions and assumptions

- 2026-12-30: created by cleanup 365. Report: `docs/reviews/2026-12-30-365-cleanup.md` (on `dev` when 365 is merged).
