# 310 - Summary

- Result: `angle_start` above `angle_range` of `generic_servo_hobby` stops the run with E1472, limit `angle_start_inside_angle_range`.
  Equal values are allowed. Docs: [servo.md](../../../docs/parts/servo.md).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/310-servo-angle-start-range/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | a `[[limits]]` entry with constant bounds | the other two pairs of the part work the same way |
| 2026-12-23 | the part is version 0.1.1 | it refuses values that it took before |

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
| full local run | 3396 passed 0 failed 17 ignored (batch of 308 309 310 311 312) |

## Test changes

TC-310-1: `speed_medium::ctl233_c03_every_limit_of_every_parameter_and_drive` in `crates/lohuwika-cli/tests/servo.rs`
gives `angle_start` at its limit 3600 the partner `angle_range=3600`. R1 forbids 3600 with the default range 180. The list
`extra` of the test already had such partners. No expected value changes. `--test servo`: 24 passed; 0 failed.

## Not verified, open points

