# 326 - Bug: `import asc` turns `.noise` and other known lines into comments

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/326-import-asc-new-analyses
- Merge into: dev
- Needs: none
- Related: 303, 066, 239, 067, 322
- Decision: none
- Version impact: Z

## Goal

(B4) `.noise V(out) V1 dec 5 1 1k` in an LTspice sheet becomes a comment that says "not supported by lohuwika", although `run` has `.noise`
since 066. Full netlists and outputs: `docs/reviews/2026-12-23-322-cleanup.md`.

## Requirements

- R1: Every directive that `run` knows and that means the same in LTspice stays a line.
- R2: What differs in meaning or syntax becomes a comment that says why.

## Edge cases and errors

- `.noise` keeps the `.meas` lines that `run` can do.
- A sheet with several analyses: as in 303.
- `.temp`: as `run` does it at that time.

## Affected areas

- `crates/lohuwika-spice/src/asc/directive.rs`, `docs/api/import-asc.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
