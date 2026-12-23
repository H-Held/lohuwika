# 317 - Progress

Updated: 2026-12-23 12:14 UTC

## State

Code, tests and docs are done. Not committed.

## Next step

Review, full local run, commit.

## Decisions and assumptions

- 2026-12-23: error, not a test of every step. Why: the ticket allows both. The report has one failure per test and `-o` one table; steps need a new report version. Can be added later without a break.
- 2026-12-23: code E1012, the code of other netlists that `test` cannot use; the text names the line. Why: no new code for a case that may go away.
- 2026-12-23: a `.step` line that `run` refuses keeps its code and text (E1050, E1053). Why: same message in both commands. A `.step` in an include was E1012 in `test`, now E1053.
- 2026-12-23: no JUnit check. Why: `lohuwika test` has no JUnit output, only `--json`.

## Ideas

None.

## Rejected approaches

- A notice and one run: a script would still see PASS.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test test_cmd`, old code | 29 passed; 1 failed: the new test. Exit 0, `PASS` |
| `cargo test --release -p lohuwika-cli`, fast tests | no failure; the count was not kept |
| `cargo test --release -p lohuwika-cli --test test_cmd --test step --test test_pairs --test docs_commands` | 52 passed; 0 failed |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

None.

## Open problems

- Projects with a `.step` netlist that passed before end with exit 1 now. Please review: version impact stays Z as in the ticket.
- Not run on Windows or macOS.
