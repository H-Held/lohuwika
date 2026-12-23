# 296 - Progress

Updated: 2026-12-23 07:48 UTC

## State

Code, texts, fixtures and new tests are done. Four existing tests fail until the test change below is accepted. The branch
contains ticket 288.

## Next step

Coordinator: accept or refuse TC-296-1, then `git apply target/296-test-changes.diff`, full run, merge.

## Decisions and assumptions

- 2026-12-23: all 14 codes are in `CODES`, also E0264, E0271 and E0272, which only `lohuwika` prints. Why: R1 says "that a
  program prints".
- 2026-12-23: the fixtures are next to the tests that run them, in `crates/lohuwika-libcheck/tests/fixtures/stimulus` (11 codes) and
  `crates/lohuwika-cli/tests/data/stimulus_codes` (3 codes). Why: below `library/tests` they would leave 177 of 553 cases out of the
  comparison with the old C++ program. The limit of `skip_list_is_valid` is a quarter (138). The limit is not changed.
- 2026-12-23: R2 reads the source of `lohuwika-libformat` and `lohuwika-libcheck` for every code, and the source of
  `lohuwika-spice` and `lohuwika-cli` only for E0260 to E0273. Why: the other codes of the engine are listed in `docs/api`, not in `explain`.

## Rejected approaches

- 14 fixtures below `library/tests/invalid`: above the limit of the skip list.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` without the test change | 4 failed, see "Test changes" |
| the same with `target/296-test-changes.diff` | 332 passed; 0 failed; 2 ignored (C++ program) |
| `cargo test --release -p lohuwika-cli --test stimulus_codes --test stimulus --test test_pairs --test docs_commands` | 53 passed; 0 failed; 0 ignored |
| clippy, whole workspace; `cargo fmt --check`, both with the diff applied | clean |

Before the fix, `explain_knows_the_codes` failed with "unknown code `E0260`; did you mean `E0060`?", and
`every_code_in_the_source_has_a_text` named 12 codes of `lohuwika-libformat`.

## Test changes

Needed, not made:

- TC-296-1: `code_table_is_sorted_and_complete`, `codes_text_lists_all_codes`, `codes_json_lists_all_codes` and
  `every_code_has_negative_test`: the number of codes is 78 instead of 64. The last one also reads the two folders of fixtures. It
  takes only E0260 to E0273 from there. The reasons in `differential_skip.txt` name the new codes; no new entry. The row for
  `docs/TEST_CHANGES.md` is in the diff.
- Proof with the diff: without `E0266_seed.expected` the test says "codes without a negative test in tests/invalid: ["E0266"]". With
  a fixture of E0001 in the new folder it says "E0001_x.expected: belongs to tests/invalid".

## Open problems

- W0260 (`lohuwika` only) is still not in `explain`. The ticket names E0260 to E0273, and the table is sorted by the number alone, so
  E0260 and W0260 cannot both be in it.
