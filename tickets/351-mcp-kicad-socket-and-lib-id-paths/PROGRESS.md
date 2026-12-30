# 351 - Progress

Updated: 2026-12-30 13:07 UTC

## State

`peer.rs` asks the system for the user at the other end. `split_lib_id` refuses paths. Positive and negative tests are written.

## Next step

Batch run with 348, 349, 351, 352, 353, then merge into `dev`.

## Decisions and assumptions

- 2026-12-30: also an explicit socket is checked. KiCad runs as the same user, so nothing valid is lost.
- 2026-12-30: `libc` and `windows-sys` directly instead of the feature `socket` of nix. Both are in the tree already; the feature would bring two new packages.
- 2026-12-30: `unsafe` only in the marked module `peer.rs`, each block with a `SAFETY` comment.

## Ideas

None.

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| new test against the code before the fix | `lib_id`: FAILED, E -32011 with the path outside of the library. The test of the foreign user needs the new function and does not compile with the old code |
| the same test after the fix | ok |
| all tests of mcp, route, libcheck, libformat, spice (changes of 348, 349, 351 to 354) | 998 passed; 0 failed |
| `lohuwika-cli` `--test import_kicad --test project_sidecar --test test_cmd --test step` | 107 passed; 0 failed |

## Test changes

None.

## Open problems

- The Windows part is type-checked here (`cargo check --target x86_64-pc-windows-gnu`). Its test runs only in CI.
- A real second user is not tested: the test asks for another user id instead.
