# 226 - Summary

- Result: a cache hit unpacks only time and the saved columns, several blocks at once. 1 GB entry,
  `--save v(n1)`: 16.21 s to 2.28 s (439 MB/s); a new run takes 7.76 s.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `5ee5669`, `tickets/226-cache-hit-read-speed/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | unpack only time and saved columns | unpacking took 5.0 s of 6.7 s; the checksum still covers every byte, so damage is found as before |
| 2026-12-22 | one group of blocks per thread, `--threads` as for the CSV | no new option |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test cache` (C3, C4) | 22 passed |
| C1, C5: split of a hit | parts add up to 95 % of the wall time |
| C2, C6: idle machine, interleaved, median of 5, release build without LTO for the branch | base 16.21 s, branch 2.28 s, new run 7.76 s |
| output of base and branch, 1 GB entry | same SHA-256 |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2129 passed 0 failed 16 ignored |

## Test changes

None. Calls in unit tests got the new arguments.

## Not verified, open points

- Base of the comparison is the state of `dev` before 226, built with LTO.
