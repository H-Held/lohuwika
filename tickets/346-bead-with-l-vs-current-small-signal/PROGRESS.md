# 346 - Progress

Updated: 2026-12-30 13:01 UTC

## State

A part with both tables gives a warning in `.ac`, `.loop` and `.noise`. Positive and negative tests are written.

## Next step

Batch run with 344, 345, 346, 347, 350, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: warning instead of the curve, because `z_vs_current` already holds the effect of the current. Both together would count it twice.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | FAILED, no warning |
| the same test after the fix | ok |
| all tests of core, spice, layout, cli (batch 344, 345, 346, 347, 350) | 3329 passed; 4 browser tests of `lohuwika-layout --test field` cannot run on this computer (no Chromium), CI runs them; 2 new tests had wrong expectations of their own (344, 346), corrected before the first commit |

## Test changes

None.

## Open problems

None.
