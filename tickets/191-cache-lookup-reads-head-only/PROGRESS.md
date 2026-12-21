# 191 - Progress

- State: R2 done (commit `3b6647e`), docs, benchmark done.
- Next: full fast run (running, `dev` merged: no change), clippy, merge. fmt: pass.

## R1 measurement (base `3b9ed2b`, first look, 1 run)

Entry: 1 002 895 410 bytes (ladder of 100 RC, 101 columns, 2.35M rows, `.tran 1n 2.35m 0 1n`;
store run 19 s). Cache folder on disk (not tmpfs: 10 % of free tmpfs < 1 GB). Page cache warm.
Load average about 2.5 (two other agents building).

| Case | Wall | Note |
|---|---|---|
| hit, `--save v(n1) -o /dev/null` | 11.8 to 13.7 s | file read twice |
| miss with changed line (`.tran` stop changed to 1u) | 1.45 s | whole 1 GB entry read for the line |
| `engine()` (40 MB binary): `--format bin` minus CSV run, tiny netlist | 0.057 s | per run that builds a key |

Median of 5, interleaved with the branch: see "Benchmark".

## Benchmark (release, median of 5, A B A B interleaved, page cache warm)

Base = `3b9ed2b` (A), branch (B). Each has its own 1 GB entry (other build = other key).
Load average 3.5 to 3.6 during the run (two other agents building). Script and logs in the
session scratchpad only.

| Case | Base wall / CPU | Branch wall / CPU |
|---|---|---|
| miss with changed line | 1.552 s / 1.547 s | 0.068 s / 0.068 s (4.4 %) |
| hit, `--save v(n1) -o /dev/null` | 14.366 s / 14.603 s | 14.642 s / 14.928 s (noise, walls 11.9 to 15.2 s both) |
| `--format bin`, tiny netlist (`engine()` + key) | 0.069 s | 0.069 s |
| CSV, tiny netlist (no key) | 0.002 s | 0.002 s |

- Miss: the 1 GB read and checksum for the changed line is gone. eval C1 (< 10 %): pass.
- Hit: no measurable gain. The checksum pass over 1 GB moved from `open` into `rows`; only
  the second read from the page cache is saved. Bytes read: 1x file + 8 (unit test), was 2x.
- Branch miss of 0.068 s is mostly `engine()` (0.067 s on a tiny netlist).
- Seen: a hit of this entry (14 s) is slower than a new run with `--save v(n1)` (6.2 s, base,
  no cache entry for that path). R9 assumes 300 MB/s; this hit loads at about 70 MB/s
  (checksum, unpack, rows into the table, `room`). Open point, not in this ticket.

## Decisions and assumptions

- 2026-12-21: `Packed::open` (full check) stays for `convert`: it must refuse a damaged file
  before it writes the CSV. New `Packed::open_head` for the cache; `Packed::rows` checks
  every block and the end block in the same pass.
- 2026-12-21: a file damaged in a block and with another key now gives `Changed`
  (`cache: miss, changed: …` or E1460) instead of `Damaged`. Before, the block check came
  first. Damage in the head (key text checksum) is still found first. A fitting key with a
  damaged block: W1460 / damaged-file error, as before (R3).
- 2026-12-21: `engine()` (0.057 s per keyed run) left as is: not in R2. Open point.

## Tests

- `cargo test --release --locked -p lohuwika-cli --lib -- cache:: table_file::`: 20 passed.
- `key_compare_reads_the_head_and_a_hit_reads_once` with `AnyTable::open` in `load_from`
  (state before): FAILED, `89444 of 89436 bytes read for another key`.
- 2026-12-21 15:35: full fast run still compiling test targets (load average 7, 2 jobs).
