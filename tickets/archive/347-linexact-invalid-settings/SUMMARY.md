# 347 - Summary

- Result: `linexact` uses the same check of the settings as the general solver.
- Merged into: dev, in one batch (344, 345, 346, 347, 350). Version impact: Z.
- Last complete progress: `tickets/347-linexact-invalid-settings/PROGRESS.md` at commit `e3850d0c`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | infinite `stop` or `max_step` is refused here too, because the step size counts relative to `max_step`. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `b52bcbf5` (batch; Linux, local) | 4142 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52755485701 at `b52bcbf5` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED, `Ok` with 100001 rows |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

None.
