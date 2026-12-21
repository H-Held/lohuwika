# 186 - Progress

Updated: 2026-12-21 07:50 UTC

## State

Started. Read rd.md, eval.md, `table.rs`, `spill.rs`, `pack.rs`.

## Next step

Tests that fail on `dev`: truncated temporary file (C1), zero buffer of a real block (C2).
Then fix in `file_bytes` and `unpacked`.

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

## Test changes

None.

## Open problems
