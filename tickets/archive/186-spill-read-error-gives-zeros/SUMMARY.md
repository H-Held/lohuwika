# 186 - Summary

- Result: done. A spilled block the temporary file cannot give back (read error, file too
  short) gives `NaN` in every value of its rows, never zeros or other numbers. Other blocks
  unchanged. `Table::file_bytes` returns `None` on a failed read; `blocks()`/`rows()` then
  unpack nothing (NaN rows); `Clone` makes an empty packed block (NaN rows on read).
  `unpacked` treats a block whose bytes are not all used as damaged (R2).
- Doc: `docs/api/table-file.md`, "Memory during the run".
- Merged into: `dev`
- Version impact: Z
- Last complete progress: `31b842f` (`PROGRESS.md`).
- Base commit: `787012a`.

## Decisions

- 2026-12-21, R1: NaN rows, no stop with an error. Why: the documented rule "never silently
  other numbers" already gives NaN for damaged blocks (LoHuWiKa#184); `Table::blocks`/`rows`
  return no `Result`, an error would change the public API of `lohuwika-core`; NaN marks
  exactly the lost rows, the rest of the result stays usable.
- 2026-12-21: test hook `SpillFile::cut` (`#[cfg(test)]`, `set_len`) simulates a temporary
  file shortened by someone else; no fake read errors in non-test code.

## eval.md checks

| # | Result |
|---|---|
| C1 | pass: `a_block_the_file_cannot_give_back_gives_nan_rows`: file cut in the middle of block 2 of 4; block 2 all NaN, blocks 0, 1, 3 exact, also in the clone. Before the fix: real-looking values (row 87380) |
| C2 | pass: `a_zero_buffer_of_a_real_block_gives_nan_rows`: zero buffer of a real block's length (100 rows, 3 columns) gives 300 NaN; real bytes give the rows back. Before the fix: 300 zeros |
| C3 | pass: suite50 `same` dev `787012a` vs branch, `--threads 2`: `same: 50 of 50 equal` |

## Tests

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-core --lib -- sim::circuit` | ok. 45 passed; 0 failed |
| `cargo test --workspace --release --locked --no-fail-fast` | 1732 passed, 4 failed, 14 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass (Rust 1.100.1) |
| after the clippy fix in the C1 test (struct init, no change of what it checks): `cargo test --release --locked -p lohuwika-core --no-fail-fast` | 361 passed, 0 failed, 0 ignored |

The 4 failures: `crates/lohuwika-layout/tests/field.rs` (c1, c4, c5, c6), `no headless browser:
install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`. This machine has no
browser; crate not touched by this ticket; same as LoHuWiKa#135. CI has Chrome.

## Test changes

None. 2 new tests in `table.rs`.

## Open points

- suite50 runs do not spill on this machine (15 GB RAM); spilled read-back that works is
  covered by `rows_do_not_depend_on_where_they_are_kept`.
