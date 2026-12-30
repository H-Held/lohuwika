# 351 - Summary

- Result: `peer.rs` asks the system for the user at the other end. `split_lib_id` refuses paths.
- Merged into: dev, in one batch (348, 349, 351, 352, 353). Version impact: Z.
- Last complete progress: `tickets/351-mcp-kicad-socket-and-lib-id-paths/PROGRESS.md` at commit `4ec38455`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | also an explicit socket is checked. KiCad runs as the same user, so nothing valid is lost. |
| 2026-12-30 | `libc` and `windows-sys` directly instead of the feature `socket` of nix. Both are in the tree already; the feature would bring two new packages. |
| 2026-12-30 | `unsafe` only in the marked module `peer.rs`, each block with a `SAFETY` comment. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `e67dfc42` (batch; Linux, local) | 4152 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52756563568 at `e67dfc42` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | `lib_id`: FAILED, E -32011 with the path outside of the library. The test of the foreign user needs the new function and does not compile with the old code |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

- The Windows part is type-checked here; its test runs only in CI (Windows).
- A real second user is not tested: the test asks for another user id instead.
- Files that `lib_id` names inside of the library folder can still be links to other places. Whoever can write there is the user anyway.
