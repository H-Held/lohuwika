# 324 - Summary

- Result: `lohuwika robust` refuses a netlist with `.step`: `<netlist>: error: robust cannot be used with .step`, exit 1. Before,
  every run saw only the value of the `.param` line, without a message.
- Merged into: dev, in one batch with 323, 326, 327, 113. Version impact: Z.
- Last complete progress: `tickets/324-robust-ignores-step/PROGRESS.md` at commit `15213fab`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-28 | Refuse `.step` instead of running every step | C1 asks for no false `pass`; `lohuwika run` checks all steps already |
| 2026-12-28 | A wrong `.step` line gives the text of `lohuwika run` (E1053) | one text per error |

The reasons are read from the commits; the earlier session recorded none.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `ce7f4931` (batch of 323, 324, 326, 327, 113 on `dev` with 342; Linux, local) | 3973 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52721443904 at `ce7f4931` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| `--test robust` with the old `robust_cmd.rs` | 1 failed: `t324_c1_c2_steps_are_refused`; 27 passed |

C1, C2: `robust.rs`, `t324_c1_c2_steps_are_refused`.

## Test changes

None, only new tests.

## Not verified, open points

None.
