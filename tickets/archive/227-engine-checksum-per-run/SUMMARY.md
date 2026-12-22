# 227 - Summary

- Result: the checksum of the program costs 6.0 ms instead of 55.5 ms per run (46 MB program).
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `c0eb13c`, `tickets/227-engine-checksum-per-run/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | read the whole program on every run, word by word instead of byte by byte | nothing is stored, so a replaced program never keeps an old checksum |
| 2026-12-22 | other checksum text: every old cache entry is a miss once | R4 allows it; documented in `docs/api/cache.md` |

## Rejected approaches

- Checksum stored by path, size and change time: wrong after `cp -p` of a program of the same size.
- Build-time id: the same for two builds of changed, uncommitted code.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test cache` (C2, C3) | 22 passed |
| C1: both checksums on the 46 MB program, idle machine, median of 15 | old 55.5 ms, new 6.0 ms |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2131 passed 0 failed 16 ignored |

## Test changes

None.

## Not verified, open points

- The file was in the page cache. The first run after a reboot reads it from the disk.
