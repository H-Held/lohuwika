# 354 - Progress

Updated: 2026-12-30 13:07 UTC

## State

The UTF-8 check runs only when the measurement has no other error, on the same bytes. Positive and negative tests are written.

## Next step

Batch run with 354, 357, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: the file is read once.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | FAILED, 2 messages |
| the same test after the fix | ok |
| all tests of mcp, route, libcheck, libformat, spice (changes of 348, 349, 351 to 354) | 998 passed; 0 failed |
| `lohuwika-cli` `--test import_kicad --test project_sidecar --test test_cmd --test step` | 107 passed; 0 failed |

## Test changes

None.

## Open problems

None.
