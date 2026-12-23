# 313 - Progress

Updated: 2026-12-23 10:40 UTC

## State

Review, one small refactoring and affected tests are done. Base commit: `e96c7186`. Report with the input for every bug:
[2026-12-23-313-cleanup.md](../../docs/reviews/2026-12-23-313-cleanup.md).

## Findings

| # | Severity | Ticket | File | Kind | Finding | Result |
|---|---|---|---|---|---|---|
| B1 | high | 010, 293 | libformat `src/library/mod.rs` (`merge`) | bug, wrong result | two libraries have the same part text but other CSV data: the part counts as identical, the data of the first library is used. `lohuwika run` gives no message; the order of `--library` changes the result | LoHuWiKa#315 (coordinator) |
| B2 | high | 109, 287 | spice `src/parts/expand.rs`, `build.rs` | bug, wrong result | `l_vs_current` and the bead tables of `[inductor]` have no effect in a netlist, no message. SPEC and `docs/parts/inductors.md` say the engine uses them | LoHuWiKa#316 (coordinator) |
| B3 | medium | 141, 291 | cli `src/test_cmd.rs` | bug, false PASS | `lohuwika test` ignores `.step` without a message and tests only the value of `.param` | LoHuWiKa#317 (coordinator) |
| B4 | medium | 177, 294 | spice `src/parts/limits.rs` (`beyond`) | bug, missing error | a `[[limits]]` value that is NaN never violates the limit; `run` exit 0, `test` says PASS | LoHuWiKa#318 (coordinator) |
| B5 | medium | 010, 292 | libformat `src/part/bench.rs` | bug, false PASS | units in `[[tests.expect]]` are not checked: `V(p, n)` = `"5 A"` passes | LoHuWiKa#319 (coordinator) |
| B6 | medium | 293 | libcheck `src/merge.rs` | bug, overwritten file | `merge -o` into the folder of a source library with `--force` replaces its `library.toml` | LoHuWiKa#315 (coordinator) |
| B7 | medium | 010 | libformat `src/part/bench.rs`, spice `src/parts/bench.rs` | bug, false PASS | `expect = []` is accepted, `library-test` says PASS and has checked nothing | LoHuWiKa#319 (coordinator) |
| B8 | low | 293, 298 | libcheck `src/merge.rs`, libformat `src/util.rs` (`read_text`) | bug, changed data | `merge` changes a data file that is not UTF-8, and `check` accepts it. With `-o` around the source the source itself is changed | LoHuWiKa#315 (coordinator) |
| B9 | low | 103 | cli `src/mech_cmd.rs` | bug, overwritten file | the images of `mech modal --png-dir` can replace the file of `--config` or `--json` | LoHuWiKa#320 (coordinator) |
| B10 | low | 010 | libformat `src/part/bench.rs` | bug, missing error | libcheck accepts tests that can never pass | LoHuWiKa#319 (coordinator) |
| R1 | - | 293 | libcheck `src/check.rs` | dead code | `relative_display` has one caller, always with an empty base: all but its first line has no effect | fixed: removed |
| K1 | - | 293 | libcheck `src/check.rs`, libformat `src/paths.rs` | duplication | `path_join_display` and `join_display` are similar | kept: only one normalises, so messages would change |
| K2 | - | 238, 297 | `library/parts/generic_power_monitor_20bit_i2c.toml`, `_spi.toml` | other | the I²C part limits the pin current in one direction, the SPI part in both | kept: only reading, no wrong result found |
| K3 | - | 232 | `library/parts/loads/generic_motor_stepper.toml` | other | `steps_per_rev = 202` is accepted, the text says "multiple of 4" | kept: steps and torque stay consistent |
| - | - | 296, 231, 295, 291 | - | - | no further finding | - |

## Next step

Coordinator: tickets for B1 to B10; full test run; merge.

## Decisions and assumptions

- 2026-12-23: only one refactoring. The other files of the findings belong to running tickets or get bug tickets first.
- 2026-12-23: no entry in `CHANGELOG.md` and `docs/TEST_PAIRS.md`: users see no difference, no test is new.
- 2026-12-23: B2 is a bug and no missing feature: SPEC and `docs/parts/inductors.md` say that the engine uses the tables.
  The summary of 109 left the way from library parts to the engine to 010.

## Rejected approaches

- One function for `path_join_display` and `join_display`: only one normalises, so messages would change.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libcheck`, before and after the change | 222 passed; 0 failed; 2 ignored, both times |
| `cargo test --release -p lohuwika-cli --test power_monitor_i2c --test power_monitor_spi --test test_cmd --test motor_induction --test motor_stepper --test library_parts`, fast tests, before the change | 130 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test docs_commands --test test_pairs`, after the change | 10 passed; 0 failed |
| `lohuwika-libcheck check` before and after, 14 folders, text and JSON | same output and exit code in all 28 runs |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

Not run here: the full run, `speed_medium` and `speed_slow`, `cargo deny check`.

## Test changes

None.

## Open problems

- Bugs B1 to B10 have no ticket number yet.
