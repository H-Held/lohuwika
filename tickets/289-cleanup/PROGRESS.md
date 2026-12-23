# 289 - Progress

Updated: 2026-12-23 06:35 UTC

## State

Review and refactoring done, base `d787c154`. Report:
[2026-12-23-289-cleanup.md](../../docs/reviews/2026-12-23-289-cleanup.md) (findings with commands, skipped files).

| # | Ticket | File | Kind | Finding | Result |
|---|---|---|---|---|---|
| B1 (#291) | 012 | spice `src/import/interference.rs` (`telegraph`), `src/import/sources.rs` (`pulse`, `sine`) | bug, wrong result | `lohuwika test`: with `run.stop` above the `.tran` stop, `telegraph` ends at the `.tran` stop, and the defaults of `pulse` (width, period) and `sin` (frequency) come from it | new ticket (coordinator) |
| B2 (#292) | 012 | spice `src/parts/bench.rs` (`reference`), libformat `src/part/bench.rs` (`check_expect_measurement`) | bug, small | measurement file with a time axis in a `dc` library test: seconds are compared with the sweep value, the test passes | new ticket (coordinator) |
| B3 (#293) | old | libcheck `src/merge.rs` (`cmd_merge`) | bug, data loss | `merge` writes outside of `-o` when a part or data path has `..`, and replaces files there and in the output folder without `--force` | new ticket (coordinator) |
| B4 (#294) | old, 012 | libformat `src/units.rs`, `src/csv.rs`, `src/part/checker.rs` (`value`) | bug | `nan`, `inf`, `1e999` are taken as values: `[[limits]]` with `max = nan` never reports | new ticket (coordinator) |
| B5 (#295) | old | libformat `src/part/checker.rs` (`expression`), spice `src/parts/` | bug, small | `expr = "{...}"`: `lohuwika-libcheck` accepts the braces, `lohuwika` stops with E0209 | new ticket (coordinator) |
| B6 (#296) | 012 | libformat `src/diag.rs` (`CODES`), `library/docs/errors/` | bug, small | `lohuwika-libcheck` reports E0260 to E0273, but `explain` and `codes` do not know them | new ticket (coordinator) |
| R1 | 012 | spice `src/netlist/flatten.rs` | documentation | comment of `directive` stood at `stimulus` | fixed |
| R2 | 229 | libformat `src/part/state.rs` | dead code | `bad` of `check_sm_states` is never true (E10 of 278) | fixed |
| R3 | 012 | libformat `src/part/limits.rs`, `ratings.rs`, `registers.rs` | duplication | own copies of the check of `format_version`, 012 has `needs_new_format` for it | fixed |
| R4 | 012, 165 | `docs/api/cache.md` | documentation | E1461 also comes with `.save` and with parts that have inner columns | fixed |
| K1 | 150 | libformat `src/part/behavior.rs` | duplication | the same check, but it marks the whole value | kept: other marked length |
| K2 | 260 | spice `src/parts/expand.rs` | duplication | E9 of 278 | skipped: files of running tickets |
| K3 | 229 | core `transient.rs` | duplication | E11 of 278 | skipped: files of running tickets |
| K4 | 012 | cli `src/record_cmd.rs`, `src/lib.rs` | other | a failed run prints the limit lines, but not W0260; `.step` prints both | kept: read only, output would change |
| K5 | 012 | spice `src/netlist/flatten.rs` | other | `;` inside of quotes in a `.stim` line starts a comment, then E0270 | kept: loud, output would change |
| - | 252, 283, 284, 285 | - | - | no finding | - |

## Next step

Coordinator: full test run, merge.

## Decisions and assumptions

- 2026-12-23: B3, B4 and B5 are older than the 5 tickets. They were found in the files that 278 skipped.
- 2026-12-23: E1461 for parts with inner columns is wanted (comment of `order_in_file`). Only the docs were changed.
- 2026-12-23: no entry in `CHANGELOG.md`, as in cleanup 278: users see no difference.

## Ideas

- `cache.md` could name the parts that `--reuse` cannot take.

## Rejected approaches

- `needs_new_format` also in `part/behavior.rs`: the marked length in the output would change.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libformat -p lohuwika-libcheck` | all passed, 0 failed (3 ignored, among them the comparisons with the old C++ program) |
| `cargo test --release -p lohuwika-spice` | all passed, 0 failed |
| `cargo test --release -p lohuwika-cli --test stimulus --test stimulus_profiles --test test_pairs` | 46 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test outputs --test loads --test test_pairs` | 40 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test regress_252 --test docs_commands --test state_machines --test part_limits --test ratings` | 69 passed; 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run | @FULL@ |

## Test changes

None.

## Open problems

- Files that were not read: list in the report.
