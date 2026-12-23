# 302 - Progress

Updated: 2026-12-23 09:45 UTC

## State

Code, tests and docs are done, all checks of `eval.md` pass. Not committed.

| Check | Result |
|---|---|
| C1 | passed: 2 |
| C2 | passed: `v1: invalid number 'x'` |

## Next step

Coordinator: review, full test run, merge.

## Decisions and assumptions

- 2026-12-23: the value is kept once at the end of the source line, in `waveform`: `ac.rs` stays as it is, 239 and 066 change it.
- 2026-12-23: `ac 1 ac 0` is E1160: the last value is 0, nothing drives the circuit.

## Rejected approaches

- An error for two values: `dc 1 dc 2` is no error either (R1).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-spice`, fast tests | 290 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --test ac_analysis --test test_pairs --test sources --test dc_sweep --test op`, fast tests | 93 passed; 0 failed |
| `--test ac_analysis t302` with the old `sources.rs` | 0 passed; 2 failed: C1 gives 3 for 2 |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None, only new tests.

## Open problems

- Not run here: the full run, `speed_medium`, `speed_slow`, `cargo deny check`, Windows.
