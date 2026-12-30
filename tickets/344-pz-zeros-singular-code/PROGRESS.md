# 344 - Progress

Updated: 2026-12-30 13:01 UTC

## State

`Linear::zeros` checks the matrix of the circuit before the larger matrix of the zeros. Positive and negative tests are written.

## Next step

Batch run with 344, 345, 346, 347, 350, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: own check `pencil::singular` with the pivots only, because the roots are not needed.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | FAILED, E1184 instead of E1183 |
| the same test after the fix | ok |
| all tests of core, spice, layout, cli (batch 344, 345, 346, 347, 350) | 3329 passed; 4 browser tests of `lohuwika-layout --test field` cannot run on this computer (no Chromium), CI runs them; 2 new tests had wrong expectations of their own (344, 346), corrected before the first commit |

## Test changes

None.

## Open problems

None.
