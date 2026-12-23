# 295 - Bug: `lohuwika-libcheck` accepts braces in `expr`, the engine does not

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/295-library-expression-with-braces
- Merge into: dev
- Needs: none
- Related: 289
- Decision: none
- Version impact: Z

## Goal

`expr = "{V(a,b)/1k}"` in `[[model.outputs]]` passes `lohuwika-libcheck`. `library-test` and `run` then stop with E0209 "operand
expected". SPEC 5.1 says "without braces".

## Requirements

- R1: `lohuwika-libcheck` refuses braces around an expression, as SPEC 5.1 says, with file, line and column.

## Edge cases and errors

- Fields where braces are right (`params = { r = "{x}" }`) do not change.

## Affected areas

- `crates/lohuwika-libformat/src/part/checker.rs` `expression`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by cleanup 289, shown by a run.
