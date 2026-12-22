# 214 - Progress

Updated: 2026-12-22

## State

All 4 cases analytic, all match. Data, README, test done. CI on the branch is the full run.

## Next step

CI green, then merge.

## Decisions and assumptions

- 2026-12-22: no ngspice: 3 cases are voltage dividers, `models_gate_driver_gate` is one RC.
- 2026-12-22: tolerance of backward Euler as a strict bound for any step sequence, no free factor (README.md).
- 2026-12-22: golden files and a new engine run are both checked.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-core --release --locked --test golden_crosscheck` | `7 passed; 0 failed; 0 ignored`, 0.06 s |

## Test changes

None. New test only.

## Open problems

None.
