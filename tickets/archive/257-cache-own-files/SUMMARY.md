# 257 - Summary

- Result: the cache counts and deletes only files with names it makes itself: `<16 hex>-<16 hex>.bin` and its unfinished files. `cache: stored` only when the entry is still there. A wrong time in a `--reuse` file is the known error. Entries in a library folder do not count for the key.
- Merged into: `dev`
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | entries are left out of the key by their name, not by the folder | also works when the cache folder is reached by another path |

## Tests

- 2222 passed 0 failed 16 ignored (batch of 255 256 257)
- `only_own_files_are_removed` and `cache_folder_in_the_library_folder_hits` fail without the fix; `impossible_plan_time_is_damage`.

## Test changes

None, only new tests.

## Open points

- An `-o` file written into a library folder still changes the key: each run is then a miss, no wrong values.
