# 228 - Progress

Updated: 2026-12-22

## State

Fix, tests, docs done.

## Next step

CI green, then merge.

## Decisions and assumptions

- 2026-12-22: C1 without a test hook in the program: the older entry is a named pipe, the lookup waits
  1.5 s (Linux only).
- 2026-12-22: the size check (300 MB/s) uses the same time, so it is without the lookup too.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test cache` | 23 passed; 0 failed |
| `slow_lookup_is_no_run_time` before the fix | fails: `cache: stored` |

## Test changes

None.

## Open problems

None.
