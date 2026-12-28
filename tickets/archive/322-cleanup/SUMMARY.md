# 322 - Summary

- Result: cleanup after 281, 013, 173, 239, 066 and the bug fixes 300 to 303, 305 to 307 and 017. 8 bugs found and shown by runs (B1 to
  B8), none fixed here. Refactoring in test helpers of `lohuwika-cli` only; the program is byte-identical.
  Report: [2026-12-23-322-cleanup.md](../../../docs/reviews/2026-12-23-322-cleanup.md).
- Merged into: dev
- Version impact: N
- Last complete progress: `tickets/322-cleanup/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Findings

| # | File | Kind | Result |
|---|---|---|---|
| B1 | cli `src/lib.rs`: `--reuse` without `.tran` has no effect | bug | new ticket 323 |
| B2 | cli `src/robust_cmd.rs`: `.step` ignored | bug | new ticket 324 |
| B3 | core `transient.rs`, `basis.rs`: leakage behind a small `rs` | bug | new ticket 325 |
| B4 | spice `src/asc/directive.rs`: `.noise` "not supported" | bug | new ticket 326 |
| B5 | cli `fit_cmd/parameters/mod.rs`: `--write-params` checked late | bug, small | new ticket 323 |
| B6 | core `loop_gain.rs`: sign of the phase margin with few points | bug, small | new ticket 327 |
| B7 | core `transient.rs`: `--fixed-step` without an inductor | bug, known from 281 | new ticket 325 |
| B8 | cli `noise_cmd.rs`, core `noise.rs`: `inoise` from a rounding gain | bug, small | new ticket 327 |
| R1 | cli `tests/`: `run`, `refused`, `Table` of the `.ac`, `.noise` and `.loop` tests | duplication | fixed: `support/small_signal.rs` |
| R2 | cli `tests/`: signals of `X1` and `integral` in 4 files | duplication | fixed: `support/part_file.rs` |
| K1 to K3 | cli `fit_cmd/parameters/`, `noise_cmd.rs`; core `ac.rs` | duplication | skipped: 218, 316, 067 |
| K4 | cli `tests/` `sources.rs`, `motors.rs` | duplication | kept: they do not use `part_file.rs` |

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | refactoring only in test files | the source files with findings get bug tickets or belong to running tickets |
| 2026-12-23 | `.ac` tests now also check the number of values per row | the shared `Table::parse` has the check of the noise tests |
| 2026-12-23 | no entry in `CHANGELOG.md` | users see no difference, as in 304 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli`, 12 test files, fast tests | 234 passed; 0 failed |
| `speed_medium` of `generator`, `servo`, `wind`, `motor_stepper` | 6 passed; 0 failed; the 1 `speed_slow` test of `generator` not run |
| program built before and after | same SHA-256 |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run | 3526 passed 0 failed 20 ignored (batch of 322 299 031 316) |

## Test changes

None. No test, expected value or tolerance changed.

## Not verified, open points

- 301 and 305, the I2C slave, layout `loops.rs` and `copper.rs`, and the test files of 233, 237, 279, 287 and 288 were read, not tried.
- The equations of the stepper, induction, servo and wind parts were not checked again.
- The cause of B3 is assumed from the text of 281, not proven.
- Skipped files for the next cleanup are listed in the report.
