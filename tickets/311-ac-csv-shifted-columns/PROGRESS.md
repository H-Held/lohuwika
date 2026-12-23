# 311 - Progress

Updated: 2026-12-23 10:40 UTC

## State

Code, tests and docs are done; C1 and C2 of `eval.md` pass. The merges are committed, the fix is not.

| Checked | Result |
|---|---|
| `.ac` table, `db` and `ri`, on standard output and with `-o` | fault, fixed |
| `.ac` with `--save` of such a net | fault (no value), fixed |
| `.ac` with `--save` of a signal behind it, `.meas ac` | right before and after |
| `.loop` | no fault: always the one signal `loop` |
| `.noise`, `--noise-detail` | no fault: columns per element, names and values from the same list |
| HTML and JSON report of `.ac` | no fault: only the measurements, which are right; no curves |
| HTML report of `.tran` | no fault: the curve of `x1.t_rise` is 0 |
| `.tran` (standard output, `-o`, `--save`, `--format bin` and `convert`, `--thin`, `--max-ram`, gear), `.dc`, `.op`, `.step` with `--record all` and `on-fail` | no fault, run with the program of 301 |
| `.step` with `--record pre-post` | **other fault, see below** |

## Next step

Coordinator: review, commit, full test run, merge. 239, 066 and 301 must be in `dev` first or come with this branch.

## Decisions and assumptions

- 2026-12-23: the first column is the frequency, every later one gives a value; solver column 0 gives 0: `shown_columns` marks a net at ground with column 0, the time; the old filter dropped it.
- 2026-12-23: no change in `.loop` and `.noise`: they have own tables without nets of parts; a new test counts names and values there.
- 2026-12-23: 239 and 066 come from the merge commit `14a3623e` of the 067 branch, then 301: same resolved conflicts as there.
- 2026-12-23: merge conflicts: `circuit/mod.rs`: both `pub use` lines (`I2cPins` of dev, `noise` of 066). `CHANGELOG.md`, `TEST_PAIRS.md`: both sides.

## Rejected approaches

- Leave the net out of the head line too: R1 wants 0, and the transient has the column.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --lib` and 14 test files (`ac_analysis`, `loop_gain`, `noise_analysis`, `html_report`, `report`, `record_none`, `record_checks`, `outputs`, `test_pairs`, `docs_commands`, `motors`, `sources`, `library_parts`, `robust`), fast tests | 365 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-core -p lohuwika-spice`, fast tests | 841 passed; 0 failed |
| `--test ac_analysis t311` with the old `ac_cmd.rs` | C1 fails (53 values for 55 names) and C2 fails (row `1` without a value). The third new test failed in that run because of a wrong count in the test itself (5 for 6 columns); it is corrected and guards `.loop` and `.noise`, which had no fault |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None, only new tests.

## Open problems

- **Other bug, not fixed, needs a ticket:** `--record pre-post=<x>,<y>` with `.step` writes the time instead of 0 for such a net (`v(x1.t_rise)` of the motor is 0.002 at 2 ms; `--record all` and `on-fail` give 0). Cause: `row[k]` with `k` = 0 in `Around::row`, `crates/lohuwika-cli/src/record_cmd.rs`. Exit code and messages show nothing.
- Not run here: the full run, `speed_medium`, `speed_slow`, `cargo deny check`, Windows. The new tests compare no paths.
