# 187 - Progress

Updated: 2026-12-21 12:05 UTC

## State

Started. Cause confirmed in code: `table_file::write` drops rows with time < `.tran` start,
`cache::key_for_file` still attaches the key.

## Next step

Failing test in `crates/lohuwika-cli/tests/cache.rs`, then fix in `key_for_file`.

## Decisions and assumptions

- 2026-12-21: R1 option: refuse with E1461, no new code. No key in the `-o` file when rows
  before the start were dropped. Reason: writing the dropped rows would change what the file
  shows; a format change is out of scope. Files of older builds fail with E1460 anyway (key
  holds program checksum).

## Rejected approaches

- Write all rows into the file: file shows rows before the start, differs from CSV; changes
  output of `--format bin`.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems

None.
