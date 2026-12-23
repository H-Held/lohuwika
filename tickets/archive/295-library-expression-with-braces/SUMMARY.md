# 295 - Summary

- Result: `lohuwika-libcheck` refuses braces around a key that is always an expression (`expr = "{V(a, b) / 1k}"`) with E0080, file,
  line and column. Before, only `lohuwika` stopped, with E0209. Docs: [SPEC.md](../../../library/SPEC.md#51-value-forms).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/295-library-expression-with-braces/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | E0080 with a text of its own, at the column of the brace | the general text spoke of braces inside of an expression |
| 2026-12-23 | `value` and `when` of `[[limits]]` still accept braces, SPEC names it | the engine takes them, such libraries work today |

## Tests

| Command | Result (summary line) |
|---|---|
| `lohuwika-libcheck`, `lohuwika-libformat`, 5 test files of `lohuwika-cli`, without slow classes | 412 passed; 0 failed; 2 ignored (C++ program) |
| `braces_around_an_expression_are_refused` with the old source | fails: no message, exit code 0 |
| `lohuwika library-test` with braces in `expr`, `input`, `when`, `guard` (old check) | E0209 "operand expected" each time; with braces in a limit: passed |
| `lohuwika-spice`, without slow classes | 287 passed; 0 failed; 0 ignored |
| clippy, whole workspace | clean |
| full local run | 3143 passed 0 failed 17 ignored (batch of 238 293 294 295 297) |

## Test changes

None.

## Not verified, open points

- A library with such braces in a part that nobody used loaded before. It is refused now, as the ticket asks.
