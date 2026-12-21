# 209 - Progress

Updated: 2026-12-21 23:03 UTC

## State

- Base commit: `e6186b9` (`dev` at lock time). Base binary saved for benchmarks.
- Review done, refactors done. Affected tests, clippy, suite50 `same` pass. Full run on `78be5ce` (dev merged) running.
- Locked tickets besides 209: none. Skipped files: none.

## Next step

- Windows clippy, full run, report, merge.

## Decisions and assumptions

- 2026-12-21: known points are tickets already, no duplicates: 225 (gear + pulse step
  limit), 226 (cache hit read speed), 227 (`engine()` checksum per run), 228
  (`cache_min_seconds` includes lookup). `duty` refused under `--record none` /
  `checks`: ticket 195 by design.
- 2026-12-21: missing tests are added as new test functions (as cleanups 174, 183); no
  existing test body or expected value changed.

## Findings

| # | Ticket | File | Kind | Finding | Result |
|---|---|---|---|---|---|
| A1 | 188 | cli `cache.rs` module doc | other | line of 118 characters | fixed |
| A2 | 188 | cli `cache.rs` `dependency_lines` | performance | library set loaded a second time per keyed run | kept: measured, below |
| B1 | 187 | cli `cache.rs` `key_for_file` | other | not the exact complement of `after_start` for a first time `NaN` (damaged spill block) | kept: then no key (E1461 on `--reuse`), safe side |
| C1 | 191 | cli `table_file.rs` `AnyTable::open`, `open_head` | duplication | same magic dispatch twice | fixed: `AnyTable::by_magic` |
| C2 | 191 | cli `cache.rs` `load`, `load_from` | duplication | same `damaged` closure twice | fixed: `Refused::damaged` |
| D1 | 196 | cli `record_cmd.rs`, `lib.rs` | duplication | 6 counter lines into `Timing` twice | fixed: `Timing::counters` |
| D2 | 196 | cli `record_cmd.rs` `conflict` | wrong doc | says `-o` is E1074 there; the caller checks `-o` | fixed |
| D3 | 196 | spice `measure/stream.rs` `Stream::push` | performance | every row goes to every measurement, also finished ones | kept: skip measured in 6 variants, 60 early `.meas` up to 1.8x faster but 60 whole-run `.meas` 5 to 60 % slower; reverted |
| D4 | 196 | spice `measure/stream.rs` | other | comment of 101 characters | fixed |
| D5 | 196 | cli `tests/record_none.rs` | duplication | own `ROOT` = `support::ROOT` | fixed |
| D6 | 196 | cli `tests/record_none.rs` | missing test | `--digits`, `--events` with `--record none` | fixed: new test |
| D7 | 196 | cli `tests/record_none.rs` | missing test | `cache: off for --record none` | fixed: new test |
| D8 | 196 | cli `record_cmd.rs` power notice | missing test | no test of the power state notice | kept: needs a library part with power states; note for 195 |
| D9 | 196 | cli `lib.rs` `.op` branch | unclear structure | empty `if written.record_none` branch with a comment | kept: comment says why, clear enough |
| E1 | 194 | core `spill.rs` `free_ram` | naming | next to `free_room`, but minus 1 GiB reserve | fixed: `free_above_reserve` |
| E2 | 194 | core `tests/job_limit.rs` | duplication | `JobLimits` again (of `spill.rs`) | kept: integration test cannot see the private `os` module |
| E3 | 194 | core `spill.rs` Windows `os` | other | job object code never run | checked by reading: layouts, class 9 / 28, flags 0x100 / 0x200, `PROCESS_MEMORY_COUNTERS_EX`; no finding |
| F1 | 194, 196 | ticket texts 065, 066, 067, 195, 197 | other | E1070, E1073, E1074 shipped; open tickets plan them for other texts; 195/197 and 065/066/067 plan E1071, E1072, E1075, E1076 twice | new ticket |

## Benchmarks

- A2: tiny netlist, `--format bin` (builds the key), base, median of 5: no library
  0.051 s, `--library library/` 0.086 s; CSV with library 0.020 s. Key part of the library
  about 0.035 s of which the loader second time about 0.020 s. `engine()` (227) is most of
  the rest. Reuse needs an API change in lohuwika-spice: kept.
- D3 base, `--record none`, RC `.tran 1u 2` (2.05 M rows), `solve_s` median of 5: no
  `.meas` 0.327 s, 1 `.meas` 0.350 s, 60 `.meas` 0.669 s.

## Rejected approaches

- D3 skip of finished measurements in `Stream::push`: `Vec::retain` over an index list,
  `filter` on `done()`, checks hoisted into `Item::feed`, finished items moved out (also
  `#[inline(always)]`). Each slower with 60 whole-run `.meas` (+5 to +60 %).

## Tests

| Command | Result (summary line) |
|---|---|
| base `e6186b9`: `cargo test --workspace --release --locked --no-fail-fast` | 146 binaries: 1784 passed, 4 failed, 14 ignored; the 4 = `field.rs` c1, c4, c5, c6 `no headless browser` |
| `cargo test --release --locked -p lohuwika-spice --lib measure` | 12 passed; 0 failed |

| `cargo test --release --locked -p lohuwika-cli --test record_none --test cache --test max_ram --test timing` | 14, 21, 8, 2 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --lib`; core `--lib -- sim::circuit` | 56 passed; 50 passed |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |
| suite50 `same` base vs branch (own `XDG_CACHE_HOME`) | `same: 50 of 50 equal` |
| `cargo clippy -p lohuwika-core -p lohuwika-cli --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings` | pass |

## Test changes

None. New tests: `finished_measurements_take_no_more_rows` (spice),
`digits_and_events_are_usage_errors_with_record_none`, `cache_is_off_with_record_none` (cli).

## Open problems
