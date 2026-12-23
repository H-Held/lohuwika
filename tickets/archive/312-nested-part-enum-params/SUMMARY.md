# 312 - Summary

- Result: `params` of an element with `part` take a word for an `enum` or `string` parameter, in `lohuwika-libcheck` and in the run, as an
  `X` line does. `lohuwika-libcheck` reports a word that is not in `choices` (E0007) and a fixed number outside of `min` and `max` of
  the nested part (E0033). Docs: [SPEC.md](../../../library/SPEC.md#93-elements-modelelements).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/312-nested-part-enum-params/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | existing codes E0007 and E0033, also in the run | the run loads a library through the same check; E0202 and E0210 are codes of the engine, not of `lohuwika-libcheck`. An `X` line keeps them |
| 2026-12-23 | strings are read as a quantity only in `check_part_set` | the type is known only there; for an unknown part or parameter only that is reported, no longer E0032 too |
| 2026-12-23 | case does not count, `"2.0"` and `2` are the word `2`, `"{2}"` too | the engine took all of them before |
| 2026-12-23 | an expression for an `enum` is E0007 | the run stopped with E0210: a number is no word |
| 2026-12-23 | the word counts as written in the run (`ElementDef::texts`) | `10k` was read as 10000 and refused with E0210 |
| 2026-12-23 | `Given` and `instance.rs` are not changed | 017 changes them; its `Given::number` reads `text`, which has the word now |
| 2026-12-23 | `GivenKind` of 309 has other variants, `ParamInfo` has `min` and `max`, `util::is_choice` is new | public items of the crate `lohuwika-libformat` |

## Tests

| Command | Result (summary line) |
|---|---|
| 308 and 309 merged, before the change: `nested_part_short`, `nested_part_checks`, `nested_part_values` | 15 passed; 0 failed. After that only a path in two tests of `lohuwika-cli` was changed for Windows |
| `libcheck` and `cli` `--test nested_part_words` | C1 to C4: tests `c1_` to `c4_`, 7 passed |
| new tests with the old source | 5 of 7 fail: `fast` is E0032, a value above `max` has no message. The other two check what stays |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat`, without slow classes | 364 passed; 0 failed; 2 ignored (C++ program) |
| `cargo test --release -p lohuwika-spice`, without slow classes | 290 passed; 0 failed; 0 ignored |
| `lohuwika-cli`: `nested_part_short`, `nested_part_values`, `nested_part_words`, `library_parts`, `pin_current`, `test_cmd`, `test_pairs`, `docs_commands` | 94 passed; 0 failed; 0 ignored |
| all 317 tracked part files, tables and manifests one by one, and 36 folders, `lohuwika-libcheck` before and after | same output |
| `lohuwika-libcheck check --deny-warnings library/` | checked 58 files: 0 errors, 0 warnings |
| clippy, whole workspace | clean |
| full local run | 3396 passed 0 failed 17 ignored (batch of 308 309 310 311 312) |

## Test changes

None.

## Not verified, open points

- A fraction for an `integer` parameter and a number other than 0 and 1 for a `boolean` one are still found only by the run (E0210).
- `params` of `[[tests]]` were not changed: a word there that is a quantity (`10k`) is not checked by a test.
- An `enum` of the outer part cannot be given on to a nested part: `mode = "{mode}"` was an error of the run, now of the check.
- 017 is not merged. A trial merge of the 6 common files had no conflict; the two were not built or run together.
- A library with such an error in a part that nobody used is refused now.
