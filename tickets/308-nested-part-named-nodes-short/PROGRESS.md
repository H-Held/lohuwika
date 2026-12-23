# 308 - Progress

Updated: 2026-12-23 10:06 UTC

## State

Code, tests and docs are done.

- Result: `when_disabled = "short"` of an element with `part` connects its two nodes also when `nodes` is a table. Another number
  of nodes than 2 is E0042 in both forms, in `lohuwika-libcheck` and at the start of a run.
  Docs: [SPEC.md](../../library/SPEC.md#8-features).

## Next step

Review, full run, merge.

## Decisions and assumptions

- 2026-12-23: the engine does not look up the pin order of a part that is off. Why: a short has no direction, and the list form does not look up the part either.
- 2026-12-23: one check in libformat for both programs. Why: the engine loads every library through it.
- 2026-12-23: a table counts only for an element with `part`. Why: a primitive with a table has its own error E0006 already, a second one would not help.
- 2026-12-23: a part with one of two pins in the table gives two E0042: number of nodes, and the pin that is not connected. Why: both are true; the list form does the same.

## Ideas

None.

## Rejected approaches

- New fixtures below `library/tests`: the C++ program does not know these errors, and the skip list is at its limit.

## Tests

| Command | Result (summary line) |
|---|---|
| `cli` and `libcheck` `--test nested_part_short` | C1 `c1_named_nodes_are_shorted_as_a_list`, C2 `c2_part_with_three_pins_is_e0042` |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat`, without slow classes | 350 passed; 0 failed; 2 ignored (C++ program) |
| `cargo test --release -p lohuwika-spice`, without slow classes | 290 passed; 0 failed; 0 ignored |
| `lohuwika-cli`: `nested_part_short`, `library_parts`, `pin_current`, `coupled_inductor`, `test_cmd`, `test_pairs`, `docs_commands` | 99 passed; 0 failed; 0 ignored |
| new tests with the old source | 3 of 5 fail: c1: v(a) = 9.99998999 V, not 0 V; c2: exit 0; libcheck: exit 0, no message |
| all 317 tracked part files, tables and manifests one by one, and 36 folders, old and new `lohuwika-libcheck` | same output |
| `lohuwika-libcheck check --deny-warnings library/` | checked 58 files: 0 errors, 0 warnings |
| clippy, whole workspace | clean |

## Test changes

None.

## Open problems

- No part of the library uses this form: only the parts of the tests show it.
- A library with 3 pins and `short` in a table loaded before. It is refused now, as the ticket asks.
