# 191 - Progress

- State: R2 implemented (uncommitted at time of writing, then committed). Unit tests pass.
  Integration tests and A/B benchmark running.
- Next: benchmark base vs branch (interleaved, median of 5), full run, merge.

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
