# 185 - Summary

- Result: done. `run --thin <e>` tolerance of column `j` is now `e * max|x_j| + 1e-6`, as
  `docs/api/table-file.md`, the help text and 165 say. Before: `e * max|x_j|`, so a 1e-10
  ripple on a 1e-9 peak kept every row. Code: `crates/lohuwika-cli/src/table_file.rs`, const
  `THIN_FLOOR`.
- Docs: none changed (they already said + 1e-6).
- Merged into: `dev`
- Version impact: Z
- Last complete progress: `500fb14` (`PROGRESS.md`).
- Base commit: `787012a`; `dev` `8b5d4ae` (186, 190) merged in before the final test.

## Decisions

- 2026-12-21: floor as named const `THIN_FLOOR = 1e-6`, added to every column (time column
  too; `Thinner::covers` never checks column 0). Why: docs give + 1e-6 per column, values in V or A.
- 2026-12-21: 4 failures of `lohuwika-layout --test field` accepted. Why: no headless browser
  on this machine; crate not touched; same as 162 and 186. CI has Chrome.

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: `thinning_tolerance_has_the_absolute_1e_6`: 3000 rows, `v(a)` = 0.9e-9 +- 1e-10, `--thin 1e-3`: kept 4 of 3000 |
| C2 | pass: same test on the code before the fix: `kept 3000 of 3000` (FAILED) |
| C3 | pass: suite50 `same` without `--thin`: `same: 50 of 50 equal`, base `787012a` vs `2147bfd`, and base `8b5d4ae` vs merged branch |

Negative pair: `thinning_keeps_ripple_above_the_tolerance`: ripple 2e-6 on 0 keeps 3000 of
3000 (floor does not drop real signal above 1e-6).

## Tests

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --lib thinning` before fix | 4 passed, 1 failed (`kept 3000 of 3000`) |
| after fix: `--lib table_file`; `--test compact_results` | 11 passed; 8 passed |
| `cargo test --workspace --release --locked --no-fail-fast` (on `2147bfd`) | 1732 passed, 4 failed, 14 ignored |
| merged state: `cargo test --workspace --release --locked --no-fail-fast -- --skip speed_medium --skip speed_slow` | 1728 passed, 4 failed, 5 ignored (143 test binaries) |
| merged state: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |
| merged state: `cargo test --locked` in `scripts/bench/suite50/tool` | 15 passed |

The 4 failures: `crates/lohuwika-layout/tests/field.rs` (c1, c4, c5, c6), `no headless browser:
install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`.

## Test changes

None. 2 new tests in `table_file.rs`.

## Open points

- Windows: only by CI. `cargo deny check` not run (no dependency change).
- suite50 `same` run with own `XDG_CACHE_HOME` (shared `lohuwika-perf/same/` disturbs parallel runs).
