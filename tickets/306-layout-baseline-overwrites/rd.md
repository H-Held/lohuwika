# 306 - Bug: `lohuwika layout --save-baseline` replaces files elsewhere and the baseline of another board

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/306-layout-baseline-overwrites
- Merge into: dev
- Needs: none
- Related: 021, 033, 101, 293, 304
- Decision: none
- Version impact: Z

## Goal

The name of a `[[group]]` goes unchecked into the file name of the baseline. `name = "x/../../../victim"` replaces
`victim.json` outside of the folder of the board, exit 0. Two boards in one folder share `baseline-<tool>.json`: the second save
replaces the first, and `--compare` compares two different boards without a message.

## Requirements

- R1: A baseline is only written inside of its documented folder. A group name that cannot be a file name is E0705 with file and line; no file changes.
- R2: `--save-baseline` does not replace the baseline of another board: an error that names both boards, exit 1, file unchanged.
- R3: `--compare` with the baseline of another board is an error.
- R4: The documented file name and old baselines of the same board stay valid.

## Edge cases and errors

- `/`, `\\`, `..`, `:`, a drive letter, names that Windows reserves, names that differ only in case.
- A baseline without the name of a board, from an older version.
- A board that was renamed: the message says how to go on (delete the file).

## Affected areas

- `crates/lohuwika-layout/src/lib.rs` (`baseline_path`), `config.rs`, `docs/api/layout.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B1 and B6 of the cleanup 304. Exact inputs: `docs/reviews/2026-12-23-304-cleanup.md`. Assumption: an error, not a new file name, because the name is documented.
