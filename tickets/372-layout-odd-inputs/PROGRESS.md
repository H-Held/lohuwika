# 372 - Progress

Updated: 2026-12-31 00:27 UTC

## State

Done: code, tests, docs, changelog. Finding (a) shown: E0902 with NaN. Finding (b) was only read: the call of the goal (`--png-every 1e-30` with the default `dt`) already
gave E0903 (`--png-every must not be below dt`). With `dt = 1e-30` in the config the overflow is real: a debug build stops, a
release build wraps to 0 and answers `time steps; raise dt`.

## Next step

Batch with the other bug tickets, full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: `layout stray` and `peec` keep their own line: `stray` is not in the ticket, `peec` is locked by 080.

## Test changes

None.
