# 346 - Summary

- Result: A part with both tables gives a warning in `.ac`, `.loop` and `.noise`.
- Merged into: dev, in one batch (344, 345, 346, 347, 350). Version impact: Z.
- Last complete progress: `tickets/346-bead-with-l-vs-current-small-signal/PROGRESS.md` at commit `dcb99243`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | warning instead of the curve, because `z_vs_current` already holds the effect of the current. Both together would count it twice. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `b52bcbf5` (batch; Linux, local) | 4142 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52755485701 at `b52bcbf5` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED, no warning |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

No library part has both tables today; the test uses a test library.
