# 310 - Progress

Updated: 2026-12-23 10:15 UTC

## State

R1 is done, C1 and C2 pass. One existing medium test is red until the test change below is made. The branch does not contain `ticket/304-cleanup`.

## Next step

Review, full test run and merge by the coordinator.

## Decisions and assumptions

- 2026-12-23: a `[[limits]]` entry with constant bounds. Reason: the other two pairs of the part work the same way.
- 2026-12-23: the part is version 0.1.1. Reason: it refuses values that it took before.

## Ideas

None.

## Rejected approaches

- `max` of the parameter `angle_start`: a bound of a parameter is a constant, not another parameter.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test servo` without medium, old part | 22 passed; 1 failed: `ctl310_c01_start_above_the_range` |
| the same with the new part | 23 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test servo`, with the medium test | **23 passed; 1 failed**: `ctl233_c03_...`, see below |
| `ctl233_c03_...` with the proposed line | 1 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test part_limits --test test_pairs` | 26 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck` without medium and slow | 215 passed; 0 failed; 2 ignored |
| `lohuwika-libcheck check --deny-warnings library/` | checked 58 files: 0 errors, 0 warnings |
| clippy, whole workspace | clean |

## Test changes

TC-310-1: `speed_medium::ctl233_c03_every_limit_of_every_parameter_and_drive` in `crates/lohuwika-cli/tests/servo.rs`
gives `angle_start` at its limit 3600 the partner `angle_range=3600`. R1 forbids 3600 with the default range 180. The list
`extra` of the test already had such partners for the pulse limits. No expected value changes.

## Open problems

None.
