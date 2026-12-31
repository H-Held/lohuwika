# 367 - Progress

Updated: 2026-12-31 00:18 UTC

## State

Done: code, tests, docs, changelog. The new test failed on the old code. `--strict` was only read before: the program took it with exit 0 and `step_cmd` never sees it.

## Next step

Batch with the other bug tickets, full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: `--strict` is refused, not implemented: no command reports links by itself yet, and `step_cmd.rs` is locked by 200.

## Test changes

None.
