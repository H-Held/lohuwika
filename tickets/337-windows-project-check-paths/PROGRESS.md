# 337 - Progress

Updated: 2026-12-26 UTC

## State

Test fix, new test and docs line done. Windows CI of the branch next, then the full run.

## Next step

Wait for CI on `windows-latest`; full run; merge.

## Decisions and assumptions

- 2026-12-26: R1: the program is right, the test helper is wrong. `Project::cli` passes absolute
  paths and removed the scratch folder from the output only as given. On Windows the folder also
  appears JSON escaped (`--json`) and with `/` (stimulus files are joined with
  `lohuwika_libformat::paths::join_display`, as for `.stim` in netlists). docs/api/project.md:
  `<file>` and `project` are the project file as given. No program change (Z, test and docs only).
- 2026-12-26: R2: the rule is now written in docs/api/project.md ("Paths in messages").
- 2026-12-26: Rejected: show the project file with `/` too. It would change the message of every
  command that reads a project file, unlike netlists, which are also shown as given.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-cli --test project_sidecar --test test_pairs` (Linux) | 41 passed; 3 passed |
| clippy of `lohuwika-cli`, fmt | pass |

## Test changes

TC-337-1: helper `without_folder` in `tests/project_sidecar.rs` (docs/TEST_CHANGES.md, board).

## Open problems

- Windows not run locally; only CI checks it.
