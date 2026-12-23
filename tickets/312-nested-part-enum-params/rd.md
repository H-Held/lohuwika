# 312 - Bug: a nested part cannot get a word for an `enum` or `string` parameter

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/312-nested-part-enum-params
- Merge into: dev
- Needs: none
- Related: 309, 017
- Decision: none
- Version impact: Z

## Goal

`params = { mode = "fast" }` of a nested part gives E0032, although `mode` is an `enum` with the choice `fast`. The same value
works on an `X` line of a netlist. Values outside of `min`/`max` of the nested part are found only by the run (E0202), not by
`lohuwika-libcheck`.

## Requirements

- R1: A nested part takes a word for an `enum` or `string` parameter, in libcheck and in the run, as on an `X` line.
- R2: A word that is not in `choices` is an error of libcheck with a place, and of the run as on an `X` line.
- R3: libcheck reports a constant value outside of `min`/`max` of the nested part.
- R4: Expressions of the outer part stay allowed for numeric parameters.

## Edge cases and errors

- A parameter of the outer part with the same name as a word: for an `enum` the word counts.
- Upper and lower case as on an `X` line.
- The type is known only after all parts are read: `check_part_set`.

## Affected areas

- `crates/lohuwika-libformat/src/part/model.rs`, `partset.rs`, `crates/lohuwika-spice/src/parts/expand.rs`, `library/SPEC.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: Codes: the existing ones where one fits.
