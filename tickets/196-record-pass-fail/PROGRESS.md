# 196 - Progress

Updated: 2026-12-21 14:28 UTC

## State

Code done: `measure::Stream` (spice), `Circuit::run_stream` + `RowSink` (core, `table::drive`
shared with `run_table`), `--record all|none` (`record_cmd.rs`, `step_cmd.rs`), docs in
`docs/api/measurements.md`, tests `tests/record_none.rs` and unit tests in `measure/stream.rs`.

## Next step

Full test run (running), suite50 same, merge. Benchmark done: see SUMMARY draft.

## Decisions and assumptions

- 2026-12-21: batch `evaluate` stays untouched; stream evaluator is a second implementation
  with the same float operations in the same order. Equality proven by tests (bits).
  Why: numerics rule (no change of evaluation order in existing results).

- 2026-12-21: `duty` refused (E1073). Needs samples between first and last rise; last rise
  known only at the end. Bit-exact stream form needs speculative sums per rise; refused instead.
- 2026-12-21: with `--record none` also refused (usage error): `--save`, `--format`, `--digits`,
  `--thin`, `--op-out`, `--cosim`, `--events`, `--power`, `--reuse`. Cache off with notice.
- 2026-12-21: `.step` with duty: every step fails with E1073 (per-step errors as other import
  errors of a step).
- 2026-12-21: time class: `c2_peak_rss...` 3.9 s median of 3 -> `speed_medium`; others < 1 s.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-spice --lib measure` | 11 passed |
| `cargo test --release -p lohuwika-cli --test record_none` | 12 passed |
| affected: spice, core, cli measure/step/tolerance/fast_mode/timing/report/cache/... | 57 result lines ok, 0 failed |
| clippy `--workspace --all-targets -D warnings` | clean |

## Test changes

None.

## Open problems
