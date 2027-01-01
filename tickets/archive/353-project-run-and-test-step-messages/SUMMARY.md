# 353 - Summary

- Result: `run` uses the message that `test` has. The check of the stepped parameter gives place and text in one function for all three callers.
- Merged into: dev, in one batch (348, 349, 351, 352, 353). Version impact: Z.
- Last complete progress: `tickets/353-project-run-and-test-step-messages/PROGRESS.md` at commit `a52700eb`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | no new code or text. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `e67dfc42` (batch; Linux, local) | 4152 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52756563568 at `e67dfc42` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED: no message; the text about steps instead of E1051 |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

None.
