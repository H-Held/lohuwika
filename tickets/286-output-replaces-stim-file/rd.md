# 286 - Bug: `-o` replaces the measurement file of a `.stim` line

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/286-output-replaces-stim-file
- Merge into: dev
- Needs: none
- Related: 012, 271, 283
- Decision: none
- Version impact: Z

## Goal

`lohuwika run t.cir -o m.csv` with `.stim X1 x pwl file=m.csv` in the netlist writes the waveform over the measurement.
Exit code 0, no message. The measurement of the user is lost. The outputs are checked (271, 283) before `.stim` files
are known.

## Requirements

- R1: Exit 2, `-o: 'm.csv' is a file of a '.stim' line`, nothing written. The same for every other output of `run`.
- R2: Also with `.stim` in an included file, for a path relative to that file, and for a profile of a library.

## Edge cases and errors

- `-o <dir>/` with a run file of that name: refused too.

## Affected areas

- `crates/lohuwika-cli/src/outputs.rs`, `docs/api/transient.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by the merge of 283 with 012.
