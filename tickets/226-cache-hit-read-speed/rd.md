# 226 - Cache hit slower than a new run: entry read at 70 MB/s

- Status: in-progress
- Difficulty: medium (performance, measure first)
- Task: none
- Requested by: ticket 191 (found while measuring)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/226-cache-hit-read-speed
- Merge into: dev
- Needs: none
- Related: 166, 191
- Decision: none
- Version impact: Z

## Goal

A cache hit must be faster than running again. Today a hit of a large entry is slower.

## Findings

- 2026-12-21, ticket 191, dev `3b9ed2b` and branch: 1 GB entry (100 RC sections, 101 columns,
  2.35M rows), file in page cache. Hit with `--save v(n1) -o /dev/null`: 14.4 s median.
  New run with `--save v(n1)`: 6.2 s. Read speed about 70 MB/s; 166 R9 assumes 300 MB/s.
- Checksum pass over every block is still needed (damage check), see 191 SUMMARY.

## Requirements

- R1: Measure first: where the time of a hit goes (checksum, unpack, column select, write).
  Record in `PROGRESS.md`.
- R2: Hit of the 191 entry with `--save v(n1)`: at least 300 MB/s, or faster than the new
  run, median of 5, release build. If not reachable: open a decision with the
  reason and the best result; the ticket is not done without the answer.
- R3: Output of a hit byte-identical to `dev`. Damaged entries still found (W1460, E1012).

## Edge cases and errors

- `--save` of one column out of 101: may skip unpacking other columns only if the damage
  check still covers every byte.

## Affected areas

- `crates/lohuwika-cli/src/table_file.rs` (`Packed::rows`), `crates/lohuwika-cli/src/cache.rs`,
  maybe `crates/lohuwika-core/src/sim/circuit/pack.rs` (decode speed).

## Out of scope

- Packed file format, cache key.

## Decisions and assumptions

- 2026-12-21: C2 without "else reason recorded", which could not fail; 10 % rest in C5 (assumed).
