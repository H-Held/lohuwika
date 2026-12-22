# 228 - `cache_min_seconds` counts the cache lookup as run time - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | short run, slow lookup (test hook or large entry with another key), limit between both times | no entry stored; fails before the fix |
| C2 | R1 | positive | run above the limit | entry stored |
| C3 | R2 | positive | `grep -n cache_min_seconds docs/api/cache.md` | text says: simulation time, without the cache lookup |

## Required tests

- `crates/lohuwika-cli/tests/cache.rs`; all fast tests

## Done when

- All checks and required tests pass.
