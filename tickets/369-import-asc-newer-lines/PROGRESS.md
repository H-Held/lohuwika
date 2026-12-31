# 369 - Progress

Updated: 2026-12-31 00:20 UTC

## State

Done: code, tests, docs, changelog. Tests failed before the fix (`.hb`, `K`, `F` commented, `invalid number 'list'` for `.dc`).

## Next step

Batch with other bug tickets, full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: `.dc` with `dec`, `oct` and `lin` is treated as `list`: `run` refuses all of them.
- 2026-12-31: a factor `{expression}` stays. The check of the netlist at the end of the import warns when `run` refuses it.
- 2026-12-31: `K` with a factor of 1 stays a comment, as R2 says. Whether `run` should take it is a question to Henry.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test import_asc` | 33 passed; 0 failed |
| `cargo test --release -p lohuwika-spice --lib asc` | 15 passed; 0 failed |

## Test changes

TC-369-1: `import_of_a_schematic_keeps_the_line_as_a_comment` (`harmonic_balance.rs`) expected the old behaviour that R1 changes. It now
expects the copied line. Evidence: [TEST_CHANGES.md](../../docs/TEST_CHANGES.md). `other_directives` still expects `K1 L1 L2 1` as a
comment, unchanged.
