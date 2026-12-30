# 357 - Summary

- Result: `import asc` keeps `.temp` with one number or one `{expression}` as a line. Other `.temp` lines stay comments with a warning.
- Merged into: dev, in one batch (354, 357). Version impact: Z.
- Last complete progress: `tickets/357-asc-import-temp-line/PROGRESS.md` at commit `db366db9`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | A number out of the range of `run`, for example `.temp -300`, stays too. `run` refuses it with E0510 and the line; a comment would hide the mistake |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `27795ba3` (batch; Linux, local) | 4154 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52758284764 at `27795ba3` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| `temperature_forms`, `t357_temperature` against the code before the fix | both FAILED: the line is a comment |

## Test changes

TC-357-1: `noise_and_pole_zero_forms` (`lohuwika-spice`) and `t326_c2_unsupported_lines_next_to_noise` (`lohuwika-cli`)
name `.temp 0 50` instead of `.temp 50` as a line that `run` does not take. Reason: `run` reads one temperature since 218.
With the old expectation both fail on the new code (seen).

## Not verified, open points

None.
