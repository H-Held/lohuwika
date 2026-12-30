# 323 - Summary

- Result: without `.tran`, `run` refuses `--reuse` (exit 1) and `--fast`, `--max-step`, `--max-steps`, `--format bin` and
  `--thin` (exit 2); `--cache` says that it is off. `fit --write-params` checks the target file before the fit.
- Merged into: dev, in one batch with 324, 326, 327, 113. Version impact: Z.
- Last complete progress: `tickets/323-reuse-and-write-params-checks/PROGRESS.md` at commit `73a3f78b`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-28 | Not only `--reuse`, but every option that only `.tran` uses is refused | the same silent loss of an option |
| 2026-12-28 | `--fixed-step`, `--threads`, `--max-ram`, `--no-cache` stay allowed | they have an effect, or only allow something |
| 2026-12-28 | `fit` tries an empty file of another name in the folder | an existing file is not touched before the fit ends |

The reasons are read from the commits; the earlier session recorded none.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `ce7f4931` (batch of 323, 324, 326, 327, 113 on `dev` with 342; Linux, local) | 3973 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52721443904 at `ce7f4931` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| `--test tran_options --test fit` with the old `lohuwika-cli/src` | 4 tests fail: `t323_reuse_needs_a_tran` (C1), `t323_values_that_cannot_be_written_are_refused_first` (C2), `t323_options_without_effect_are_refused`, `t323_other_options_stay` |

C1, C3: `tran_options.rs` (`t323_*`), `tests/cache.rs`; C2: `t323_values_that_cannot_be_written_are_refused_first`.

## Test changes

None, only new tests.

## Not verified, open points

None.
