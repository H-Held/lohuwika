# 271 - An output option can overwrite the netlist

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/271-output-replaces-input
- Merge into: dev
- Needs: none
- Related: 112, 264
- Decision: none
- Version impact: Z

## Goal

`run x.cir -o x.cir` replaces the netlist by the CSV, and `--live file:x.cir` appends to it, both with exit code 0. `--live file:x.csv -o x.csv` mixes two formats in one file. Possible data loss.

## Requirements

- R1: an output file that is the netlist or another output of the same call is a usage error before anything is written.
- R2: this also holds for another way to write the same path.

## Affected areas

- `crates/lohuwika-cli/src/lib.rs`, `docs/api/`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
