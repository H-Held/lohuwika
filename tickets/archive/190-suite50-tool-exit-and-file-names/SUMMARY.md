# 190 - Summary

- Result: R1 and R2 met. `case` keeps CSV errors (exit 1) and run errors (exit 2) apart;
  "value not finite" names the file with the value.
- Merged into: `dev`
- Version impact: none (developer tool)
- Last complete progress: commit `18b0283`, `tickets/190-suite50-tool-exit-and-file-names/PROGRESS.md`
- Base commit: `787012a` (lock on `dev`).

## Finding checked

- R1 finding was half right. `case` caught every `one_case` error, printed `FAIL`, ended with
  exit 1. So a CSV error already gave exit 1, but a failed run gave exit 1 too (README:
  exit 2). Cause as in rd.md: `.map_err(|e| e.0)` made the CSV error a plain `String`.
- R2 finding true: `compare t.csv r.csv`, `t.csv` row `1,NaN` gave `r.csv: value not finite at t = 1`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-21 | `one_case` returns `Failure`; `case` checks all netlists, prints `<netlist>: FAIL <error>` for each failure, ends with exit 2 and `N of M netlists failed to run` if a run failed, else exit 1 on a CSV error or failed check | R1 ("as `compare` and `accuracy`") and README: CSV error exit 1, run failed exit 2. Going on after a failed run keeps the old use: check many netlists in one call |
| 2026-12-21 | Errors before the run (no `* suite50:` line, unreadable netlist) count as run errors, exit 2 | Same type as before 176 split (`Failure::Run`); not a CSV comparison |
| 2026-12-21 | Both files bad at the same time: the `points` file of `one_way` (first: the reference) is named | rd.md edge case "the first one read is named": its row is read before the other file's range |
| 2026-12-21 | No CHANGELOG entry, no docs/TASKS.md change | Developer tool, version impact none; 176 (same tool) had no entry either |
| 2026-12-21 | README: exit 1 list names "a value that is not finite" and "also so for `case`"; exit 2 says `case` checks the other netlists first | Documents R1, R2 |

## Rejected approaches

- `case` stops at the first failed run: loses the results of the other netlists.

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: test `case_with_a_short_reference_row_ends_with_exit_one` (fake baseline script, reference row 3 with 1 cell: `Failure::Csv` `<data>/ref/c1.csv: line 3: 1 cells, the header has 2`, `case` result exit 1). By hand with the release tool and a fake engine: `x.cir: FAIL .../ref/x.csv: line 3: 1 cells, the header has 2`, exit 1 |
| C2 | pass: test `a_value_that_is_not_finite_names_its_file` (both argument orders, `inf` too). By hand: `suite50 compare t.csv r.csv`: `suite50: error: t.csv: value not finite at t = 1`, exit 1 |

New test `case_with_a_failed_run_ends_with_exit_two`: failed engine run gives exit 2 and
`2 of 2 netlists failed to run`.

Proof the tests find the bugs: on the code before the fix (only `case_in` split out)
`a_value_that_is_not_finite_names_its_file` and `case_with_a_failed_run_ends_with_exit_two`
FAILED (13 passed; 2 failed); the `one_case` part of the C1 test did not compile
(`String` has no `exit_code`).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked` in `scripts/bench/suite50/tool` (required tests C1, C2) | `test result: ok. 15 passed; 0 failed; 0 ignored` |
| `cargo clippy --all-targets --locked -- -D warnings` in the tool | clean (also on base now) |
| `cargo fmt --check` in the tool; `cargo fmt --all --check` | clean |
| `cargo test --workspace --release --locked --no-fail-fast -- --skip speed_medium --skip speed_slow` | 143 test binaries: 1724 passed, 4 failed, 5 ignored. The 4: `lohuwika-layout --test field` C1, C4, C5, C6, `no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER` (no browser on this Linux machine) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | `Finished`, exit 0 |

The 4 browser tests are no part of this change: the tool is its own Cargo workspace
(`scripts/bench/suite50/tool`), the root workspace has the same files as `dev` `787012a`.
Decision: merge anyway; CI (with a browser) runs them.

## Test changes

None (3 new tests, no existing test changed).

## Not verified, open points

- The `case` tests use a `/bin/sh` script; `#[cfg(unix)]`, not run on Windows.
- `case` with a real engine and the suite50 netlists not run (the tool logic is covered by
  the fake engine).
