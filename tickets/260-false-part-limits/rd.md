# 260 - Part limits: false violations at 0 and in unused branches, `.dc` checks no curve range

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/260-false-part-limits
- Merge into: dev
- Needs: none
- Related: 177, 011, 064, 254
- Decision: none
- Version impact: Z

## Goal

A limit with the bound 0 has no tolerance, so a leakage of 2 nV counts as a violation (E1470, exit code 3). A curve with `extrapolation = "error"` in the branch of a condition that is not used counts too. In a `.dc` sweep such a curve is silently held at its last value, although SPEC 13.2 says the simulation stops with an error.

## Requirements

- R1: a bound of 0 has a small absolute tolerance, documented in `docs/api/ratings.md`.
- R2: a curve in a branch of a condition counts only while this branch is used.
- R3: `.dc` reports a curve outside of its data with E1470 and exit code 3.

## Affected areas

- `crates/lohuwika-spice/src/parts/limits.rs`, `src/parts/expand.rs`, `crates/lohuwika-cli/src/dc_cmd.rs`, docs

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
