# 266 - `.asc` import: models of included files, net names like `3p3`, comments, `4K7`

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/266-asc-import-wrong-text
- Merge into: dev
- Needs: none
- Related: 072, 264
- Decision: none
- Version impact: Z

## Goal

The import adds a default model `D` although an included file defines it, and the default wins: 0.655 V instead of 0.179 V without a warning of the import. Net names like `3p3` or `1p8` in expressions are changed to `3.3p`, so the netlist refers to a net that does not exist. A comment after `;` in `.tran` and values like `4K7` in `TEXT` lines, `X` parameters and `.model` are not understood.

## Requirements

- R1: no default model when a file that the sheet includes defines it. A file that cannot be read gives a warning.
- R2: names of nets, devices and parameters in expressions are never changed.
- R3: text after `;` in a directive is a comment.
- R4: `4K7` and `4R7` are translated in every place where LTspice reads a number.

## Affected areas

- `crates/lohuwika-spice/src/asc/`, `docs/api/import-asc.md`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
