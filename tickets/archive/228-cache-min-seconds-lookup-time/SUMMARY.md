# 228 - Summary

- Result: `cache_min_seconds` is compared with the simulation time without the cache lookup.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `8e5fd71`, `tickets/228-cache-min-seconds-lookup-time/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | C1 without a test hook in the program: the older entry is a named pipe, the lookup waits 1.5 s (Linux only) | no test code in the product |
| 2026-12-22 | the 300 MB/s size check uses the same time | same reason |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test cache` | 23 passed; 0 failed |
| `slow_lookup_is_no_run_time` before the fix | fails: `cache: stored` |
| CI on `8e5fd71` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1859 passed 0 failed 16 ignored |

eval.md: C1 to C3 pass.

## Test changes

None. New tests only.

## Not verified, open points

None.
