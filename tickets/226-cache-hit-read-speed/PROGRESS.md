# 226 - Progress

Updated: 2026-12-22

## State

Column choice and parallel check done, tests, docs done.

## Next step

Full test run after the merge of `dev`, then merge.

## Measurements

Ladder with 100 nodes, 101 columns, 138 MB entry, `--save v(n1) -o /dev/null`, loaded machine
(load average 15), median of 3.

R1, C1, C5: split of a hit on the base (1 thread), fastest of 3 runs, 6.660 s wall:

| Part | s |
|---|---|
| read from the page cache | 0.408 |
| checksum | 0.291 |
| unpack | 5.016 |
| rows into the table | 0.531 |
| choose the column, write | 0.102 |
| sum | 6.348 = 95 % of the wall time |

So: unpacking. 101 columns are unpacked to write 2.

| Case | base | branch |
|---|---|---|
| hit `--save v(n1)` | 5.24 s | 0.46 s |
| new run `--save v(n1)` | - | 3.13 s |
| hit, all columns to `--format bin` | 8.35 s | 6.31 s (most of it packing the output again) |

Final (C2, C6): 1 GB entry, idle machine (load average 1), interleaved, median of 5, `--save v(n1)`:
hit on the base 16.21 s (62 MB/s), hit on the branch 2.28 s (439 MB/s), new run 7.76 s.

## Decisions and assumptions

- 2026-12-22: unpack only time and saved columns; the group widths of the others are still followed
  and the block checksum covers every byte, so damage is found as before.
- 2026-12-22: blocks in groups of one per thread, `--threads` as for the CSV.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-core --lib circuit` | 51 passed |
| `cargo test -p lohuwika-cli --lib` | 57 passed |
| `cargo test -p lohuwika-cli --test cache` | 22 passed |

## Test changes

None. Only the calls of `rows`, `load_from`, `lookup` in tests got the new arguments.

## Open problems

None.
