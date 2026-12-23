# 323 - Bug: `--reuse` is ignored without `.tran`; `fit --write-params` is refused only after the fit

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/323-reuse-and-write-params-checks
- Merge into: dev
- Needs: none
- Related: 166, 013, 322
- Decision: none
- Version impact: Z

## Goal

(B1) `lohuwika run op.cir --reuse nofile.bin` with `.op`, `.ac`, `.dc`, `.noise` or `.loop` gives the normal table with exit code 0,
although the file does not exist. `docs/api/cache.md` promises an error. (B5) `lohuwika fit --write-params nodir/x.toml` does the whole fit and
refuses the folder only then; `-o` refuses it before. Full netlists and outputs: `docs/reviews/2026-12-23-322-cleanup.md`.

## Requirements

- R1: `--reuse` without `.tran` is the documented error with exit code 1, for every analysis.
- R2: `--write-params` to a place that cannot be written is refused before the fit.

## Edge cases and errors

- `--reuse` with `.tran` as before.
- Another option with the same early return: check all options that belong only to `.tran`.

## Affected areas

- `crates/lohuwika-cli/src/lib.rs`, `crates/lohuwika-cli/src/fit_cmd/parameters/mod.rs`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
