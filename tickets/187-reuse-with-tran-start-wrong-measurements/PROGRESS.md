# 187 - Progress

Updated: 2026-12-21 12:41 UTC

## State

Fix done: `cache::key_for_file` gets the `.tran` start; no key when the first row is before
it. Tests C1 (negative) and C2 (positive) in `crates/lohuwika-cli/tests/cache.rs`. Docs
`docs/api/cache.md`.

## Next step

Full run running (fmt, clippy pass). Then SUMMARY, archive, merge.

## Decisions and assumptions

- 2026-12-21: R1 option: refuse with E1461, no new code. No key in the `-o` file when rows
  before the start were dropped. Reason: writing the dropped rows would change what the file
  shows; a format change is out of scope. Files of older builds fail with E1460 anyway (key
  holds program checksum).
- 2026-12-21: edge "start before the first sample": `.tran` refuses start < 0
  (`tstart must be at least 0 and below tstop`), first sample is t=0, so only start 0. Tested
  with no start and start 0.

## Rejected approaches

- Write all rows into the file: file shows rows before the start, differs from CSV; changes
  output of `--format bin`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test cache reuse_` before fix | new C1 test FAILED: `left: 0 right: 1` (exit 0 instead of 1) |
| `cargo test --release --locked -p lohuwika-cli --test cache` after fix | `test result: ok. 16 passed; 0 failed` |
| Findings netlist by hand, start 20u | `error E1461: result file has no circuit information`, exit 1; without start: reuse exit 0, same `vmax` |

## Test changes

None.

## Open problems

None.
