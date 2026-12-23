# 274 - Burst noise: wrong rate and duty when the rise time is long

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/274-burst-noise-rise-time
- Merge into: dev
- Needs: none
- Related: 230, 264
- Decision: none
- Version impact: Z

## Goal

A phase of the burst source is never shorter than `rise_time`, and the mean values are not corrected. The shipped part with `duration=0.2u rate=100k` and its default rise time of 1 us gives a duty of 0.09 instead of 0.02, without a message. SPEC section 12 promises the mean rate and the mean duration at half height.

## Requirements

- R1: mean rate and mean duration are as given, or the values are refused with an error that names the limit.
- R2: series that were right before keep their bits.
- R3: SPEC section 12 and the part name the limit.

## Affected areas

- `crates/lohuwika-core/src/noise.rs`, `library/SPEC.md`, `library/parts/noise/`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
