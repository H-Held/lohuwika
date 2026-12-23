# 303 - Summary

- Result: `lohuwika import asc` keeps `.ac dec|oct|lin`, and `.meas ac` as far as `lohuwika run` reads it.
  Docs: [import-asc.md](../../../docs/api/import-asc.md#directives).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/303-import-asc-ac-directive/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `.ac list` stays a comment with the warning | `run` does not have it |
| 2026-12-23 | `.meas ac` stays only when the sheet has an `.ac` line | without one the line would stop a `.tran` run that worked before |
| 2026-12-23 | `mag(...)`, `db(...)`, `ph(...)` are not translated, the line is a comment as before | `run` does not read them; an existing test wants the comment for `mag` |
| 2026-12-23 | a sheet with `.ac` and `.tran` keeps both | the import then warns that `run` does not take the netlist; before, `.ac` was a comment and the `.tran` ran |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-spice`, fast tests | 291 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --test import_asc --test test_pairs`, fast tests | 28 passed; 0 failed |
| `--test import_asc t303` with the old files of `src/asc` | 0 passed; 2 failed: `.ac` is a comment |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run | 3368 passed 0 failed 17 ignored (batch of 300 303 305 306 307) |

Checks: C1 passed: line in the netlist, 61 points, corner at 1 kHz; C2 passed: `.four`, `.tf`, `.meas ac ... mag(...)`.

## Test changes

None, only new tests.

## Not verified, open points

- A sheet with an active `.ac` and `.tran` does not run without an edit now (warning at the import).
- `db(V(out))` could become `mag_db(V(out))`: a feature, not done.
- No schematic saved by LTspice was tried, only sheets drawn for the tests.
- `speed_medium`, `speed_slow`, `cargo deny check` and Windows were not run by the agent of this ticket.
