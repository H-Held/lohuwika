# 295 - Progress

Updated: 2026-12-23 07:48 UTC

## State

Code, tests and docs are done. The full run and the merge are open.

## Next step

Review, full run, `SUMMARY.md`, merge.

## Decisions and assumptions

- 2026-12-23: code E0080 with a text of its own: "`expr` in output `iout` must be an expression without braces". The column is that of
  the brace.
- 2026-12-23: the rule holds for `expr`, `input`, `when` and `guard` of the model. The engine was run with braces in `expr`,
  `input`, `when` and `guard`: E0209 "operand expected" each time. So no library that runs today is refused. `on` with braces was
  E0080 before too, unchanged.
- 2026-12-23: `value` and `when` of `[[limits]]` still accept braces. Why: the engine takes them (`library-test` passes), such
  libraries work today. SPEC section 5.1 now names this exception.

## Rejected approaches

- Refusing braces in `[[limits]]` too: breaks libraries that work.
- Accepting braces in the engine: against SPEC section 5.1.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` and `-p lohuwika-cli` (`test_pairs`, `docs_commands`, `library_parts`, `part_limits`, `state_machines`), without slow classes | 412 passed; 0 failed; 2 ignored (C++ program) |
| `cargo test --release -p lohuwika-spice`, without slow classes | 287 passed; 0 failed; 0 ignored |
| clippy, whole workspace; `cargo fmt --check` | clean |

Before the fix, `braces_around_an_expression_are_refused` failed: "left: (Some(0), []), right: (Some(1), ["57:10 E0080 `expr` in output
`iout` must be an expression without braces"])".

## Test changes

None.

## Open problems

None.
