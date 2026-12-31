# 368 - Progress

Updated: 2026-12-31 00:18 UTC

## State

Done: code, tests, docs, changelog. Two of the new tests got no answer in 5 s on the old code.

## Next step

Batch with the other bug tickets, full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: above 3e6 points the factor comes from squaring. Its last bits differ, but such sweeps took more than 1 s before (R3).
- 2026-12-31: `stop / start` above 1.8e308 counts by two logarithms. Before, the count overflowed.

## Test changes

None.
