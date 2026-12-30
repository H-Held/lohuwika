# 353 - Progress

Updated: 2026-12-30 13:07 UTC

## State

`run` uses the message that `test` has. The check of the stepped parameter gives place and text in one function for all three callers. Positive and negative tests are written.

## Next step

Batch run with 348, 349, 351, 352, 353, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: no new code or text.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | FAILED: no message; the text about steps instead of E1051 |
| the same test after the fix | ok |
| all tests of mcp, route, libcheck, libformat, spice (changes of 348, 349, 351 to 354) | 998 passed; 0 failed |
| `lohuwika-cli` `--test import_kicad --test project_sidecar --test test_cmd --test step` | 107 passed; 0 failed |

## Test changes

None.

## Open problems

None.
