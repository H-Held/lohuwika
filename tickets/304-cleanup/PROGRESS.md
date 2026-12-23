# 304 - Progress

Updated: 2026-12-23 09:30 UTC

## State

Review, refactoring and affected tests are done. Base commit: `90edca04`. Report with the input for every bug:
[2026-12-23-304-cleanup.md](../../docs/reviews/2026-12-23-304-cleanup.md).

## Findings

| # | Ticket | File | Kind | Finding | Result |
|---|---|---|---|---|---|
| B1 | 021, 033, 101 | layout `src/lib.rs` (`baseline_path`) | bug, overwritten file | the name of a `[[group]]` goes unchecked into the file name: `--save-baseline` overwrites a `.json` file outside of `.lohuwika-layout` | new ticket (coordinator) |
| B2 | 110, 109 | layout `src/stray.rs` (`gap_field`), `library/parts/generic_inductor_coupled.toml` | bug, wrong result | without `l_vs_current` the field of the air gap is left out without a message. The coupled inductor of the library has no such table: about 100 times too little | new ticket (coordinator) |
| B3 | - | spice `src/parts/expand.rs` (`element`), libformat `src/part/model.rs` (`check_element`) | bug, wrong result | `when_disabled = "short"` of a nested part with `nodes` as a table leaves the part open, no message. With 3 pins E0042 is missing | new ticket (coordinator) |
| B4 | - | libformat `src/part/model.rs` (`check_element`), `partset.rs` | bug, wrong result | `params` of a nested part: a list or a table counts as 0, `true` as 1, a wrong unit is ignored. libcheck finds nothing | new ticket (coordinator) |
| B5 | 110, 033 | layout `src/loops.rs` (`Simulation`), `stray.rs` | bug, wrong result | `--sim` with a file without a slope (no row, one row, `nan`) gives 0 µV and a score of 0, no message | new ticket (coordinator) |
| B6 | 021 | layout `src/lib.rs` (`baseline_path`) | bug, overwritten file | two boards in one folder share one baseline: the second replaces the first, `--compare` compares two boards without a message | new ticket (coordinator) |
| B7 | - | libformat `src/part/resolve.rs`, spice `src/parts/expand.rs` | bug, missing error | `I(X1)` of a nested part passes libcheck, the run stops with E0209 | new ticket (coordinator) |
| B8 | - | libformat `src/part/power.rs` (`check_power_nodes`) | bug, small | `[power] nodes = ["p", "p"]` passes; the power current flows in a circle and not from the supply | new ticket (coordinator) |
| B9 | - | libformat `src/part/model.rs` (`check_test_primitive_params`) | bug, small | `[[tests.elements]]` with `params = { c = true }` passes; the model gives E0006 for it | new ticket (coordinator) |
| B10 | - | libformat `src/part/features.rs` (`dfs`) | bug, small | a second, wrong E-message for a feature that only leads to a cycle | new ticket (coordinator) |
| B11 | 233 | `library/parts/actuators/generic_servo_hobby.toml` | bug, small | `angle_start` above `angle_range` has no error; other wrong pairs give E1472 | new ticket (coordinator) |
| R1 | 101, 110, 033, 021 | layout `src/config.rs` | duplication | check for unknown keys 10 times, "number > 0" 6 times, optional string 4 times | fixed: `only_keys`, `above_zero`, `positive`, `opt_str` |
| R2 | 101, 110, 033, 021 | layout `src/json.rs`, `config.rs`, `dc/ipc.rs`, `decoupling.rs`, `hot_loop.rs`, `info.rs`, `kelvin.rs`, `loops.rs`, `reference.rs`, `stray.rs` | duplication | the object of a finding (`kind`, `item`, `message`) is written 11 times | fixed: `J::finding` |
| R3 | 101, 110 | layout `src/reference.rs`, `stray.rs`, `config.rs` | duplication | two functions read a part file, they differ in the code only | fixed: `Config::part_file` |
| R4 | 101, 110, 033 | layout `tests/` `common/mod.rs`, `decoupling.rs`, `kelvin.rs`, `kelvin_dc.rs`, `loops.rs`, `reference_layout.rs`, `stray.rs` | duplication | helper `number` 6 times, `changed` 3 times | fixed: in `common/mod.rs`; no test changed |
| K1 | - | libformat `src/part/partset.rs`, `features.rs` | duplication | two similar depth-first searches | kept: different graphs and messages; B10 changes one |
| K2 | - | libformat `src/comm.rs` | other | the table accepts `limit` above `hard_limit` and an empty `protocol` | kept: only the built-in table is read, and its values are right |
| K3 | 278, 289, 298 | core `src/sim/`, spice `src/parts/expand.rs` | duplication | E9 and E11 of 278 | skipped: files of running tickets |
| - | 279, 288 | - | - | no further finding | - |

## Next step

Coordinator: tickets for B1 to B11; full test run; merge.

## Decisions and assumptions

- 2026-12-23: refactoring only in `lohuwika-layout`. In `lohuwika-libformat` the files with findings get bug tickets first.
- 2026-12-23: `J::finding` and `Config::part_file` are `pub(crate)`: the public API stays.
- 2026-12-23: the helpers of the layout tests move to `common/mod.rs` with the same body. No test and no check changed, so this
  is no test change.
- 2026-12-23: no entry in `CHANGELOG.md`: users see no difference, as in 278, 289 and 298.

## Rejected approaches

- One search for `partset.rs` and `features.rs`: different graphs and messages, nothing gets shorter.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout`, fast tests | all passed except 4 of `tests/field.rs` (no browser here) |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs --test docs_commands --test coupled_inductor --test comm --test servo --test wind --test power_monitor_spi`, fast tests | 96 passed; 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| 1073 configs, program before and after | same output, messages and exit codes |

Not run here: the full run, `speed_medium` and `speed_slow`, `cargo deny check`.

## Test changes

None.

## Open problems

- The bugs B1 to B11 are not fixed.
