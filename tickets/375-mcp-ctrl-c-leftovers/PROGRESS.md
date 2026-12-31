# 375 - Progress

Updated: 2026-12-31 01:11 UTC

## State

Done: code, tests, docs, changelog. Both new tests with SIGINT failed on the old code (the program still ran).

## Next step

Batch with the other bug tickets, full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: one list of programs and folders in `leftovers.rs`; `std::process::exit` drops nothing.
- 2026-12-31: `lohuwika --version` is not on the list: it ends by itself after 10 s at the latest.

## Test changes

None.
