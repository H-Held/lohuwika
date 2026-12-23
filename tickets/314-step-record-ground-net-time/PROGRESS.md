# 314 - Progress

Updated: 2026-12-23 11:10 UTC

## State

Code, tests and docs are done; C1 and C2 of `eval.md` pass. Nothing is committed.

| Checked | Result |
|---|---|
| `Around::row`, `cli/record_cmd.rs` (`pre-post` of `.step`, `--mc`, `--wc`, CSV and binary) | **fault, fixed** |
| `Table::push_row`, `core/sim/circuit/table.rs` (`Table::keeping`, `run_table_keeping`, `run_table_watched`; `--record all`, `on-fail`, `--window`) | **same fault in the code, fixed**; not visible in the CLI today |
| `cli/ac_cmd.rs`, `Table::row` | the old fault of 311 is still in this branch, not touched |
| `cli/cache.rs` (cache hit, `--reuse`) | no fault: a kept column list only without library parts; the stored order needs every solver column once. Cache hit run: 0 |
| `cli/table_file.rs` (`chosen`), `csv.rs`, `many_file.rs` | no fault: they index the shown table, which has its own 0 column |
| `cli/step_cmd.rs`, `lib.rs`, `dc_cmd.rs`, `op_cmd.rs` | no fault: `Simulation::shown` and samples, whose `volts[0]` is ground |
| `.meas`, `.check`, `Stream`, `Watch`, spectra, `Simulation::signal`; HTML report | no fault: `row_value` gives 0 for node 0. Run: `max`, `integ`, `find` and the curve |
| Limits of parts (`parts/limits.rs`), `--ratings` (`ratings.rs`), power (`parts/power.rs`) | no fault: a column of 0 V, `node()`, samples |
| `.ac` measurements (`import/ac.rs`) | no fault: node 0 is 0 |
| `--steady` (`core/pattern.rs`) | no fault: nets by name; a net at ground is E0320, run |
| `--live`, `--progress` | no fault: measurement values and counters, no net. `--live` run. There is no option `--stream` and no `.probe`; `--save` and `--steady` were checked |
| `fit`, `emi`, `fft_cmd.rs`, PDF report | no fault: they read files by column name or use samples |
| `test_cmd.rs`, `parts/bench.rs` (library tests), `lohuwika-cosim` | no fault: samples with ground at 0 |
| Solver side of the core (`v_at`, monitors, pin currents, compiled engine) | no fault: node 0 is handled before `x[k - 1]` |
| `lohuwika-libcheck`, `-libformat`, `-layout`, `-route`, `-trace`, `-math` | no solver rows |

## Next step

Coordinator: review, commit, full test run, merge.

## Decisions and assumptions

- 2026-12-23: a later column 0 gives 0 V, the first column stays the time: `shown_columns` marks a net at ground with 0, and 0 is also the time of a solver row.
- 2026-12-23: `Table::push_row` of the core is changed too: it had the same line. With the CLI of today no wrong output comes from it: a run with library parts does not stream, because every part has an entry in `Simulation::power`. A core user of `Table::keeping` got the time.
- 2026-12-23: `step_cmd.rs` is not changed: ticket 305 works there, and it has no such place.

## Rejected approaches

- Another number than 0 for ground in `shown_columns`: every user of the list would have to change.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --lib` and 17 test files (`record_on_fail`, `record_none`, `record_checks`, `compact_results`, `cache`, `max_ram`, `html_report`, `motors`, `sources`, `library_parts`, `robust`, `stream_output`, `outputs`, `test_pairs`, `docs_commands`, `shooting`, `steady`), fast tests | 398 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-core`, fast tests | 544 passed; 0 failed |
| new tests with the old code | `t314_a_net_at_ground_is_0_in_every_mode` fails (0.0004, the time, in the row of 0.4 ms), `t314_a_later_column_0_is_ground` fails (0.5 instead of 0); the two negative tests pass |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None, only new tests.

## Open problems

- Not changed, seen on the way: `--record checks` with a `.meas` on such a net writes no column for it (`Measure::columns` leaves out
  ground). The value of the measurement is right.
- Not changed, second finding: `record_cmd::streams` asks `simulation.power.is_empty()`, but every library part has an entry there, also
  without `[power]`. So each run with a library part holds all rows in RAM; `table-file.md` says that only of parts with `[power]`.
- Not run here: the full run, `speed_medium`, `speed_slow`, `cargo deny check`, Windows. The new tests compare no paths.
