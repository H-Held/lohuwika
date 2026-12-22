# 003 - Progress

Updated: 2026-12-22

## State

- `docs/TEST_PAIRS.md`: commands, options, features, all codes, each with a positive and a negative test.
- Check: `crates/lohuwika-cli/tests/test_pairs.rs`.
- Missing tests added: E1334, E1335, E1336 (`lohuwika-layout`), E1366 (`lohuwika-route`), `--seed`,
  `lohuwika cache` (`crates/lohuwika-cli/tests/usage_errors.rs`). Everything else had a pair.

## Next step

Rows of 035, 068, 220 are added: E0530, E0730, E0960, `layout crossings`, `--ipc-check`, `--strict`,
`--delta-t`, `.meas` with an expression. Full run, then merge.

## Decisions and assumptions

| Date | What | Why |
|---|---|---|
| 2026-12-22 | The check is a Rust test, no new CI step | `rust.yml` runs all tests on every push; no change of `.github/` needed |
| 2026-12-22 | A command, option or code without a row is also an error | otherwise a new code is forgotten; text: `missing positive test`, `missing negative test` |
| 2026-12-22 | An ignored test does not count | it does not run in CI |
| 2026-12-22 | C6: `cargo test` ends with 101, not 1 | the check is a test; text as in R3 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test test_pairs --test usage_errors` | 3 passed, 2 passed |
| `cargo test --release -p lohuwika-layout --test mech -- e133` | 8 passed |
| `cargo test --release -p lohuwika-route --test route -- e1366` | 1 passed |
| C4: temporary copy with wrong code in `layout`, `route`, `cli` | `invalid_config_is_e1334`, `files_that_cannot_be_written_are_e1366`, both tests of `usage_errors.rs` fail |

## Test changes

None: only new tests.
