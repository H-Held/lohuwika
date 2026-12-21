# 208 - Summary

- Result: done. Review of 204, 205, 206, 207, 186, 190, 185, 189: 9 findings, 5 fixed
  (A1, B1, B2, F1, G1), 4 kept with reason (B3, B4, H1, H2). No bugs, no new tickets.
  Full list: [docs/reviews/2026-12-21-208-cleanup.md](../../../docs/reviews/2026-12-21-208-cleanup.md).
- Performance (F1): `--thin` no longer copies the anchor row per row. Output phase of
  2 million rows: 0.1187 s to 0.0909 s (50 kHz sine), 2.672 s to 1.960 s (1 kHz sine);
  median of 7 runs, release, same machine, CSV byte-identical.
- G1: `only_entry` in cli `tests/cache.rs` (189) is now `#[cfg(unix)]`; before it was dead
  code on Windows, so the Windows CI clippy job (`-D warnings`) failed. Not verified on
  Windows here (no Windows target installed); CI checks it.
- Skipped: nothing (no other ticket locked).
- Merged into: `dev`
- Version impact: Z (internal, `--thin` faster)
- Last complete progress: `934b2a7` (`PROGRESS.md`).
- Base commit: `574b577`.

## Decisions

- 2026-12-21: 4 browser tests `lohuwika-layout --test field` (c1, c4, c5, c6) fail here with
  `no headless browser` (only Firefox, Chromium needed). Dennis decided (2026-12-21): merge
  without them, as 135. CI has Chrome. Same 4 fail on base.
- 2026-12-21: G1 fixed here, not as a new ticket: test build only, no product behaviour;
  WORKFLOW "`dev` red: fix it at once".

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: findings table with file, kind and result in the review report |
| C2 | pass: every changed file has a finding: `team.rs` A1; `run.rs` B1, B2; `table_file.rs` F1; `tests/cache.rs` G1; CHANGELOG, review report, ticket files |
| C3 | pass: see Tests (`cargo deny check` not run: `Cargo.lock` unchanged; library data not touched) |
| C4 | pass: negative tests of the 8 tickets green in the full run, unchanged |
| C5 | pass: suite50 `same` base `574b577` vs branch: `same: 50 of 50 equal`; `--thin` CSV byte-identical (2 netlists); no bug findings |
| C6 | pass: no test merged or removed |
| C7 | pass: no expected value, tolerance, skip or golden file changed (G1 only adds `cfg(unix)` to a helper of `cfg(unix)` tests) |
| C8 | pass: no ticket locked besides 208 |

## Tests

| Command | Result |
|---|---|
| base `574b577`: `cargo test --workspace --release --locked --no-fail-fast` | 1736 passed, 4 failed, 14 ignored (143 binaries) |
| branch: `cargo test --workspace --release --locked --no-fail-fast` | 1736 passed, 4 failed, 14 ignored (143 binaries); the 4 = `field.rs` c1, c4, c5, c6 `no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER` |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` (Rust 1.100.1) | pass |
| suite50 `same` (own `XDG_CACHE_HOME`) | `same: 50 of 50 equal` |

suite50 tool not touched: its tests not run.

## Test changes

None.

## Open points

- Windows: G1 and everything else only by CI.
- The 14 ignored tests, the 4 browser tests.
