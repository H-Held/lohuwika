# 257 - Cache deletes files that are not its own

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/257-cache-own-files
- Merge into: dev
- Needs: none
- Related: 226, 227, 254
- Decision: none
- Version impact: Z

## Goal

With `cache_dir` set to a folder with other files, the size limit deletes every `*.bin` there, and `lohuwika cache clear` also every `*.tmp`. Possible data loss.

## Requirements

- R1: size limit, `cache info` and `cache clear` only touch files with names the cache itself makes.
- R2: `cache: stored` only when the entry is still there after the size limit.
- R3: a negative or not finite time in a file given with `--reuse` is the known error for a damaged file, no panic.
- R4: a cache folder inside of a library folder is not part of the key.

## Affected areas

- `crates/lohuwika-cli/src/cache.rs`, `tests/cache.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
