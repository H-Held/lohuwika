# 350 - Progress

Updated: 2026-12-30 13:01 UTC

## State

`hf` changes the key in the text of E0901. `dc` and `thermal` keep theirs. Positive and negative tests are written.

## Next step

Batch run with 344, 345, 346, 347, 350, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: the text is changed where `hf` calls the grid of `dc`, so the grid keeps one text.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | FAILED, `raise grid_mm` |
| the same test after the fix | ok |
| all tests of core, spice, layout, cli (batch 344, 345, 346, 347, 350) | 3329 passed; 4 browser tests of `lohuwika-layout --test field` cannot run on this computer (no Chromium), CI runs them; 2 new tests had wrong expectations of their own (344, 346), corrected before the first commit |

## Test changes

None.

## Open problems

None.
