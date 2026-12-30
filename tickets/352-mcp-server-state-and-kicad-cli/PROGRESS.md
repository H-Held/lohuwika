# 352 - Progress

Updated: 2026-12-30 13:07 UTC

## State

State folders count when their server answers `ping` with the owner token of the folder. Positive and negative tests are written.

## Next step

Batch run with 348, 349, 351, 352, 353, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: ask the server instead of testing the process id. Ids are used again, and the token shows that it is the right server.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | FAILED: connection refused of the stale folder; `cannot start kicad-cli ./boom` |
| the same test after the fix | ok |
| all tests of mcp, route, libcheck, libformat, spice (changes of 348, 349, 351 to 354) | 998 passed; 0 failed |
| `lohuwika-cli` `--test import_kicad --test project_sidecar --test test_cmd --test step` | 107 passed; 0 failed |

## Test changes

None.

## Open problems

None.
