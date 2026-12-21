# 209 - Summary

- Result: done. Review of 188, 187, 191, 196, 194: 17 findings, 10 fixed (A1, C1, C2, D1,
  D2, D4, D5, D6, D7, E1), 7 kept with reason (A2, B1, D3, D8, D9, E2, F1; F1 fixed on
  `dev` by Henry in parallel). No bugs, no new tickets.
  Full list: [docs/reviews/2026-12-21-209-cleanup.md](../../../docs/reviews/2026-12-21-209-cleanup.md).
- Performance: no optimisation merged. D3 (skip finished `.meas` in `--record none`): early
  windows up to 1.8x faster, but whole-run `.meas` 5 to 60 % slower in all 6 variants:
  reverted. A2 (second library load for the key): about 0.020 s, needs an API change: kept.
  Refactors without regression: cache hit 0.390 s / 0.388 s, `convert` 0.315 s / 0.311 s
  (base / branch, median of 7).
- Skipped: nothing at the start. 225 locked during the work (core gear step control): not
  touched.
- Merged into: `dev`
- Version impact: Z (internal, no behaviour change)
- Last complete progress: `a9cf419` (`PROGRESS.md`).
- Base commit: `e6186b9`; `dev` merged in at `78be5ce` (only `AGENTS.md` and tickets).

## Decisions

- 2026-12-21: 4 browser tests `lohuwika-layout --test field` (c1, c4, c5, c6) fail here with
  `no headless browser`. Dennis decided (2026-12-21): merge without them, as 135. CI has
  Chrome. Same 4 fail on base.
- 2026-12-21: missing tests (D6, D7) added as new test functions, as cleanups 174 and 183
  did; no existing test body or expected value changed.
- 2026-12-21: F1 not a new ticket: `67360f2` (Henry) moved the codes of 065, 066, 067 while
  209 ran; checked after merging `dev`: no open ticket plans E1070, E1073 or E1074 again.
- 2026-12-21: known points not filed again: 225 to 228, `duty` with `--record none` (195).

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: findings table with file, kind and result in the review report |
| C2 | pass: every changed file has a finding: `cache.rs` A1, C2; `table_file.rs` C1; `record_cmd.rs` D1, D2; `lib.rs`, `timing.rs` D1; `stream.rs` D4; `tests/record_none.rs` D5, D6, D7; `spill.rs`, `table.rs` E1; review report, ticket files |
| C3 | pass: see Tests (`cargo deny check` not run: `Cargo.lock` unchanged; library data not touched) |
| C4 | pass: negative tests of the 5 tickets green in the full run, unchanged |
| C5 | pass: suite50 `same` base `e6186b9` vs branch: `same: 50 of 50 equal`; `--record none` stderr of 2 netlists with 60 `.meas` byte-identical; no bug findings |
| C6 | pass: no test merged or removed |
| C7 | pass: no expected value, tolerance, skip or golden file changed; 2 tests added |
| C8 | pass: no ticket locked at the start besides 209; 225 (locked later) not touched |

## Tests

| Command | Result |
|---|---|
| base `e6186b9`: `cargo test --workspace --release --locked --no-fail-fast` | 1784 passed, 4 failed, 14 ignored (146 binaries) |
| branch `78be5ce`: `cargo test --workspace --release --locked --no-fail-fast` | 1786 passed, 4 failed, 14 ignored (146 binaries); the 4 = `field.rs` c1, c4, c5, c6 `no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER` |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` (Rust 1.100.1) | pass |
| `cargo clippy -p lohuwika-core -p lohuwika-cli --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings` | pass |
| suite50 `same` (own `XDG_CACHE_HOME`) | `same: 50 of 50 equal` |

## Test changes

None. New: `digits_and_events_are_usage_errors_with_record_none`,
`cache_is_off_with_record_none` (cli `tests/record_none.rs`).

## Open points

- Windows: job object code (194) and everything else only by CI; clippy clean here.
- D8: power state notice of `--record none` without test (note for 195).
- The 14 ignored tests, the 4 browser tests.
