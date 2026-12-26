# 337 - Summary

- Result: `lohuwika-cli --test project_sidecar` passes on Windows (CI run 51962881267,
  `windows-latest`: `test result: ok. 43 passed; 0 failed`). The program was right; the test helper
  `Project::cli` removed the scratch folder from the output only as given (TC-337-1). New test
  `paths_with_a_space_in_the_messages` checks the full paths in a folder with a space, outside the
  current folder. `docs/api/project.md` now says how messages name files.
- Merged into: dev. Version impact: Z.
- Last complete progress: `tickets/337-windows-project-check-paths/PROGRESS.md` at commit `d55167b0`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | R1: test wrong, program right | docs/api/project.md: `<file>`, `project` = the project file as given. Windows CI showed the folder JSON escaped (`--json`) and with `/` (stimulus files are joined with `lohuwika_libformat::paths::join_display`, as `.stim` files of netlists); the helper removed only the native form |
| 2026-12-26 | R2: rule written in docs/api/project.md ("Paths in messages"); no program change | the project file is shown as given, like a netlist; stimulus files with `/` on every system |
| 2026-12-26 | Merge although `windows-latest` is still red | the 4 tests of this ticket pass there now. The job stops later in `lohuwika-libcheck --test charge` (below), a crate this ticket does not touch; those tests never ran on Windows before because the job stopped at `project_sidecar` |

## Rejected approaches

- Show the project file with `/` too: changes the message of every command that reads a project
  file, unlike netlists, which are shown as given.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `dc70b477` (dev merged) | 3868 passed, 4 failed, 25 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (`no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`), no Chromium on this machine |
| `project_sidecar` in that run | `test result: ok. 43 passed; 0 failed` |
| CI 51962881267 at `dc70b477` | cargo deny and `ubuntu-latest` green; `windows-latest`: `project_sidecar` 43 passed, then `lohuwika-libcheck --test charge` `test result: FAILED. 3 passed; 4 failed` |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass |

## Test changes

- TC-337-1: helper `without_folder` in `tests/project_sidecar.rs` also removes the JSON escaped
  folder and the folder with `/`. Expected values unchanged. Details: `docs/TEST_CHANGES.md`.

## Not verified, open points

- **Windows CI still red** in `lohuwika-libcheck --test charge` (LoHuWiKa#216 tests):
  `c2_charge_without_q_is_e0501`, `ddt_in_q_is_e0082`, `q_on_another_element_is_e0004`,
  `explain_e0501`. `explain_e0501` prints `# E0501: charge element without q` but `starts_with`
  fails, which points to line ends (`\r\n`) in the output on Windows. Not diagnosed further; needs its own ticket.
  The crates after it in the Windows job are still not tested there.
- No Windows run here (no MinGW linker); Windows only through CI.
