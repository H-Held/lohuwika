# 326 - Summary

- Result: `import asc` keeps `.noise`, `.pz`, `.loop` and `.stim` as lines when `run` knows their form. Other lines become a comment
  with the reason.
- Merged into: dev, in one batch with 323, 324, 327, 113. Version impact: Z.
- Last complete progress: `tickets/326-import-asc-new-analyses/PROGRESS.md` at commit `7e54e0a7`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-28 | `.pz` in the form of SPICE stays a line | 067 is in `dev` |
| 2026-12-28 | `.noise ... list` stays a comment | LTspice has this form, `lohuwika run` does not |
| 2026-12-28 | In a sheet with only `.noise` or `.pz` every `.meas` line is a comment | `run` refuses `.meas` next to them |
| 2026-12-28 | `.loop` and `.stim` stay lines | `run` knows them; same rule as for `.check` and `.tol` |
| 2026-12-28 | The text `not supported by lohuwika: <line>` stays | 303 has tests for exactly this text |
| 2026-12-28 | `.temp` stays a comment | 218 is not in `dev`; `run` has `.temp` only with `.noise` |

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `ce7f4931` (batch of 323, 324, 326, 327, 113 on `dev` with 342; Linux, local) | 3973 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52721443904 at `ce7f4931` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| `--test import_asc -- t326` with the old `directive.rs` and `mod.rs` | 3 of 3 fail: `.noise` (C1), lines next to it (C2), `.pz` |

## Test changes

None, only new tests.

## Not verified, open points

- With 218 `.temp` can stay a line. Then the text in `import-asc.md` and `t326_c2_unsupported_lines_next_to_noise` change.
- `.step param` next to `.noise` or `.pz` stays a line; `run` refuses the pair with its own message.
