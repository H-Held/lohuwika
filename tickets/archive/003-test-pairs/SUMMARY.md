# 003 - Summary

- Result: every command, option, netlist feature and diagnostic code has a positive and a negative
  test, listed in [docs/TEST_PAIRS.md](../../../docs/TEST_PAIRS.md). A test keeps the list complete.
- Merged into: dev
- Version impact: none
- Last complete progress: commit `a4a50d1`, `tickets/003-test-pairs/PROGRESS.md`

## Result

- Check: `crates/lohuwika-cli/tests/test_pairs.rs`. It compares the list with the CLI help, the
  diagnostic codes and the names of all tests. Errors: `TEST_PAIRS: <feature>: missing <positive|negative>
  test`, `TEST_PAIRS: <feature>: unknown test <name>`.
- Missing pairs found and filled: E1334, E1335, E1336 (`lohuwika-layout`), E1366 (`lohuwika-route`),
  `--seed` and `lohuwika cache` (`crates/lohuwika-cli/tests/usage_errors.rs`).
- Whoever adds a command, an option or a code now has to add its row, otherwise the test fails.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | The check is a Rust test, no new CI step | `rust.yml` runs all tests on every push; no change of `.github/` needed |
| 2026-12-22 | A feature without a row is also an error | otherwise a new code is forgotten |
| 2026-12-22 | An ignored test does not count | it does not run in CI |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test test_pairs` | `3 passed; 0 failed` |
| new tests against a deliberately wrong copy (C4) | fail, as wanted |
| new features of 035, 068, 220 before their rows were added | found: 12 errors, each with its name |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1943 passed 0 failed 16 ignored |

## Test changes

None: only new tests.

## Not verified, open points

- C6 of eval.md asks for exit 1. `cargo test` ends with 101 when a test fails. The error texts are as
  required.
- The list names one test per kind. Whether that test covers every case of a feature is not checked.
