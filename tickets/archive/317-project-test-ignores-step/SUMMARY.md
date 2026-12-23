# 317 - Summary

- Result: `lohuwika test` with a `.step` netlist is an error with file and line (status `error`, exit 1), not a PASS for one value.
  Docs: [test.md](../../../docs/api/test.md#errors).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/317-project-test-ignores-step/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | error, not a test of every step | the ticket allows both. The report has one failure per test and `-o` one table; steps need a new report version. Can be added later without a break |
| 2026-12-23 | code E1012, the code of other netlists that `test` cannot use; the text names the line | no new code for a case that may go away |
| 2026-12-23 | a `.step` line that `run` refuses keeps its code and text (E1050, E1053) | same message in both commands. A `.step` in an include was E1012 in `test`, now E1053 |
| 2026-12-23 | no JUnit check | `lohuwika test` has no JUnit output, only `--json` |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test test_cmd`, old code | 29 passed; 1 failed: the new test. Exit 0, `PASS` |
| `cargo test --release -p lohuwika-cli`, fast tests | no failure; the count was not kept |
| `cargo test --release -p lohuwika-cli --test test_cmd --test step --test test_pairs --test docs_commands` | 52 passed; 0 failed |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run | 3463 passed 0 failed 17 ignored (batch of 317 318 319 320 321) |

## Test changes

None.

## Not verified, open points

- Projects with a `.step` netlist that passed before end with exit 1 now. Please review: version impact stays Z as in the ticket.
- Not run on Windows or macOS.
