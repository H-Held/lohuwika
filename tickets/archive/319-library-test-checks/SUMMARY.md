# 319 - Summary

- Result: `lohuwika-libcheck check` refuses tests of parts that check nothing or can only fail: wrong units in `[[tests.expect]]`
  (E0031), empty `expect` (E0005), `min` above `max` (E0034), a sweep without points or with more than 100000 (E0206), `at` behind the last point of a sweep
  (E0112), `params` outside of the limits (E0033). Docs: [SPEC section 14](../../../library/SPEC.md#14-reference-tests).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/319-library-test-checks/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | an empty `expect` is E0005 | as for other lists that need an entry |
| 2026-12-23 | a sweep without points or with more than 100000 is E0206 with the text of the engine; a negative `step` keeps E0033 | code and text are stable, both programs refuse the same sweeps |
| 2026-12-23 | the condition is in both crates, a test in `lohuwika-spice` compares them | a shared function would be new public API only for this |
| 2026-12-23 | `at` between two points stays valid | the engine interpolates |
| 2026-12-23 | `ParamInfo` of `lohuwika-libformat` has `min` and `max` | the check of `params` needs them |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat -p lohuwika-spice` (C1 to C3), fast tests, before TC-319-3 | 661 passed; 4 failed (code counts); 2 ignored |
| `lohuwika-libcheck` and `lohuwika-libformat` with TC-319-3 | 373 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cli`, 18 test files that use parts, `test_pairs`, `docs_commands`, fast tests | 343 passed; 0 failed |
| `nested_part_checks` with TC-319-1 on the old code | 8 passed; 0 failed |
| `test_checks` with the old code, first version (a sweep downwards as E0034) | 3 of 5 fail, as wanted; the other 2 are for valid tests |
| `lohuwika-libcheck check --deny-warnings library/` (C4) | checked 62 files: 0 errors, 0 warnings |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3463 passed 0 failed 17 ignored (batch of 317 318 319 320 321) |

## Test changes

- TC-319-1: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).
- TC-319-3: the number of codes 78 becomes 79 in four tests, because
  `lohuwika-libcheck` knows E0206 now, with one fixture and its line in `differential_skip.txt`. Details: `PROGRESS.md`.

## Not verified, open points

- Not run on Windows or macOS.
- The 2 ignored tests compare with the C++ program, which is not here.
- Parts of users with such tests are errors now, also when a netlist uses the part. They passed the check before.
