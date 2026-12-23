# 322 - Progress

Updated: 2026-12-23 12:05 UTC

## State

Review and refactoring done. Base: `6458ff57`. Not committed.

## Findings

Details, netlists and outputs: `docs/reviews/2026-12-23-322-cleanup.md`.

| # | File | Kind | Result |
|---|---|---|---|
| B1 | cli `src/lib.rs`: `--reuse` without `.tran` has no effect | bug | new ticket 323 |
| B2 | cli `src/robust_cmd.rs`: `.step` ignored | bug | new ticket 324 |
| B3 | core `sim/circuit/transient.rs`, `basis.rs`: leakage behind a small `rs` | bug | new ticket 325 |
| B4 | spice `src/asc/directive.rs`: `.noise` "not supported" | bug | new ticket 326 |
| B5 | cli `src/fit_cmd/parameters/mod.rs`: `--write-params` checked after the fit | bug, small | new ticket 323 |
| B6 | core `sim/circuit/loop_gain.rs`: sign of the phase margin with few points | bug, small | new ticket 327 |
| B7 | core `sim/circuit/transient.rs`: `--fixed-step` without an inductor | bug, known | new ticket 325 |
| B8 | cli `src/noise_cmd.rs`, core `noise.rs`: `inoise` from a rounding gain | bug, small | new ticket 327 |
| R1 | cli `tests/` `ac_analysis.rs`, `noise_analysis.rs`, `loop_gain.rs`, new `support/small_signal.rs` | duplication | fixed |
| R2 | cli `tests/` `generator.rs`, `servo.rs`, `wind.rs`, `motor_stepper.rs`, `support/part_file.rs` | duplication | fixed |
| K1 | cli `src/fit_cmd/parameters/`: text of E0297 twice | duplication | skipped, 218 |
| K2 | cli `src/noise_cmd.rs`: result of a good run | duplication | skipped, 218, 316 |
| K3 | core `sim/circuit/ac.rs`: two `impl System` | duplication | skipped, 067 |
| K4 | cli `tests/` `sources.rs`, `motors.rs`: small helpers | duplication | kept, they do not use `part_file.rs` |

## Next step

Coordinator: full test run, bug tickets, commit.

## Decisions and assumptions

- 2026-12-23: refactoring only in test files. The source files with findings get bug tickets or belong to running tickets.
- 2026-12-23: `Table::parse` in `small_signal.rs` checks the number of values per row, as the noise tests did. The `.ac` tests
  have this check now too.
- 2026-12-23: no entry in `CHANGELOG.md`: users see no difference, as in 304.

## Rejected approaches

- Finding "`lohuwika report` ignores `.step`": wrong. It only reads result files, and `run --report` refuses `.step`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli` with the 12 test files that use the two helper files, fast tests | 234 passed; 0 failed |
| the same, `speed_medium` of `generator`, `servo`, `wind`, `motor_stepper` | 6 passed; 0 failed; the 1 `speed_slow` test of `generator` not run |
| program built before and after | same SHA-256 |
| clippy, whole workspace; `cargo fmt --all --check` | clean |

## Test changes

None.

## Open problems

- Numbers of the bug tickets are missing here and in the report.
