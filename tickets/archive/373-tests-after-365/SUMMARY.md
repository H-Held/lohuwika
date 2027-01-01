# 373 - Summary

- Result: the code without a test that cleanup 365 found has tests now, and three weak tests check what they say. No change of the programs.
- Merged into: dev. Version impact: Z (as the test changes of 384; the ticket said "none").
- Last complete progress: commit `62a3eec3`.

## What is tested now

| Req | Finding | Test |
|---|---|---|
| R1 | 113-8 | `t373_only_values_above_0_count`, `t373_a_loop_gives_the_value_of_an_inductor` (loop as value, E1424 keeps the value of the netlist) |
| R1 | 113-9 | `c4_c7_a_longer_trace_has_a_larger_drop`: the values of all 100 runs of both states, by run number (TC-373-1) |
| R1 | 113-11 | `ctrl_c_ends_the_program`: the last `mc_stats` line counts (TC-373-2) |
| R2 | 178-9, 178-10 | `t373_a_break_in_the_copper_is_no_path`, `t373_a_plated_pad_joins_two_layers` |
| R2 | 178-11 | `config_errors`: whole texts with file and line (TC-373-3) |
| R3 | 037-10 | `t373_a_held_pad_keeps_its_temperature`, `t373_the_range_sets_the_colours_of_the_images` |
| R4 | 083-9, 083-8 | `t373_every_reason_of_a_source_without_a_period`, `t373_notice_of_an_unchecked_steady_state` |
| R5 | 038-3 | `t373_a_part_that_misses_its_curve_can_be_fitted` |

## Tests

| Command | Result |
|---|---|
| C2: 17 planted faults in the covered code in two rounds | every new or changed test failed with a fault in the code it covers, all pass without; one fault was not found, see Open |
| all tests of the workspace, release build, at `62a3eec3` (Linux, local) | 4624 passed, 6 failed (see below), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52963322286 at `62a3eec3` | Linux, Windows, cargo deny: success |

Failed in the full run: the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI), and `c19_check_of_the_clean_example_writes_nothing`
and `c20_check_reports_every_problem_with_its_place` of `project_sidecar`: they allow 1 s and took 1.23 s and 1.25 s, while another build ran on the machine.
The whole program again on the quiet machine: 45 passed in 3 s. This ticket does not change that code.

## Test changes

TC-373-1, TC-373-2, TC-373-3: stricter, see `docs/TEST_CHANGES.md`. No golden data changed.

## Open

- No test: `hole_places` in `crates/lohuwika-layout/src/coil/mod.rs` leaves out unplated holes, so that groups and pads stay in step when a mounting hole comes before a plated pad. Without this filter all tests pass. That an unplated hole does not join two layers is tested.
- No bug found. A plated pad between two layers has the inductance of a via but no wall resistance (1.6 % of the example); `docs/layout.md` says so.
