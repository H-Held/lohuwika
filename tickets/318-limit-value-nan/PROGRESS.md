# 318 - Progress

Updated: 2026-12-23 12:14 UTC

## State

Code, tests and docs are done. Not committed.

## Next step

Review, full local run, commit.

## Decisions and assumptions

- 2026-12-23: no new code: E1470 (W1470 with `--ratings warn`) with `value is not a number, max 0.5 1`. Why: R1 asks for the exit code of a violated limit.
- 2026-12-23: a value without a number is worse than any other value. Why: the line names the more serious problem; one line per limit stays.
- 2026-12-23: `min_time` counts from the first step without a number to the first step with one. Why: there is no straight line to a value that is no number.
- 2026-12-23: a `when` that is itself not a number counts as true, as before. Why: a limit must not be hidden by a broken condition.
- 2026-12-23: JSON: `worst` and `limit` can be `null`, version stays 1.4. Why: infinite values were `null` already; the schema did not allow it.
- 2026-12-23: infinite values are not changed. Why: R2.

## Ideas

None.

## Rejected approaches

- A new error code: the same limit would have two codes.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test part_limits`, old code | 23 passed; 4 failed: the new tests. Exit 0, no message |
| `cargo test --release -p lohuwika-cli`, fast tests, before the last change | 1549 passed; 1 failed: `test` printed `-nan`. The sign of a NaN depends on the processor, so the check now gives a NaN without a sign |
| `cargo test --release -p lohuwika-cli --test part_limits --test ratings --test dc_sweep --test library_parts --test test_cmd --test test_pairs --test docs_commands`, final code | 142 passed; 0 failed |
| `cargo test --release -p lohuwika-spice -p lohuwika-libcheck`, fast tests, final code | 513 passed; 0 failed |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

None.

## Open problems

- The range of a curve with `extrapolation = "error"` uses the same check, so an input that is not a number is E1470 there too. There is no own test for it.
- Not run on Windows or macOS.
