# 352 - Summary

- Result: State folders count when their server answers `ping` with the owner token of the folder.
- Merged into: dev, in one batch (348, 349, 351, 352, 353). Version impact: Z.
- Last complete progress: `tickets/352-mcp-server-state-and-kicad-cli/PROGRESS.md` at commit `89bee58e`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | ask the server instead of testing the process id. Ids are used again, and the token shows that it is the right server. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `e67dfc42` (batch; Linux, local) | 4152 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52756563568 at `e67dfc42` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED: connection refused of the stale folder; `cannot start kicad-cli ./boom` |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

None.
