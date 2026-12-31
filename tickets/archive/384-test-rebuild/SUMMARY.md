# 384 - Summary

- Result: full run 794 s before, 562 s after, with 178 more tests; quick run 348 s before the packages R3 to R5, 241 s after (Windows, 4 cores). `run --library library` 0.46 s before, 0.18 s after. Test programs of `lohuwika-cli`: 139 before, 43 after (44 with 074). New exact and balance checks.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `7e29af32`, `tickets/384-test-rebuild/PROGRESS.md`

Times of test runs vary by some 10 s. Times and counts above are without the tickets merged into `dev` on 2026-12-31 after 4cd85833.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | Reference formulas of `dc_exact.rs` are in the test, not in `tests/oracle/` | oracle folders are protected |
| 2026-12-31 | `test-levels-selftest.py` is run by hand | `cargo test` must not need Python |
| 2026-12-31 | `tests/session.rs` (074) is its own test program | it measures time |
| 2026-12-31 | Errors found are only reported: 385 to 390 | a fix changes behaviour |

## Rejected approaches

- Faster `short_on_line`: the step control would change, not the same bytes (389).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` (merged with `dev` 1b8fc976, Windows) | sum: 4405 passed; 0 failed; 25 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `python scripts/test-levels.py --check` on the log of that run | 4430 names, 0 differences |
| `python scripts/test-levels-selftest.py` | 8 tests, OK |
| CI of `7e29af32`: fmt, clippy, tests on Linux and Windows; `cargo deny`; `kicad-drc` | all green |
| Output files before and after the faster code | 102 files, same bytes |

## Test changes

None. No test deleted, no limit loosened. Test names of the bundled files got the module name in front; tests over 2 s moved to `speed_medium`.

## Not verified, open points

- In 13 of the balances the rounding of the output (10 digits) hides errors: 8 mechanical and 2 electrical of the DC motor, 1 BLDC, 2 wind turbine.
- 26 tests have a higher time class than they need. Only reported.
- Most tests are still integration tests. Next steps: `lohuwika-libcheck` tests without a program start, 210, 373.
- A new file in `crates/lohuwika-cli/tests/` needs a `[[test]]` entry or a line in a suite. Otherwise `test_targets` fails. This concerns the open branches of 080 and 200.
