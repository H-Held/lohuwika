# 366 - Bug: `lohuwika live --mc` refuses tolerances of library parts

- Status: in-progress
- Difficulty: easy (one call, two tests)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#365)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/366-live-tolerance-of-parts
- Merge into: dev
- Needs: none
- Related: 113, 336, 365
- Decision: none
- Version impact: Z

## Goal

`lohuwika live <board> --live stdout --netlist n.cir --mc 2 --library library` with `.tol xr.resistance 10` in `n.cir` ends with exit 1 and `error E1062: .tol: 'xr.resistance' needs a part library: give --library <dir>`, although `--library` is given. `lohuwika run --mc 2 --library library n.cir` works. Cause: `Monte::new` (`live_cmd/work.rs`) calls `tolerances`, not `tolerances_with_parts`. Reproduced on 2026-12-30 (finding 113-1). Two smaller points of the same command: warnings of the import are never shown (113-3), and `docs/api/live.md` says the library is read once at the start, in fact it is read for every state of the board (113-2).

## Requirements

- R1: `live --mc --library` takes tolerances of part parameters as `run --mc` does.
- R2: Without `--library` the error E1062 stays as it is.
- R3: Warnings of the import are printed once at the start, with the text of `run`.
- R4: `docs/api/live.md` says when the library is read.
- Positive and negative test for every requirement.

## Edge cases and errors

- See the requirements.

## Affected areas

- `crates/lohuwika-cli/src/live_cmd/work.rs`, `crates/lohuwika-cli/tests/live_board.rs`, `docs/api/live.md`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 365 (own tickets 366 to 373).

## Decisions and assumptions

- 2026-12-30: created by cleanup 365. Report: `docs/reviews/2026-12-30-365-cleanup.md` (on `dev` when 365 is merged).
