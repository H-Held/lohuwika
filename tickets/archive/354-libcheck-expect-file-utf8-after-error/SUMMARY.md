# 354 - Summary

- Result: The UTF-8 check runs only when the measurement has no other error, on the same bytes.
- Merged into: dev, in one batch (354, 357). Version impact: Z.
- Last complete progress: `tickets/354-libcheck-expect-file-utf8-after-error/PROGRESS.md` at commit `2b784f3d`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | the file is read once. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `27795ba3` (batch; Linux, local) | 4154 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52758284764 at `27795ba3` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED, 2 messages |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

None.
