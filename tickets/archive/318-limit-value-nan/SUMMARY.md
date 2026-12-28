# 318 - Summary

- Result: a `[[limits]]` value or limit that is not a number is E1470 with instance, limit and time, exit 3.
  Docs: [ratings.md](../../../docs/api/ratings.md#limits-a-part-declares).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/318-limit-value-nan/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | no new code: E1470 (W1470 with `--ratings warn`) with `value is not a number, max 0.5 1` | R1 asks for the exit code of a violated limit |
| 2026-12-23 | a value without a number is worse than any other value | the line names the more serious problem; one line per limit stays |
| 2026-12-23 | `min_time` counts from the first step without a number to the first step with one | there is no straight line to a value that is no number |
| 2026-12-23 | a `when` that is itself not a number counts as true, as before | a limit must not be hidden by a broken condition |
| 2026-12-23 | JSON: `worst` and `limit` can be `null`, version stays 1.4 | infinite values were `null` already; the schema did not allow it |
| 2026-12-23 | infinite values are not changed | R2 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test part_limits`, old code | 23 passed; 4 failed: the new tests. Exit 0, no message |
| `cargo test --release -p lohuwika-cli`, fast tests, before the last change | 1549 passed; 1 failed: `test` printed `-nan`. The sign of a NaN depends on the processor, so the check now gives a NaN without a sign |
| `cargo test --release -p lohuwika-cli --test part_limits --test ratings --test dc_sweep --test library_parts --test test_cmd --test test_pairs --test docs_commands`, final code | 142 passed; 0 failed |
| `cargo test --release -p lohuwika-spice -p lohuwika-libcheck`, fast tests, final code | 513 passed; 0 failed |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run | 3463 passed 0 failed 17 ignored (batch of 317 318 319 320 321) |

## Test changes

None.

## Not verified, open points

- The range of a curve with `extrapolation = "error"` uses the same check, so an input that is not a number is E1470 there too. There is no own test for it.
- Not run on Windows or macOS.
