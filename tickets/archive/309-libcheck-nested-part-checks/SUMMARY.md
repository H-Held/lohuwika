# 309 - Summary

- Result: `lohuwika-libcheck` and the start of a run find four kinds of errors in part files that passed before: values of `params`
  of a nested part (E0006, E0031), `I()` of a nested part (E0040), `[power]` with one pin twice (E0042), a wrong type in
  `[[tests.elements]]` (E0006). A cycle of features gives one message.
  Docs: [SPEC.md](../../../library/SPEC.md#93-elements-modelelements).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/309-libcheck-nested-part-checks/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | type and unit of `params` are compared in `check_part_set` | only there the other part is known; a list or a table is refused in the file itself |
| 2026-12-23 | `true` and `false` stay valid for a boolean parameter, `1` and `"2"` for an enum | the engine takes them and they mean something |
| 2026-12-23 | E0040 for `I(X1)`, hint: a `V` element of 0 V in series | existing code for unknown names in `I()`; the engine shows it as E0205, as every E0040 |
| 2026-12-23 | a probe `I(X1)` of a nested part in `[[tests.elements]]` is refused too | same gap: the engine has no current for it |
| 2026-12-23 | E0042 for `[power]` with one pin twice | the ticket proposes it |
| 2026-12-23 | the search for cycles goes on after a cycle | the early stop left features marked, that made the second message; two real cycles now give one message each |
| 2026-12-23 | new public types `GivenKind`, `GivenValue`, new field `PartRef::values` | the type of `PartRef::params` stays |

## Tests

| Command | Result (summary line) |
|---|---|
| `libcheck` `--test nested_part_checks`, `cli` `--test nested_part_values` | C1 to C5: tests `c1_` to `c5_` |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat`, without slow classes | 356 passed; 0 failed; 2 ignored (C++ program) |
| `cargo test --release -p lohuwika-spice`, without slow classes | 290 passed; 0 failed; 0 ignored |
| `lohuwika-cli`: `nested_part_values`, `library_parts`, `pin_current`, `power`, `test_cmd`, `test_pairs`, `docs_commands` | 103 passed; 0 failed; 0 ignored |
| new tests with the old source | 6 of 8 tests in `nested_part_checks` fail: no message each time, two messages for the cycle |
| all 317 tracked part files, tables and manifests one by one, and 36 folders, old and new `lohuwika-libcheck` | same output |
| C6: `lohuwika-libcheck check --deny-warnings library/` | checked 58 files: 0 errors, 0 warnings |
| clippy, whole workspace | clean |
| full local run | 3396 passed 0 failed 17 ignored (batch of 308 309 310 311 312) |

## Test changes

None.

## Not verified, open points

- A string or enum parameter of a nested part cannot get a word: `mode = "fast"` is E0032, before and now. Not in this ticket,
  needs its own.
- A number outside of `min` and `max`, or a word that is no choice, is still found only by the run (E0202, E0210).
- A library with such an error in a part that nobody used loaded before. It is refused now, as the ticket asks.
