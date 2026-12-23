# 319 - Progress

Updated: 2026-12-23 12:10 UTC

## State

R1 to R4 are done with tests and docs. The branch `ticket/305-max-ram-peak-varies--batch` is merged into this branch.
TC-319-1 is accepted and made. TC-319-2 is refused: a sweep without points is E0206 in the check too.
Four old tests that count the codes fail, because `lohuwika-libcheck` knows E0206 now (TC-319-3, not decided).

## Next step

Decide about TC-319-3. Then commit TC-319-1 and TC-319-3 on their own, full local run, merge.

## Decisions and assumptions

- 2026-12-23: an empty `expect` is E0005, as an empty `[[reference_layout.roles]]`. Why: no new code is needed.
- 2026-12-23: a sweep downwards or with more than 100000 steps is E0206 with the text of the engine. Why: the code and the text
  are stable. A negative `step` keeps E0033 and gets no second message.
- 2026-12-23: the condition is in both crates, and a test in `lohuwika-spice` compares them. Why: a shared function would be new public
  API only for this.
- 2026-12-23: `at` between two points of a sweep stays valid. Why: the engine interpolates. Only `at` behind the last point is E0112.
- 2026-12-23: `ParamInfo` has `min` and `max` now. Why: the check of `params` needs them.

## Ideas

None.

## Rejected approaches

- E0034 for a sweep downwards: the engine already has E0206 for it, and `sweep_without_or_with_too_many_points` checks this.
- E0206 without an entry in the table of codes: `explain` would not know a code that the check prints.
- No unit check when the probe has another error: TC-319-1 would still be needed for `I(a)` with `"1 V"`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat -p lohuwika-spice` (C1 to C3), fast tests | 661 passed; 4 failed (code counts, TC-319-3); 2 ignored |
| `lohuwika-libcheck` and `lohuwika-libformat` with the proposed TC-319-3 | 373 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cli`, 18 test files that use parts, `test_pairs`, `docs_commands`, fast tests | 343 passed; 0 failed |
| `nested_part_checks` with TC-319-1 on the old code | 8 passed; 0 failed |
| `test_checks` with the old code, first version (a sweep downwards as E0034) | 3 of 5 fail, as wanted; the other 2 are for valid tests |
| `lohuwika-libcheck check --deny-warnings library/` (C4) | checked 62 files: 0 errors, 0 warnings |
| clippy, whole workspace; `cargo fmt --all --check` | clean |

## Test changes

- TC-319-1, made: `nested_part_in_a_test_is_checked` (`lohuwika-libcheck`, `tests/nested_part_checks.rs`). The expected value of a
  current is `"1 A"` instead of `"1 V"`. Expected results stay. Evidence: SPEC 5.2. The commit holds only this file and
  `docs/TEST_CHANGES.md`.
- TC-319-2, refused: `sweep_without_or_with_too_many_points` stays as it is and passes.
- TC-319-3, proposed, not made: number of codes 78 becomes 79 in `code_table_is_sorted_and_complete` (`lohuwika-libformat`),
  `codes_text_lists_all_codes`, `codes_json_lists_all_codes` and `every_code_has_negative_test` (`lohuwika-libcheck`). With it a fixture
  `library/tests/invalid/E0206_sweep_without_points`, which `every_code_has_negative_test` needs, and its line in
  `tests/differential_skip.txt`. Then 125 of 501 cases are left out; `skip_list_is_valid` allows less than a quarter, so there is
  no place for another one.

## Open problems

TC-319-3.
