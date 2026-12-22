# 228 - `cache_min_seconds` counts the cache lookup as run time

- Status: in-progress
- Difficulty: easy (timer position, tests)
- Task: none
- Requested by: ticket 191 (found while measuring)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/228-cache-min-seconds-lookup-time
- Merge into: dev
- Needs: none
- Related: 166, 191
- Decision: none
- Version impact: Z

## Goal

Only runs that take long to simulate should be stored. Today a slow lookup counts as run time.

## Findings

- 2026-12-21, ticket 191: in `crates/lohuwika-cli/src/lib.rs` the timer starts before the
  cache lookup. The time compared with `cache_min_seconds` includes the lookup, so a short
  run after a slow lookup (large entry with another key, slow disk) can be stored.

## Requirements

- R1: The time compared with `cache_min_seconds` is the simulation time only, without the
  cache lookup.
- R2: `docs/api/cache.md` says so.

## Edge cases and errors

- Run below the limit after a slow lookup: not stored.
- Run above the limit: stored as before.

## Affected areas

- `crates/lohuwika-cli/src/lib.rs` (timer), `crates/lohuwika-cli/src/cache.rs`, tests.

## Out of scope

- Default of `cache_min_seconds`, cache format.

## Decisions and assumptions

- none
