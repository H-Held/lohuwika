# 349 - Summary

- Result: A via up to clearance + 1 mm away counts when one track joins it to the pad.
- Merged into: dev, in one batch (348, 349, 351, 352, 353). Version impact: Z.
- Last complete progress: `tickets/349-route-zone-vias-second-run/PROGRESS.md` at commit `5da153f0`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | the track must join pad and via. A via of the net at that distance without a track does not count, as before. |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `e67dfc42` (batch; Linux, local) | 4152 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52756563568 at `e67dfc42` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| new test against the code before the fix | FAILED, 1 via more in the second run |
| the same test after the fix | ok |

## Test changes

None, only new tests.

## Not verified, open points

None.
