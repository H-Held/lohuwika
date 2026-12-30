# 345 - Progress

Updated: 2026-12-30 13:01 UTC

## State

The watcher of the rows fills in counts of 0 when the option is set and the solver has no period cache. Positive and negative tests are written.

## Next step

Batch run with 344, 345, 346, 347, 350, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: done in one place in `table.rs`, not in every solver.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | FAILED, `enabled` was false |
| the same test after the fix | ok |
| all tests of core, spice, layout, cli (batch 344, 345, 346, 347, 350) | 3329 passed; 4 browser tests of `lohuwika-layout --test field` cannot run on this computer (no Chromium), CI runs them; 2 new tests had wrong expectations of their own (344, 346), corrected before the first commit |

## Test changes

None.

## Open problems

The `start` line still says `enabled: false`; outside of this ticket.
