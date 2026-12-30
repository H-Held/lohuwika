# 345 - Summary

- Result: The watcher of the rows fills in counts of 0 when the option is set and the solver has no period cache.
- Merged into: dev, in one batch (344, 345, 346, 347, 350). Version impact: Z.
- Last complete progress: `tickets/345-progress-period-cache-general-solver/PROGRESS.md` at commit `1e1d444b`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | done in one place in `table.rs`, not in every solver. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `b52bcbf5` (batch; Linux, local) | 4142 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52755485701 at `b52bcbf5` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED, `enabled` was false |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

The `start` line of the progress still says `enabled: false`. Outside of this ticket.
