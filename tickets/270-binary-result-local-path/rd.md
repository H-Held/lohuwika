# 270 - Binary result file holds the full local path of the netlist

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/270-binary-result-local-path
- Merge into: dev
- Needs: none
- Related: 166, 251, 264
- Decision: none
- Version impact: Z

## Goal

`run --format bin -o s.bin` writes the full path of the netlist, with the user name, into the file. People share result files.

## Requirements

- R1: a binary result file that the user asked for holds no folder of the netlist or of the libraries, only file names.
- R2: files in the cache keep what the cache needs.
- R3: `--reuse` still accepts old and new files.

## Affected areas

- `crates/lohuwika-cli/src/cache.rs`, `docs/api/cache.md`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
