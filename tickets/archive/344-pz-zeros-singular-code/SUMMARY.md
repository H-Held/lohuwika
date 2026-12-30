# 344 - Summary

- Result: `Linear::zeros` checks the matrix of the circuit before the larger matrix of the zeros.
- Merged into: dev, in one batch (344, 345, 346, 347, 350). Version impact: Z.
- Last complete progress: `tickets/344-pz-zeros-singular-code/PROGRESS.md` at commit `0a38b2ce`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | own check `pencil::singular` with the pivots only, because the roots are not needed. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `b52bcbf5` (batch; Linux, local) | 4142 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52755485701 at `b52bcbf5` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED, E1184 instead of E1183 |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

None.
