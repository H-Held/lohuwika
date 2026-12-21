# 186 - Results moved to the temporary file: a failed read gives zeros instead of NaN

- Status: in-progress
- Difficulty: easy (error path, tests)
- Task: none
- Requested by: cleanup 184 (review)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/186-spill-read-error-gives-zeros
- Merge into: dev
- Needs: none
- Related: 165, 184
- Decision: none
- Version impact: Z

## Goal

A block of results that cannot be read back from the temporary file must never come back as
other numbers. Today a failed read gives rows of zeros without any message.

## Findings

- 2026-12-18, cleanup 184, read on `3472733`: `Table::file_bytes`
  (`crates/lohuwika-core/src/sim/circuit/table.rs`) leaves a zero buffer when
  `SpillFile::read` fails; its comment says `unpack` then refuses it.
- Tried (184): `Packer::unpack` of 833 zero bytes (100 rows, 3 columns) returns `Some(12)`
  and 300 zeros. Width byte 0 is a valid group; `unpacked` ignores the byte count. So the
  NaN fallback in `unpacked` is never taken for this case.

## Requirements

- R1: A failed read of a spilled block gives NaN rows for that block (the documented rule
  "never silently other numbers"), or the run stops with an error; decide and document in
  `docs/api/table-file.md` which.
- R2: `unpacked` treats a block whose bytes are not used completely as damaged.
- R3: Runs that never spill and runs that read back fine: CSV byte-identical to `dev`.

## Edge cases and errors

- Truncated temporary file (shorter than the block): same as a read error.
- Read error on a later block only: earlier blocks unchanged.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/table.rs` (`file_bytes`, `unpacked`), maybe `spill.rs` for a test hook.

## Out of scope

- Packed format, `pack.rs` encoding.

## Decisions and assumptions

- none
