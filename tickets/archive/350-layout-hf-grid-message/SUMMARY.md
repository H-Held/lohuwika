# 350 - Summary

- Result: `hf` changes the key in the text of E0901. `dc` and `thermal` keep theirs.
- Merged into: dev, in one batch (344, 345, 346, 347, 350). Version impact: Z.
- Last complete progress: `tickets/350-layout-hf-grid-message/PROGRESS.md` at commit `6fd5e1c8`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | the text is changed where `hf` calls the grid of `dc`, so the grid keeps one text. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `b52bcbf5` (batch; Linux, local) | 4142 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52755485701 at `b52bcbf5` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED, `raise grid_mm` |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

None.
