# 375 - Summary

- Result: Ctrl+C ends `lohuwika import` and `kicad-cli` (with its children) of a running tool call and removes the private temporary folders.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `2aed1d82`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | one list of programs and folders, `mcp/src/leftovers.rs` | `std::process::exit` drops nothing |
| 2026-12-31 | a program whose status was read is never killed | its process id may belong to another program |
| 2026-12-31 | `lohuwika --version` is not on the list | it ends by itself after 10 s at the latest |

## Tests

C1 `ctrl_c_ends_the_import` and C2 `ctrl_c_ends_kicad_cli_and_its_children` failed on the old code (C5): the program still ran. C3:
`only_running_programs_are_killed`. C4: the other tests of the crate, unchanged. The tests with SIGINT run on Unix only; on Windows
Ctrl+C was not tried.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `2aed1d82` (Linux, local) | 4434 passed, 5 failed (4 need a browser, 1 time limit under load, see below), 25 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52876572935 at `2aed1d82` | Linux, Windows, cargo deny: success |

Failed in the full run: the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI), and
`c19_check_of_the_clean_example_writes_nothing` (limit 1 s, took 2.0 s) while another build ran on the machine. Repeated without it on the
same commit: 5 of 5 passed in 0.2 s, `project_sidecar` 45 passed, 0 failed.

## Test changes

None.
