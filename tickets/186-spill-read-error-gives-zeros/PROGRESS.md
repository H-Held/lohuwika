# 186 - Progress

Updated: 2026-12-21 09:00 UTC

## State

Fix done (`5164773`): `file_bytes` gives `None` on a failed or short read -> NaN rows (also
in `Clone`: empty packed block); `unpacked` wants all bytes used. Doc: `docs/api/table-file.md`,
"Memory during the run". Tests failed before the fix (`69a4f69`): zero buffer gave 300 zeros; cut file gave real-looking values in block 2.

## Next step

Full test run, clippy, then merge.

## Decisions and assumptions

- 2026-12-21: R1 = NaN rows, no stop with error. Reason: documented rule "never silently
  other numbers" already gives NaN for damaged blocks (LoHuWiKa#184); `Table::blocks`/`rows`
  return no `Result`, an error would change the public API of `lohuwika-core`; NaN marks
  exactly the lost block, earlier and later blocks stay usable.

## Ideas

## Rejected approaches

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-core --lib -- sim::circuit` | ok. 45 passed; 0 failed |
| suite50 `same` dev `787012a` vs branch, `--threads 2` | same: 50 of 50 equal |

## Test changes

None.

## Open problems
