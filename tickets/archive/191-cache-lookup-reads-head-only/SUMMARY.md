# 191 - Summary

- Result: done. Cache lookup compares the key from the head of an entry only (fixed part,
  header, key text with checksum). Blocks are read and checked once, only for a fitting key,
  while the rows are loaded (R2). W1460, `--reuse` errors, exit codes, results unchanged (R3).
- Code: `Packed::open_head`, checking `Packed::rows`, `AnyTable::open_head` in
  `crates/lohuwika-cli/src/table_file.rs`; `load_from` in `crates/lohuwika-cli/src/cache.rs`.
  `convert` keeps the full check before it writes (`Packed::open`). Docs: `docs/api/cache.md`.
- Merged into: `dev`
- Version impact: Z
- Last complete progress: commit `59236fe`.
- Base commit: `3b9ed2b`; `dev` unchanged until merge.

## Benchmark (R1, C1)

1 GB entry (1 002 895 410 bytes; 100 RC ladder, 101 columns, 2.35M rows). Release, median of
5, base and branch interleaved A B A B, page cache warm, load average 3.5 to 3.6.

| Case | Base (`3b9ed2b`) wall / CPU | Branch wall / CPU |
|---|---|---|
| miss with changed line | 1.552 s / 1.547 s | 0.068 s / 0.068 s (4.4 %, C1 pass) |
| hit, `--save v(n1) -o /dev/null` | 14.366 s / 14.603 s | 14.642 s / 14.928 s (noise) |
| `engine()` + key, tiny netlist (`--format bin` 0.069 s minus CSV 0.002 s) | 0.067 s | 0.067 s |

- Hit: no measurable gain. Checksum pass moved from `open` into `rows`; only the second read
  is saved (unit test: file read once + 8 bytes of magic, was twice).
- Branch miss is mostly `engine()`.

## Decisions

- Dennis, 2026-12-21: merge without the 4 `field.rs` browser tests, as 135. No headless
  browser on this machine; CI has Chrome.
- 2026-12-21: `convert` keeps `Packed::open` (full check first): a damaged table must leave
  the CSV file untouched.
- 2026-12-21: a file with another key and a damaged block now gives the miss line or E1460
  instead of W1460 or the damaged-file error: the key is compared before any block is read.
  Damage in the head is still found first. Documented in `docs/api/cache.md`.
- 2026-12-21: `engine()` (0.067 s per keyed run) not changed: not in R2.
- 2026-12-21: `docs/TASKS.md` unchanged: `Task: none`.

## Rejected approaches

- Drop the block checksums on a hit: W1460 for a damaged block would go (R3).

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: miss with changed line 0.068 s against 1.552 s (4.4 %) |
| C2 | pass: `damaged_entry_is_simulated_again` (block byte), new `cut_entry_is_simulated_again` (end block): W1460, simulated again, same output |

## Tests

New: unit `key_compare_reads_the_head_and_a_hit_reads_once` (positive+negative, I/O count;
FAILED before the fix: `89444 of 89436 bytes read for another key`),
`damage_is_found_from_the_head_or_while_reading_the_rows` (negative, exact text),
`rows_after_the_head_give_every_value`, `rows_after_the_head_refuse_damaged_blocks`; in
`tests/cache.rs` `cut_entry_is_simulated_again` (negative, exact W1460 text),
`reuse_of_a_damaged_file_is_the_damaged_file_error` (negative: exact E1012 text, exit 1, no
output file; positive: repaired file is taken). `only_entry` there now also without `cfg(unix)`.

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test cache` | `test result: ok. 21 passed; 0 failed; 0 ignored` |
| `cargo test --workspace --release --locked --no-fail-fast -- --skip speed_medium --skip speed_slow` | sum of 143 `test result` lines: 1742 passed, 4 failed, 5 ignored; the 4 = `lohuwika-layout --test field` c1, c4, c5, c6: `no headless browser` (see Decisions) |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |

## Test changes

None. 6 tests added.

## Open points

- A hit of the 1 GB entry (14 s) is slower than a new run with `--save v(n1)` (6.2 s): load
  about 70 MB/s against 300 MB/s assumed by 166 R9 (checksum, unpack, rows into the table).
- `engine()` hashes the 40 MB program on every keyed run (0.067 s), also `--format bin`
  without `--cache`.
- Stored "solve" time includes the lookup (`begin` before `lookup` in `lib.rs`); seen while
  measuring, not changed.
- Only Linux verified. Windows and macOS only by CI. `field.rs` browser tests only in CI.
