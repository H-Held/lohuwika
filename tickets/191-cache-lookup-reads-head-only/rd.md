# 191 - Cache: compare the key from the head of a file, not from every block

- Status: in-progress
- Difficulty: medium (performance, measure first)
- Task: none
- Requested by: cleanup 184 (review)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/191-cache-lookup-reads-head-only
- Merge into: dev
- Needs: none
- Related: 165, 166, 184
- Decision: none
- Version impact: Z

## Goal

A cache lookup should cost little against the run it saves. Today every candidate file is read
completely to compare its key.

## Findings

- 2026-12-18, cleanup 184 (review, from reading): `Packed::open` reads and checks every block;
  `changed_line` opens the newest older entry (up to 2 GB) only for the `cache: miss, changed:`
  line; a hit reads the file twice (`open`, then `rows`). 166 R9 assumes 300 MB/s.
- `engine()` hashes the whole program on every run that builds a key, also every
  `--format bin` run without `--cache` (condition in `lib.rs`). Not measured.

## Requirements

- R1: Measure first: time of a lookup (hit, miss with changed line) and of `engine()` for a
  1 GB entry, release build, median of 3; note in PROGRESS.md.
- R2: Key compare reads only the head (fixed part, header, key text with checksum); blocks are
  checked once, on a hit, while reading the rows.
- R3: Messages, exit codes and results unchanged (W1460 for a damaged entry stays; for
  `--reuse` the damaged-file error stays the same).

## Edge cases and errors

- Damaged block found while reading a hit: W1460, entry deleted, simulated again (as today).

## Affected areas

- `crates/lohuwika-cli/src/cache.rs`, `crates/lohuwika-cli/src/table_file.rs` (`Packed::open`).

## Out of scope

- File format; key text.

## Decisions and assumptions

- none
