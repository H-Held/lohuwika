# 289 - Summary

- Result: review of 252, 012, 283, 284, 285 and of files that 278 skipped. 6 bugs found (not fixed), 4 small
  cleanups, no behaviour change. Report with the commands for every bug:
  [2026-12-23-289-cleanup.md](../../../docs/reviews/2026-12-23-289-cleanup.md).
- Merged into: dev
- Version impact: none
- Last complete progress: `tickets/289-cleanup/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Findings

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

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the check of `format_version` in `limits.rs`, `ratings.rs`, `registers.rs` uses `needs_new_format`, not in `behavior.rs` | there the marked length would change |
| 2026-12-23 | E1461 for parts with inner columns is only documented | the code says that it is wanted |
| 2026-12-23 | no entry in `CHANGELOG.md` | users see no difference, as in 278 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-libformat -p lohuwika-libcheck` | all passed, 0 failed (3 ignored, among them the comparisons with the old C++ program) |
| `cargo test --release -p lohuwika-spice` | all passed, 0 failed |
| `cargo test --release -p lohuwika-cli --test stimulus --test stimulus_profiles --test test_pairs` | 46 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test outputs --test loads --test test_pairs` | 40 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test regress_252 --test docs_commands --test state_machines --test part_limits --test ratings` | 69 passed; 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run | 3034 passed 0 failed 17 ignored (batch of 065 279 110 287 289) |

## Test changes

None.

## Not verified, open points

- B1 to B6 are the tickets 291 to 296.
- Skipped files (running tickets) and files that were not read: list in the report. `fit_cmd/` and `cosim_cmd.rs`
  were read, but not tried with runs.
- No benchmark: no change for speed.
