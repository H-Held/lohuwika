# 303 - Progress

Updated: 2026-12-23 09:45 UTC

## State

Code, tests and docs are done, all checks of `eval.md` pass. Not committed.

| Check | Result |
|---|---|
| C1 | passed: line in the netlist, 61 points, corner at 1 kHz |
| C2 | passed: `.four`, `.tf`, `.meas ac ... mag(...)` |

## Next step

Coordinator: review, full test run, merge.

## Decisions and assumptions

- 2026-12-23: `.ac list` stays a comment with the warning: `run` does not have it.
- 2026-12-23: `.meas ac` stays only when the sheet has an `.ac` line: without one the line would stop a `.tran` run that worked before.
- 2026-12-23: `mag(...)`, `db(...)`, `ph(...)` are not translated, the line is a comment as before: `run` does not read them; an existing test wants the comment for `mag`.
- 2026-12-23: a sheet with `.ac` and `.tran` keeps both: the import then warns that `run` does not take the netlist; before, `.ac` was a comment and the `.tran` ran.

## Rejected approaches

- Keep every `.meas ac`: one unknown function stops the whole run.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-spice`, fast tests | 291 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --test import_asc --test test_pairs`, fast tests | 28 passed; 0 failed |
| `--test import_asc t303` with the old files of `src/asc` | 0 passed; 2 failed: `.ac` is a comment |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None, only new tests.

## Open problems

- A sheet with an active `.ac` and `.tran` does not run without an edit now (warning at the import).
- `db(V(out))` could become `mag_db(V(out))`: a feature, not done.
- No schematic saved by LTspice was tried, only sheets drawn for the tests.
- Not run here: the full run, `speed_medium`, `speed_slow`, `cargo deny check`, Windows.
