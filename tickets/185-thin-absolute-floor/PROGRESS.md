# 185 - Progress

Updated: 2026-12-21 10:40 UTC

## State

Fix done in `2147bfd`: tolerance `e * top + THIN_FLOOR` (1e-6) in `table_file.rs`.
Full run done. suite50 `same` against base `787012a` running.

## Next step

suite50 result, then merge.

## Decisions and assumptions

- 2026-12-21: floor as named const `THIN_FLOOR = 1e-6`, applied to every column (time column
  too, unused by `covers`). Reason: docs say + 1e-6 for every column.
- 2026-12-21: 4 failures of `lohuwika-layout --test field` accepted: no headless browser on
  this machine; unrelated crate; same as 162. CI has Chrome.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --lib thinning` before fix | `thinning_tolerance_has_the_absolute_1e_6` FAILED: `kept 3000 of 3000` |
| same after fix, plus `--lib table_file`, `--test compact_results` | 11 passed; 8 passed |
| `cargo test --workspace --release --locked --no-fail-fast` | 1732 passed, 4 failed (field, no browser), 14 ignored |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |

## Test changes

None.

## Open problems

none
