# 187 - Summary

- Result: done. A `--format bin` file of a run whose `.tran` start drops rows gets no key
  (R1). `--reuse` of it: `lohuwika: error E1461: result file has no circuit information`,
  exit 1, no output file. Before: other `.meas` value, exit 0. No start or start 0: key as
  before, `--reuse` unchanged (R2). Cache entries unchanged (all rows).
- Code: `cache::key_for_file` takes the start; key only if the first row is not before it
  (the exact complement of `table_file::after_start`). Call in `lib.rs`.
- Docs: `docs/api/cache.md`, E1461 row and note under "What decides a hit".
- Merged into: `dev`
- Version impact: Z
- Last complete progress: commit `82e9d8b`.

## Decisions

- Dennis, 2026-12-21: merge without the 4 `field.rs` browser tests, as 135 and 189. No
  headless browser on this machine; CI has Chrome.
- 2026-12-21: R1 option refuse (E1461), not same values. Same values would need the rows
  before the start in the file: the file would show rows the CSV drops, or need a format
  change (out of scope). E1461 exists: no new code, no new `explain` text.
- 2026-12-21: no breaking change. Files of older builds already fail with E1460 (key holds
  version and program checksum).
- 2026-12-21: edge "start before the first sample": `.tran` refuses a start below 0
  (`tstart must be at least 0 and below tstop`); the first sample is t=0. So only start 0.
- 2026-12-21: `docs/TASKS.md` unchanged: ticket has `Task: none`.

## Rejected approaches

- Write all rows into a keyed file: output of `--format bin` differs from the CSV.
- Key with a flag "rows dropped" and load anyway: still wrong measurements.

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: Findings netlist, start 20u: `error E1461: result file has no circuit information`, exit 1. Test `reuse_refuses_a_file_without_the_rows_before_the_start` |
| C2 | pass: same without start: reuse exit 0, same `vmax` (0.864743). Test `reuse_takes_a_file_whose_start_drops_no_row` (no start, start 0) |

## Tests

New in `crates/lohuwika-cli/tests/cache.rs`:

- negative `reuse_refuses_a_file_without_the_rows_before_the_start`: exact code and text,
  exit 1, no output file, result file unchanged. Failed before the fix (`left: 0`,
  `right: 1`: exit 0).
- positive `reuse_takes_a_file_whose_start_drops_no_row`: same CSV and `vmax` as a new run.

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test cache` | `test result: ok. 16 passed; 0 failed; 0 ignored`; with 188 merged: `19 passed; 0 failed` |
| `cargo test --workspace --release --locked --no-fail-fast` (all time classes, state with `dev` incl. 188 merged) | sum of `test result` lines: 1742 passed, 4 failed, 14 ignored (before 188: 1738 passed); the 4 = `lohuwika-layout --test field` c1, c4, c5, c6: `no headless browser` (see Decisions) |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |

## Test changes

None. 2 tests added.

## Open points

- `lohuwika-layout --test field` (4 viewer tests) only in CI.
- Only Linux verified locally. macOS and Windows only by CI. No `cfg`-specific code.
- A file with start can not be reused at all now; `--cache` works for such runs.
