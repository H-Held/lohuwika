# 296 - Summary

- Result: `lohuwika-libcheck explain`, `codes` and `library/docs/errors/` know the 14 codes E0260 to E0273. A test finds a code in the
  source without an `explain` text. Docs: [ERRORS.md](../../../library/docs/ERRORS.md).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/296-explain-of-stimulus-codes/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | E0264, E0271 and E0272 are in the list too, although only `lohuwika` prints them | R1: every code that a program prints |
| 2026-12-23 | fixtures next to the tests of `lohuwika-libcheck` (11) and `lohuwika-cli` (3), not below `library/tests` | there, 177 of 553 cases would be left out of the comparison with the C++ program, the limit is a quarter |
| 2026-12-23 | the source test reads the engine crates only for E0260 to E0273 | their other codes are listed in `docs/api` |

## Tests

| Command | Result (summary line) |
|---|---|
| `lohuwika-libcheck` and `lohuwika-libformat`, with TC-296-1 | 332 passed; 0 failed; 2 ignored |
| the same without TC-296-1 | 4 failed: fixed number of codes |
| `lohuwika-cli`: `stimulus_codes`, `stimulus`, `test_pairs`, `docs_commands` | 53 passed; 0 failed; 0 ignored |
| `explain_knows_the_codes`, `every_code_in_the_source_has_a_text` with the old source | both fail |
| clippy, whole workspace | clean |
| full local run | 3189 passed 0 failed 17 ignored (batch of 296 291 292 231 232) |

## Test changes

TC-296-1: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md): number of codes 64 becomes 78, and
`every_code_has_negative_test` also reads the two new fixture folders.

## Not verified, open points

- The comparison with the old C++ program was not run here (no C++ program).
- W0260 is not in `explain`. The table is sorted by the number alone, so E0260 and W0260 cannot both be in it.
