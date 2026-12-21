# 196 - Summary

- Result: done. `lohuwika run --record none`: each row goes to the `.meas` lines and is
  dropped; no CSV, only table and exit code. Values same bits as a normal run (R1). Peak RSS
  flat over simulated time (R2). `duty` refused, E1073 (R3). `.step`, `--mc`, `--wc`: only
  tables and statistics (R4). `-o`: E1074, exit 2. Default `--record all` unchanged.
- Code: `lohuwika-spice` `measure::Stream` (`measure/stream.rs`); `lohuwika-core`
  `Circuit::run_stream`, trait `RowSink`, struct `Streamed`; `table::drive` now shared by
  `run_table` and `run_stream`; CLI `record_cmd.rs`, hooks in `lib.rs` and `step_cmd.rs`;
  `measure_cmd::report_outcomes`.
- Docs: `docs/api/measurements.md` ("Pass/fail mode", E1073, E1074), `--help`.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: commit `3269171`.

## Decisions

- Dennis, 2026-12-21: merge without the 4 `field.rs` browser tests, as 135. No headless
  browser on this machine; CI has Chrome.
- 2026-12-21: batch `evaluate` untouched; `Stream` is a second implementation with the same
  float operations in the same order (window ends as `at_time`, `f64::max`/`min` folds,
  trapezoid and square sums, crossings via the shared `cross_time`). Why: numerics rule; no
  change to normal results. Equality proven by tests on bits, not assumed.
- 2026-12-21: `duty` refused (E1073), the only function. Needs samples between the first and
  the last rise; the last rise is known only at the end. Bit-exact stream form needs a
  speculative sum per rise plus exact `at_time` at rounded crossing times; not worth the
  risk now. `find at=` late and `trig/targ` over long spans stream.
- 2026-12-21: core API `RowSink` with `restart()`: fast-level retries and the fallback to
  the general solver restart the run; the evaluator forgets its rows then. `run_table`
  uses the same `drive`, so solver choice and rows are identical.
- 2026-12-21: with `--record none` usage errors (exit 2): `--save`, `--format`, `--digits`,
  `--thin`, `--op-out`, `--cosim`, `--events`, `--power`, `--reuse`
  (`<option> cannot be used with --record none`). Cache off with `cache: off for --record
  none` (as co-simulation). `--report`, `--timing`, `--fast`, `--jobs` work.
- 2026-12-21: `--record` takes `all|none` now; `checks` comes with 195 (now usage error).
- 2026-12-21: `.step` with `duty`: each step fails with E1073 (as other import errors of a
  step), exit 1.
- 2026-12-21: no `.meas`: silent run, exit 0 (or 1 on a failed simulation). `.op` only:
  nothing written.
- 2026-12-21: library parts with power states: notice, no time/energy per state in report
  files (needs rows).

## Rejected approaches

- `evaluate` on top of `Stream` (one implementation): would risk other bits in normal runs.
  Kept separate.
- `run_rows` for the stream: on the compiled solver it builds the whole table first.

## Benchmark

Release, same machine, interleaved, 7 runs each, load 5.3 to 5.5 (2 other agents building).
`RC netlist .tran 1u 2` (2.05 M rows, 2 `.meas`), `--timing`:

| Binary | Median total_s | Median peak RSS |
|---|---|---|
| base `dev` 3b9ed2b, `-o file` | 2.236 | 406.5 MB |
| branch, `-o file` | 2.256 | 406.5 MB |
| branch, `--record none` | 1.088 | 5.3 MB |

Default path: +0.9 % (noise at this load). C2: `.tran 0.25` vs `1`: 5.3 MB vs 5.4 MB with
`none`; 58 MB vs 201 MB without.

## Tests

Full run on the merged state (`d70663d`, dev `77fb197` merged in):

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` | 1768 passed, 4 failed, 14 ignored |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |
| `cargo test --release -p lohuwika-cli --test record_none` | 12 passed (C1 to C4, R4) |
| `cargo test --release -p lohuwika-spice --lib measure` | 11 passed |
| `suite50 same <base 3b9ed2b> <branch> netlists/*.cir` | `same: 50 of 50 equal` |

The 4 failures: `crates/lohuwika-layout/tests/field.rs` (c1, c4, c5, c6), `no headless browser:
install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`. Accepted (Dennis, see above).

Eval: C1 every `.meas` netlist of `examples/` and `tests/data` plus all functions on both
solvers, `--fast=1|3`, `--fixed-step`: same exit, same stderr, same report JSON values (bits).
C2 `.tran 0.25` vs `1`: RSS within 1.1 (min of 3 runs); control: normal run grows. C3
`duty`: exit 1, exact E1073 line. C4: exit 2, exact E1074 text, no file.

Negative checks of the tests: 4 mutations of `stream.rs` (extreme time rule, window inner
filter `>=`, `at_time` first-point rule, peak tie order) each fail a unit test.
Time class: `c2_peak_rss_...` 3.9 s, median of 3 -> `speed_medium`; others below 1 s.

## Test changes

None.

## Open points

- 197 can start (`Needs: 196`).
- Stream `duty` possible later (speculative sum per rise).
- Seen, not in scope: `.options method=gear` with a `pulse` source stops with `maximum step
  count 3000000 exceeded` on a plain RC (`V1 in 0 pulse(0 5 0.1m 20u 30u 0.4m 1m)`,
  `R1 in out 1k`, `C1 out 0 47n`, `.tran 2u 1m`), also on base `dev` 3b9ed2b. No ticket yet.
- Not verified: Windows (CI), macOS.
