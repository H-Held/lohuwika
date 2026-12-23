# 293 - Bug: `lohuwika-libcheck merge` writes outside of `-o` and replaces files

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/293-libcheck-merge-writes-outside
- Merge into: dev
- Needs: none
- Related: 012, 289
- Decision: none
- Version impact: Z

## Goal

`lohuwika-libcheck merge -o out3 ../../p1 ../../p2`, with `parts = ["../common/x.toml"]` in p2, writes outside of `out3`
and replaces the `common/x.toml` of the user. Exit code 0. It also replaces part files in an output folder without
`library.toml`, without `--force`.

## Requirements

- R1: `merge` never writes outside of the folder given with `-o`.
- R2: Without `--force` it replaces no file. The message names the first file in the way, and nothing is written.
- R3: A part from outside of its library folder is merged to a place inside of `-o`, or refused with file and line.

## Edge cases and errors

- Links in the output folder that lead outside.
- Two parts that would get the same place.
- Windows: names that differ only in case.

## Affected areas

- `crates/lohuwika-libcheck/src/merge.rs` `cmd_merge`, `docs/`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by cleanup 289, shown by a run. Possible data loss.
