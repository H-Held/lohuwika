# 256 - Cache hit with `--save` gives wrong ratings and curves

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/256-cache-hit-ratings-columns
- Merge into: dev
- Needs: none
- Related: 226, 070, 254
- Decision: none
- Version impact: Z

## Goal

A cache hit or `--reuse` together with `--save` reads only the saved columns, but ratings and the HTML report need all of them. A violated rating is reported as "no violations" with exit code 0 (a fresh run: E1090, exit code 3), and the page draws the data of another signal.

## Requirements

- R1: with `--ratings` or `--report html` a hit and `--reuse` give the same messages, exit code, output and page as a fresh run.

## Affected areas

- `crates/lohuwika-cli/src/lib.rs`, `tests/cache.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
