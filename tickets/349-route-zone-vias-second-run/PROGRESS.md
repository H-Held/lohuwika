# 349 - Progress

Updated: 2026-12-30 13:07 UTC

## State

A via up to clearance + 1 mm away counts when one track joins it to the pad. Positive and negative tests are written.

## Next step

Batch run with 348, 349, 351, 352, 353, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: the track must join pad and via. A via of the net at that distance without a track does not count, as before.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | FAILED, 1 via more in the second run |
| the same test after the fix | ok |
| all tests of mcp, route, libcheck, libformat, spice (changes of 348, 349, 351 to 354) | 998 passed; 0 failed |
| `lohuwika-cli` `--test import_kicad --test project_sidecar --test test_cmd --test step` | 107 passed; 0 failed |

## Test changes

None.

## Open problems

None.
