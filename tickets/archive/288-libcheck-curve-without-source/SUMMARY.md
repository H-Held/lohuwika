# 288 - Summary

- Result: `lohuwika-libcheck` warns with W0096 about a curve file without `# Source: <text>`, once per file, with file
  and line. `library/SPEC.md` 13.3 names the rule. Two shipped curve files got the line (`generic_fan_4pin.csv`,
  `generic_load_custom_iv.csv`).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/288-libcheck-curve-without-source/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | code W0096, next free number of the data files | rule in `library/docs/ERRORS.md` |
| 2026-12-23 | the line of the message is the line with the empty `# Source:`, else line 1 | a missing line has no place |
| 2026-12-23 | only files of `[[curves]]`, not the reference data of `[[tests.expect]]` | the ticket says curve file |
| 2026-12-23 | a file with a format error gets no W0096 | the error comes first, and no fixture output changes |
| 2026-12-23 | `# Source:` may stand in any comment line, also at the end; upper and lower case count | R1 says "in its comment lines" |
| 2026-12-23 | new public field `CsvCache::without_source` | the text is read once, the message comes from the check of the curve |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck --test curve_source` (C1, C2, edge cases) | 6 passed; 0 failed |
| `library_parts_validate_without_warnings` (C3: shipped library with `--deny-warnings`) | passed |
| `cargo test --release -p lohuwika-libformat -p lohuwika-libcheck`, without the test changes | 10 failed, see "Test changes" |
| the same with `target/288-test-changes.diff` | 327 passed; 0 failed; 2 ignored |
| `lohuwika-cli`: `test_pairs`, `loads`, `library_parts`, `docs_commands`, `regress_223`, `regress_224`, `package`, `generic_targets` | 97 passed; 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run | 3098 passed 0 failed 17 ignored (batch of 233 237 288 101) |

## Test changes

Made in a commit of their own (TC-288-1, TC-288-2). These ten tests failed without them:

| Test | Why it fails |
|---|---|
| `code_table_is_sorted_and_complete` (libformat `tests/public_api.rs`), `codes_text_lists_all_codes`, `codes_json_lists_all_codes` (libcheck `tests/cli.rs`), `every_code_has_negative_test` (libcheck `tests/ctest.rs`) | fixed number of codes: 63, now 64. The last one also wants a fixture below `library/tests/invalid` for each code |
| `valid_curves_interpolation`, `valid_load_modes`, `invalid_e0005_branch_mode_key`, `invalid_e0092_not_increasing`, `invalid_e0093_column_missing`, `invalid_e0094_unknown_curve` (libcheck `tests/fixtures.rs`) | their curve files have no `# Source:` line, so W0096 is one message too many |

Changes:

- TC-288-1: 63 becomes 64 in four places; new fixture `invalid/W0096_no_source`, left out of the comparison with the
  old C++ program in `differential_skip.txt`. `skip_list_is_valid` still passes (121 of 497 cases left out, limit
  a quarter).
- TC-288-2: `# Source: made for this test` as the last line of `iv.csv` and `table.csv` (valid), `iv.csv` and
  `E0092_not_increasing.csv` (invalid). No `.expected` file changes, because the line stands at the end.
- Rows for `docs/TEST_CHANGES.md` are in the diff.

With the diff all tests of both crates passed (327 passed, 0 failed, 2 ignored).

## Not verified, open points

- The comparison with the old C++ program was not run (the program is not here).
- Users with own libraries and `--deny-warnings` get exit code 1 until they add the line.
