# 208 - Progress

Updated: 2026-12-21 11:55 UTC

## State

- Base commit: `574b577` (`dev` at lock time).
- Review done (findings below). Refactors A1, B1, B2, G1, F1 committed. Benchmark F1 done.
- Locked tickets besides 208: none, nothing skipped so far.

## Next step

- Affected tests, fmt, clippy, suite50 `same`; then full run, report, merge.

## Findings

| # | File | Kind | Finding | Result |
|---|---|---|---|---|
| A1 | core `compiled/team.rs` | duplication | `failure.lock().unwrap_or_else(PoisonError::into_inner)` twice | fixed: `Team::first_failure` |
| B1 | core `compiled/run.rs` `Failure::Singular` | wrong doc | also a solution that is not finite | fixed |
| B2 | core `compiled/run.rs` test `continued` | wrong doc | says it returns the `Sim`, returns a tuple | fixed |
| B3 | core `compiled/run.rs` `op_retries` | dead code | read only by tests | kept: tests need the count; costs nothing |
| B4 | core `compiled/run.rs` `Failure::Source` | missing test | no test reaches it | kept: 205 found no circuit that fails the source check in the operating point |
| F1 | cli `table_file.rs` `Thinner::rows` | performance | anchor copied (heap) for every row | fixed: taken out and put back; benchmark below |
| G1 | cli `tests/cache.rs` `only_entry` | dead code | used only by `cfg(unix)` tests, itself not `cfg(unix)`: dead code warning on Windows, `clippy -D warnings` fails there | fixed: `#[cfg(unix)]` |
| H1 | tool `compare.rs` `one_way` | unclear structure | error `e` computed before the finite checks | kept: value unused on the error path; tool code |
| H2 | tool `main.rs` test `fake_case` | other | temp folders stay | kept: same as `compare.rs` tests (pid in name) |

No bugs found. No findings: 206, 207 (`step.rs`, `step_cmd.rs`), 186 (`table.rs`, `spill.rs`), 189 (`cache.rs`).

## Benchmarks

`lohuwika run --timing --thin 1e-3`, `output_s`, release, 7 runs each alternating, CSV
byte-identical base vs branch:

| Netlist | Rows (kept) | Base median | Branch median |
|---|---|---|---|
| sine 50 kHz, RC, 100 ms | 2000019 (320006) | 0.1187 s | 0.0909 s |
| sine 1 kHz, RC, 100 ms | 2000010 (5403) | 2.672 s | 1.960 s |

## Decisions and assumptions

- 2026-12-21: 4 browser tests `lohuwika-layout --test field` (c1, c4, c5, c6) fail here
  with `no headless browser`; Dennis decided tickets may merge without them, as 135. CI has
  Chrome.

## Tests

| Command | Result (summary line) |
|---|---|
| base `574b577`: `cargo test --workspace --release --locked --no-fail-fast` | 1736 passed, 4 failed (`field.rs` c1, c4, c5, c6, `no headless browser`), 14 ignored |

## Test changes

None.

## Open problems
